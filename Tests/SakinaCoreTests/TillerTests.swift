import XCTest
@testable import SakinaCore

final class TillerTests: XCTestCase {
    func testRecognizesSheetsLinksAndNeverUsesUserProvidedHosts() {
        let id = "AbC_fixture-1234"
        XCTAssertEqual(TillerSheet.spreadsheetID("https://docs.google.com/spreadsheets/d/\(id)/edit#gid=0"), id)
        XCTAssertEqual(TillerSheet.spreadsheetID(id), id)
        XCTAssertNil(TillerSheet.spreadsheetID("https://docs.google.com.example.com/spreadsheets/d/\(id)"))
        XCTAssertNil(TillerSheet.spreadsheetID("https://docs.google.com/presentation/d/\(id)"))
        XCTAssertNil(TillerSheet.spreadsheetID("https://docs.google.com/spreadsheets/d/%2e%2e"))
    }

    func testRefreshingTheSameWorkbookPreservesLegacyConversationBinding() throws {
        func workbook(_ id: String, updated: Int) throws -> TillerWorkbook {
            let json = #"{"id":"ID","title":"Example","updated":STAMP,"snapshot":{"transactions":[],"balances":[]}}"#
                .replacingOccurrences(of: "ID", with: id).replacingOccurrences(of: "STAMP", with: String(updated))
            return try JSONDecoder().decode(TillerWorkbook.self, from: Data(json.utf8))
        }
        let original = try workbook("first", updated: 1)
        var refresh = try workbook("first", updated: 2)
        refresh.preserveConnection(to: original)
        let saved = try JSONDecoder().decode(TillerWorkbook.self, from: JSONEncoder().encode(refresh))
        XCTAssertEqual(saved.conversationIdentity, original.conversationIdentity)
        XCTAssertNotEqual(saved.updated, original.updated)
        var replacement = try workbook("second", updated: 3)
        replacement.preserveConnection(to: saved)
        XCTAssertNotEqual(replacement.conversationIdentity, saved.conversationIdentity)
    }

    func testReadsSelectedWorkbookAcrossSheetsAndDriveUsingRealWireFormat() async throws {
        let config = URLSessionConfiguration.ephemeral
        config.protocolClasses = [TillerFixture.self]
        let api = GoogleAPI(transport: URLSession(configuration: config), activity: nil)
        let choices = try await api.tillerSpreadsheets(token: "fixture")
        let sheet = try XCTUnwrap(choices.first)
        let workbook = try await api.readTiller(id: sheet.id, token: "fixture")
        XCTAssertEqual(workbook.title, "Household workbook")
        XCTAssertEqual(workbook.snapshot.transactions.count, 2)
        XCTAssertEqual(workbook.snapshot.transactions.first?.date, "2025-01-01")
        XCTAssertEqual(workbook.snapshot.transactions.first?.amount, -12.45)
        XCTAssertEqual(workbook.snapshot.transactions.last?.type, "Transfer")
        XCTAssertEqual(workbook.snapshot.balances.map(\.balance), [-85, 1234])
        XCTAssertEqual(workbook.snapshot.balances.first?.date, "2025-01-01")
        let cached = try JSONDecoder().decode(TillerWorkbook.self, from: JSONEncoder().encode(workbook))
        XCTAssertEqual(cached.snapshot, workbook.snapshot)
    }

    func testDriveCanListButSheetsNeedsEnablementInTheReportedProject() async throws {
        func client(_ fixture: URLProtocol.Type) -> GoogleAPI {
            let config = URLSessionConfiguration.ephemeral
            config.protocolClasses = [fixture]
            return GoogleAPI(transport: URLSession(configuration: config), activity: nil)
        }
        let api = client(TillerDisabledFixture.self)
        let choices = try await api.tillerSpreadsheets(token: "fixture")
        let selection = try XCTUnwrap(choices.first?.id)
        do {
            _ = try await api.readTiller(id: selection, token: "fixture")
            XCTFail("A disabled Sheets API cannot preview a workbook")
        } catch let failure as GoogleDisabledService {
            XCTAssertEqual(GoogleError.reading(failure), .enableAPI)
            XCTAssertEqual(GoogleSource.enableServicesURL(for: [.tiller], projectID: failure.projectNumber)?.absoluteString,
                           "https://console.cloud.google.com/apis/enableflow?apiid=sheets.googleapis.com&project=123456789")
        }
        let retry = try await client(TillerFixture.self).readTiller(id: selection, token: "fixture")
        XCTAssertEqual(retry.id, selection)
    }

    func testBalanceRefreshUsesLatestTimeInsideDateEvenWhenTimeColumnIsEmpty() throws {
        let s = SheetCell.string
        let t = TillerTable(columns: ["date": [.number(45658.10001), .number(45658.10002)], "account": [s("Cash"), s("Cash")],
                                    "balance": [.number(20), .number(25)], "class": [s("Asset"), s("Asset")]])
        let result = try TillerSnapshot.read(tables: ["Balance History": t], locale: "en_US")
        XCTAssertEqual(result.balances.map(\.balance), [25])
        XCTAssertEqual(result.balances.first?.date, "2025-01-01")
    }

    func testOverpaidCreditCardIncreasesNetWorth() throws {
        let s = SheetCell.string
        let t = TillerTable(columns: ["date": [s("2025-01-01")], "balance": [.number(-25)], "account": [s("Card")], "class": [s("Liability")]])
        XCTAssertEqual(try TillerSnapshot.read(tables: ["Balance History": t], locale: "en_US").balances.first?.balance, 25)
    }

    func testLegacyAccountsShareHistoryWithTheirLaterStableID() throws {
        let s = SheetCell.string
        var table = TillerTable(columns: ["date": [s("2025-01-01"), s("2025-01-02")],
                    "account": [s("Checking"), s("Checking")], "balance": [.number(20), .number(30)],
                    "class": [s("Asset"), s("Asset")], "account id": [s(""), s("known")]])
        let balances = try TillerSnapshot.read(tables: ["Balance History": table], locale: "en_US").balances
        XCTAssertEqual(balances.map(\.accountID), ["known", "known"])
        for (key, values) in table.columns { table.columns[key] = values + [values[1]] }
        table.columns["account id"]?[2] = s("another-id")
        XCTAssertThrowsError(try TillerSnapshot.read(tables: ["Balance History": table], locale: "en_US"))
    }

    func testRejectsMixedCurrencyAndInvalidRecordsBeforeReplacement() throws {
        var transactions = TillerTable(columns: ["date": [.string("2025-01-01")], "amount": [.number(-6)], "description": [.string("Tea")], "currency": [.string("EUR")]])
        XCTAssertThrowsError(try TillerSnapshot.read(tables: ["Transactions": transactions], locale: "en_US"))
        transactions.columns["currency"] = [.string("USD")]
        transactions.columns["amount"] = [.string("3.1x")]
        XCTAssertThrowsError(try TillerSnapshot.read(tables: ["Transactions": transactions], locale: "en_US"))
        transactions.columns["amount"] = [.number(-6)]
        transactions.columns["date"] = [.string("01/03/2025")]
        XCTAssertThrowsError(try TillerSnapshot.read(tables: ["Transactions": transactions], locale: "en_GB"))
    }
}

private final class TillerDisabledFixture: TillerFixture {
    override var sheetsEnabled: Bool { false }
}

private class TillerFixture: URLProtocol {
    var sheetsEnabled: Bool { true }
    override class func canInit(with request: URLRequest) -> Bool { true }
    override class func canonicalRequest(for request: URLRequest) -> URLRequest { request }
    override func stopLoading() {}
    override func startLoading() {
        let url = request.url!
        XCTAssertEqual(request.value(forHTTPHeaderField: "Authorization"), "Bearer fixture")
        XCTAssertEqual(request.httpMethod, "GET")
        let response: [String: Any]
        var status = 200
        switch url.path {
        case "/drive/v3/files":
            XCTAssertEqual(url.host, "www.googleapis.com")
            response = ["files":[["id":"TillerFixture123", "name":"Household workbook"]]]
        case "/v4/spreadsheets/TillerFixture123":
            XCTAssertEqual(url.host, "sheets.googleapis.com")
            if !sheetsEnabled {
                status = 403
                response = ["error": ["status": "PERMISSION_DENIED", "details": [
                    ["reason": "SERVICE_DISABLED", "metadata": ["consumer": "projects/123456789",
                     "service": "sheets.googleapis.com", "activationUrl": "https://example.invalid/"]]]]]
            } else {
                response = ["properties":["title":"Household workbook","locale":"en_US"],
                            "sheets":["Transactions","Balance History","Categories","Private notes"].map { ["properties":["title":$0]] }]
            }
        default:
            XCTAssertEqual(url.path, "/v4/spreadsheets/TillerFixture123/values:batchGet")
            let query = URLComponents(url: url, resolvingAgainstBaseURL: false)!.queryItems!
            let ranges = query.filter { $0.name == "ranges" }.compactMap(\.value)
            XCTAssertFalse(ranges.contains { $0.contains("Private notes") })
            let rows: [String: [Any]] = [
                "'Transactions'!1:1": ["Description", "Amount", "Date", "Category", "Transaction ID", "Memo"],
                "'Transactions'!A2:A": ["Tea","Internal transfer","Internal transfer"], "'Transactions'!B2:B": [-12.45,-100,-100],
                "'Transactions'!C2:C": [45658,45659,45659], "'Transactions'!D2:D": ["Coffee","Move","Move"], "'Transactions'!E2:E": ["a","b","b"],
                "'Balance History'!1:1": ["Date","Account","Balance","Class","Account ID","Time"],
                "'Balance History'!A2:A": [45658,45658,45658], "'Balance History'!B2:B": ["Card","Card","Bank"],
                "'Balance History'!C2:C": [100,85,1234], "'Balance History'!D2:D": ["Liability","Liability","Asset"],
                "'Balance History'!E2:E": ["a","a","b"], "'Balance History'!F2:F": [0.2,0.5,0.4],
                "'Categories'!1:1": ["Category","Type"], "'Categories'!A2:A": ["Coffee","Move"], "'Categories'!B2:B": ["Expense","Transfer"]
            ]
            XCTAssertTrue(ranges.allSatisfy { rows[$0] != nil })
            response = ["valueRanges": ranges.map { ["range": $0, "values":[rows[$0] ?? []]] }]
        }
        let http = HTTPURLResponse(url: url, statusCode: status, httpVersion: "HTTP/1.1", headerFields: nil)!
        client?.urlProtocol(self, didReceive: http, cacheStoragePolicy: .notAllowed)
        client?.urlProtocol(self, didLoad: try! JSONSerialization.data(withJSONObject: response))
        client?.urlProtocolDidFinishLoading(self)
    }
}
