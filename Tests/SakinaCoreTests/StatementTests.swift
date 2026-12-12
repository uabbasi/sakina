import XCTest
@testable import SakinaCore

final class StatementTests: XCTestCase {
    func testSignedTransactionsAndQuotedFields() throws {
        let csv = "Date,Payee,Amount,Currency\r\n2026-11-02,\"Books, Inc.\",\"($1,240.50)\",USD\r\n11/03/2026,\"A \"\"refund\"\"\",8.01,USD\r\n"
        let statement = try Statement(csv: Data(csv.utf8))
        XCTAssertEqual(statement.rows.map(\.description), ["Books, Inc.", "A \"refund\""])
        XCTAssertEqual(statement.spent, Decimal(string: "1240.50"))
        XCTAssertEqual(statement.received, Decimal(string: "8.01"))
        XCTAssertEqual(try JSONDecoder().decode(Statement.self, from: JSONEncoder().encode(statement)).rows, statement.rows)
    }

    func testMaximumStatementWithAndWithoutFinalNewline() throws {
        let row = "2026-11-01,Books,-4"
        let csv = "Date,Description,Amount\n" + Array(repeating: row, count: 10_000).joined(separator: "\n")
        for ending in ["", "\n"] { XCTAssertEqual(try Statement(csv: Data((csv + ending).utf8)).rows.count, 10_000) }
        XCTAssertThrowsError(try Statement(csv: Data((csv + "\n" + row).utf8)))
    }

    func testRejectsPartialImportsAndMixedCurrencies() {
        for last in ["no-date,Ticket,3,USD", "2026-11-03,Ticket,3ABC,USD", "2026-11-03,Ticket,25９,USD", "2026-11-03,Ticket,5.０１,USD", "2026-11-03,Ticket,3,EUR",
                     "2026-11-03,\"Ticket,3,USD"] {
            let csv = "Date,Description,Amount,Currency\n2026-11-01,Books,-4,USD\n" + last
            XCTAssertThrowsError(try Statement(csv: Data(csv.utf8)))
        }
    }
}
