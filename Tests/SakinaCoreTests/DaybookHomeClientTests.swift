import CryptoKit
import XCTest
@testable import SakinaCore

final class DaybookHomeClientTests: XCTestCase {
    private static let install = UUID(uuidString: "11111111-1111-4111-8111-111111111111")!
    private static let sample = Data(#"{"sessions":[],"weights":[]}"#.utf8)

    private func client(_ fixture: URLProtocol.Type) throws -> DaybookHomeClient {
        let config = URLSessionConfiguration.ephemeral
        config.protocolClasses = [fixture]
        return try DaybookHomeClient(address: "https://receiver.example.ts.net", configuration: config)
    }

    func testLegacyReceiverCanBeListedButNeverReceivesUploadBody() async throws {
        let home = try client(LegacyReceiver.self)
        let listing = try await home.listing()
        XCTAssertEqual(listing.login, "first@example.test")
        XCTAssertNil(listing.accountBoundUploads)
        do {
            try await home.upload(Self.sample, install: Self.install, login: listing.login)
            XCTFail("A legacy receiver cannot bind a first upload.")
        } catch let error as DaybookError {
            XCTAssertTrue(error.localizedDescription.contains("Update the Daybook backup receiver"))
        }
    }

    func testUploadBindsReviewedLoginAndVerifiesReceipt() async throws {
        try await client(BoundReceiver.self).upload(Self.sample, install: Self.install, login: "first@example.test")
    }

    func testSwitchedLoginOnPutCannotFallBackToLegacyRoute() async throws {
        do {
            try await client(SwitchedReceiver.self).upload(Self.sample, install: Self.install, login: "first@example.test")
            XCTFail("The receiver rejected the account on the write itself.")
        } catch let error as DaybookError {
            XCTAssertTrue(error.localizedDescription.contains("backup account changed"))
        }
    }
}

private final class LegacyReceiver: AIStubProtocol {
    override func startLoading() {
        XCTAssertEqual(request.httpMethod, "GET")
        XCTAssertEqual(request.url?.path, "/v1/backups")
        XCTAssertNil(request.httpBody)
        respond(200, #"{"login":"first@example.test","installs":[]}"#)
    }
}

private class BoundReceiver: AIStubProtocol {
    var accountChanged: Bool { false }
    override func startLoading() {
        if request.httpMethod == "GET" {
            XCTAssertEqual(request.url?.path, "/v1/backups")
            respond(200, #"{"login":"first@example.test","installs":[],"accountBoundUploads":true}"#)
            return
        }
        XCTAssertEqual(request.httpMethod, "PUT")
        XCTAssertEqual(request.url?.path, "/v1/account-backup")
        XCTAssertEqual(request.value(forHTTPHeaderField: "X-Daybook-Expected-Login"), "first@example.test")
        let install = "11111111-1111-4111-8111-111111111111"
        XCTAssertEqual(request.value(forHTTPHeaderField: "X-Daybook-Install"), install)
        if accountChanged { respond(412, #"{"error":"account_changed"}"#); return }
        let sample = Data(#"{"sessions":[],"weights":[]}"#.utf8)
        let checksum = SHA256.hash(data: sample).map { String(format: "%02x", $0) }.joined()
        respond(200, #"{"login":"first@example.test","install":"\#(install)","sha256":"\#(checksum)","bytes":\#(sample.count)}"#)
    }
}

private final class SwitchedReceiver: BoundReceiver {
    override var accountChanged: Bool { true }
}
