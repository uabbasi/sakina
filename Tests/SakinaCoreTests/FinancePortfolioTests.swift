import XCTest
@testable import SakinaCore

final class FinancePortfolioTests: XCTestCase {
    func testImportSnapshotsAreIdempotentAndReplaceOnlyMatchingAccountDate() throws {
        let header = "Date,Account,Symbol,Market Value,Cost Basis,Quantity\n"
        var book = FinancePortfolio()
        let original = try FinancePosition.read(Data((header + "11/1/2026,Brokerage,ABC,12.53,10,1.25\n2026-11-01,IRA,ABC,18,,\n2026-10-01,Brokerage,ABC,9,,").utf8))
        book.importPositions(original)
        let next = try FinancePosition.read(Data((header + "2026-11-01,Brokerage,DEF,16.50,,0.125").utf8))
        book.importPositions(next); book.importPositions(next)
        XCTAssertEqual(book.positions.count, 3)
        XCTAssertFalse(book.positions.contains { $0.date == "2026-11-01" && $0.account == "Brokerage" && $0.symbol == "ABC" })
        XCTAssertEqual(try FinancePosition.read(Data(FinancePosition.csv(book.positions).utf8)), book.positions)
        XCTAssertNil(book.positions.first { $0.symbol == "DEF" }?.basis)
    }

    func testNoInventedDateAndMissingOrInvalidInputsStopImport() throws {
        let noDate = Data("Account,Symbol,Market Value\nChecking,CASH,35".utf8)
        XCTAssertThrowsError(try FinancePosition.read(noDate))
        XCTAssertEqual(try FinancePosition.read(noDate, asOf: "2026-10-28").first?.date, "2026-10-28")
        XCTAssertThrowsError(try FinancePosition.read(Data("Date,Symbol,Market Value\n2026-11-31,ABC,44".utf8)))
        XCTAssertThrowsError(try FinancePosition.read(Data("Date,Symbol,Market Value\n2026-11-21,ABC,44oops".utf8)))
        XCTAssertThrowsError(try FinancePosition.read(Data("Date,Symbol,Market Value\n2026-11-21,ABC,44\n2026-11-21,ABC,66".utf8)))
    }

    func testOpenLotsWithSameAcquisitionDateRetainIndividualRecordsAndNeverAddToNetWorth() throws {
        var book = try JSONDecoder().decode(FinancePortfolio.self, from: Data(#"{"positions":[],"balances":[]}"#.utf8))
        let header = "Account,Date,Symbol,Acquired,Quantity,Basis\n"
        let data = Data((header + "IRA,2026-11-20,ABC,2026-01-02,2,50\nIRA,2026-11-20,ABC,2026-01-02,3,75").utf8)
        let lots = try FinanceLot.read(data)
        book.importLots(lots); book.importLots(lots)
        XCTAssertEqual(book.lots.count, 2)
        XCTAssertTrue(book.balances.isEmpty)
        XCTAssertEqual(try JSONDecoder().decode(FinancePortfolio.self, from: JSONEncoder().encode(book)).lots, lots)
        XCTAssertThrowsError(try FinanceLot.read(Data((header + "IRA,2026-01-01,ABC,2026-12-01,3,75").utf8)))
    }

    func testHoldingRankingsRequireRecordedFlowsForMarketMovement() throws {
        let header = "Date,Account,Symbol,Market Value,Cumulative Net Flows\n"
        let a = try FinancePosition.read(Data((header + "2026-01-01,Sample,ONE,100,0\n2026-01-01,Sample,TWO,200,").utf8))
        let b = try FinancePosition.read(Data((header + "2026-02-01,Sample,ONE,130,20\n2026-02-01,Sample,TWO,250,").utf8))
        let moves = FinanceHoldingMove.compare(start: a, end: b)
        XCTAssertEqual(moves.map(\.change), [30, 50])
        XCTAssertEqual(moves.map(\.market), [10, nil])
    }

    func testSharedRangeUsesCalendarMonthAcrossDaylightSavings() {
        let days = ["2026-10-14", "2026-10-15", "2026-11-15"]
        XCTAssertEqual(FinancePortfolio.snapshotWindow(days, months: 1), ["2026-10-15", "2026-11-15"])
        XCTAssertEqual(FinancePortfolio.snapshotWindow(days, months: nil), days)
    }

    func testBalanceHistoryKeepsObservationDatesAndDebtsSigned() throws {
        let csv = "Date,Account,Class,Balance,Account ID\n11/1/2026,IRA,Asset,80,id1\n2026-11-02,Card,Liability,5,id2\n2026-11-03,IRA,Asset,95,id1"
        let input = try FinanceBalance.read(Data(csv.utf8))
        let credit = FinanceBalance(date: "2026-11-03", account: "Credit card", balance: 20, accountClass: "Liability", accountID: "test-credit")
        XCTAssertEqual(try FinanceBalance.read(Data(FinanceBalance.csv([credit]).utf8)), [credit])
        var book = FinancePortfolio()
        book.importBalances(input); book.importBalances(input)
        let accounts = FinanceBalance.accounts(book.balances, asOf: "2026-11-02")
        XCTAssertEqual(accounts.map(\.date), ["2026-11-02", "2026-11-01"])
        XCTAssertEqual(accounts.map(\.balance).reduce(0,+), 75)
        XCTAssertEqual(FinanceBalance.accounts(book.balances, asOf: "2026-11-03").map(\.balance).reduce(0,+), 90)
    }

    func testSpendingExcludesTransfersAndAppliesRefundsToExpenses() throws {
        let input = """
        Date,Payee,Amount,Category,Account,Type
        11/2/2026,Rent,-1500,Housing,Checking,Expense
        11/3/2026,Refund,44,Housing,Checking,Expense
        11/3/2026,Card payment,-1200,Card,Checking,Transfer
        11/3/2026,Salary,3000,Pay,Checking,Income
        """
        let transactions = FinanceTransaction.from(try Statement(csv: Data(input.utf8)))
        let month = try XCTUnwrap(FinanceMonth.history(transactions).first)
        XCTAssertEqual(month.id, "2026-11"); XCTAssertEqual(month.expense, 1456); XCTAssertEqual(month.income, 3000)
        XCTAssertEqual(FinanceTransaction.from(try Statement(csv: Data(FinanceTransaction.csv(transactions).utf8))), transactions)
        let legacy = try JSONDecoder().decode(Statement.self, from: Data(#"{"rows":[{"date":"3/2/2026","amount":25,"description":"Book"}]}"#.utf8))
        XCTAssertEqual(FinanceTransaction.from(legacy).first?.date, "2026-03-02")
    }
}
