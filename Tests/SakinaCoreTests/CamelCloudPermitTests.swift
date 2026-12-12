import Foundation
import XCTest
@testable import SakinaCore

final class CamelCloudPermitTests: XCTestCase {
    private let question = "When?"
    private let excerpt = "Café\0 at noon."
    private let account = "synthetic-account"

    func testOnlyTheReviewedBytesAccountAndPolicyRevisionCanBeSent() throws {
        let permit = try CamelCloudPermit(question: question, excerpt: excerpt, accountID: account, revision: 2)
        func check(_ q: String, _ e: String, _ a: String, _ revision: Int, _ cloud: Bool = true) throws {
            try permit.authorize(question: q, excerpt: e, accountID: a, revision: revision, cloudEnabled: cloud)
        }
        try check(question, excerpt, account, 2)
        try check(question, excerpt, account, 2) // Same request after token refresh.
        XCTAssertThrowsError(try check(question, excerpt, account, 2, false))
        XCTAssertThrowsError(try check(question, excerpt, account, 3))
        XCTAssertThrowsError(try check(question, excerpt, account, 1))
        XCTAssertThrowsError(try check(question, excerpt, account + "-other", 2))
        XCTAssertThrowsError(try check(question + "!", excerpt, account, 2))
        XCTAssertThrowsError(try check(question, excerpt.decomposedStringWithCanonicalMapping, account, 2))
        XCTAssertThrowsError(try check(question, excerpt + "after NUL", account, 2))
        XCTAssertThrowsError(try check(excerpt, question, account, 2))
        XCTAssertThrowsError(try CamelCloudPermit(question: question, excerpt: excerpt, accountID: "", revision: 2))
    }

    func testUpstreamReaderDecisions() throws {
        guard let root = ProcessInfo.processInfo.environment["CAMEL_REFERENCE_ROOT"] else {
            throw XCTSkip("Set CAMEL_REFERENCE_ROOT to the upstream checkout for the reference comparison.")
        }
        let script = URL(fileURLWithPath: #filePath).deletingLastPathComponent()
            .deletingLastPathComponent().appendingPathComponent("camel-reference.py")
        let python = Process()
        python.executableURL = URL(fileURLWithPath: "/usr/bin/python3")
        python.arguments = ["-I", "-B", script.path, root, CamelCloudPermit.directViewerQuery]
        let output = Pipe()
        python.standardOutput = output
        try python.run()
        let data = output.fileHandleForReading.readDataToEndOfFile()
        python.waitUntilExit()
        XCTAssertEqual(python.terminationStatus, 0)
        struct Reference: Decodable {
            let question, excerpt, account: String
            let allowed: Bool
        }
        let decisions = try JSONDecoder().decode([Reference].self, from: data)
        let granted = try XCTUnwrap(decisions.first)
        let permit = try CamelCloudPermit(question: granted.question, excerpt: granted.excerpt,
                                          accountID: granted.account, revision: 2)
        XCTAssertTrue(decisions.contains { $0.allowed })
        XCTAssertTrue(decisions.contains { !$0.allowed })
        for decision in decisions {
            let result: Void? = try? permit.authorize(question: decision.question, excerpt: decision.excerpt,
                                                      accountID: decision.account, revision: 2, cloudEnabled: true)
            XCTAssertEqual(result != nil, decision.allowed)
        }
    }
}
