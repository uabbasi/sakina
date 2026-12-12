import XCTest
@testable import SakinaCore

final class PhoneConnectionTests: XCTestCase {
    @MainActor private func inspect(status: String, routes: String) throws -> (Int32, [String: Any]?) {
        let dir = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: dir) }
        let client = dir.appendingPathComponent("tailscale")
        try """
        #!/bin/bash
        case "$*" in
          "status --json --peers=false") cat "$fixture/status" ;;
          "serve status --json") cat "$fixture/routes" ;;
          *) exit 99 ;;
        esac
        """.write(to: client, atomically: true, encoding: .utf8)
        try FileManager.default.setAttributes([.posixPermissions: 0o700], ofItemAtPath: client.path)
        try status.write(to: dir.appendingPathComponent("status"), atomically: true, encoding: .utf8)
        try routes.write(to: dir.appendingPathComponent("routes"), atomically: true, encoding: .utf8)
        let task = Process()
        task.executableURL = URL(fileURLWithPath: "/bin/bash")
        task.arguments = [try XCTUnwrap(PhoneServer.setupScript).path, "inspect", client.path]
        task.environment = ProcessInfo.processInfo.environment.merging(["fixture": dir.path]) { _, new in new }
        let pipe = Pipe()
        task.standardOutput = pipe
        task.standardError = FileHandle.nullDevice
        try task.run()
        let output = pipe.fileHandleForReading.readDataToEndOfFile()
        task.waitUntilExit()
        let value = (try? JSONSerialization.jsonObject(with: output)) as? [String: Any]
        return (task.terminationStatus, value)
    }

    private let running = """
    {"BackendState":"Running","Self":{"UserID":8,"DNSName":"mac.example.ts.net."},"User":{"8":{"LoginName":"me@example.test"},"9":{"LoginName":"other@example.test"}}}
    """

    @MainActor func testUsesSelfOwnerAndSkipsExistingRoutes() async throws {
        let routes = """
        {"TCP":{"47833":{"HTTPS":true}},"Foreground":{"session":{"Web":{"mac.example.ts.net:47834":{}}}},
         "AllowFunnel":{"mac.example.ts.net:47835":true}}
        """
        let (status, details) = try inspect(status: running, routes: routes)
        XCTAssertEqual(status, 0)
        XCTAssertEqual(details?["port"] as? Int, 47836)
        XCTAssertEqual(details?["owner"] as? String, "me@example.test")
        XCTAssertEqual(details?["host"] as? String, "mac.example.ts.net.")
        XCTAssertNil(details?["User"])
        XCTAssertNil(details?["Self"])
    }

    func testHandoffExpiresAtHelperDeadline() throws {
        let clipboard = #"{"host":"mac.example.ts.net.","owner":"me@example.test","port":47833,"request":"this-request","expiresAt":1120}"#
        let details = try PhoneSetupDetails.read(clipboard, request: "this-request", now: Date(timeIntervalSince1970: 1000))
        XCTAssertEqual(details.origin, "https://mac.example.ts.net:47833")
        XCTAssertThrowsError(try PhoneSetupDetails.read(clipboard, request: "other-request", now: Date(timeIntervalSince1970: 1119)))
        for now in [1120.0, 1121.0] {
            XCTAssertThrowsError(try PhoneSetupDetails.read(clipboard, request: "this-request", now: Date(timeIntervalSince1970: now))) {
                XCTAssertEqual($0 as? PhoneSetupDetails.ReadError, .expired)
            }
        }
    }

    @MainActor func testOfflineMissingOwnerAndUnreadableRoutesStopDiscovery() async throws {
        XCTAssertEqual(try inspect(status: #"{"BackendState":"Stopped"}"#, routes: "{}").0, 3)
        XCTAssertNotEqual(try inspect(status: running.replacingOccurrences(of: #""UserID":8"#, with: #""UserID":1"#), routes: "{}").0, 0)
        XCTAssertNotEqual(try inspect(status: running, routes: "<invalid>").0, 0)
    }
}
