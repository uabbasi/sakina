import Foundation
import XCTest

final class SakinaAppTests: XCTestCase {
    func testNativeConversationsInSakinasOwnSandbox() throws {
        let tests = Bundle(for: Self.self)
        let builtApp = tests.bundleURL.deletingLastPathComponent().appendingPathComponent("SakinaAppTestHost.app")
        let temporary = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        try FileManager.default.createDirectory(at: temporary, withIntermediateDirectories: false)
        defer { try? FileManager.default.removeItem(at: temporary) }
        let app = temporary.appendingPathComponent(builtApp.lastPathComponent)
        try FileManager.default.copyItem(at: builtApp, to: app)
        let host = try XCTUnwrap(Bundle(url: app))
        guard host.bundleIdentifier == "org.sakina.workspace.apptests" else {
            return XCTFail("Expected Sakina’s isolated test app")
        }

        // Xcode adds filesystem access to test builds. Restore the fixture's sandbox on a disposable copy.
        let entitlements = try XCTUnwrap(tests.url(forResource: "Host", withExtension: "entitlements"))
        let sign = Process()
        sign.executableURL = URL(fileURLWithPath: "/usr/bin/codesign")
        sign.arguments = ["--force", "--sign", "-", "--options", "runtime", "--entitlements", entitlements.path, app.path]
        try sign.run()
        sign.waitUntilExit()
        guard sign.terminationStatus == 0 else { return XCTFail("Could not seal Sakina’s app-only sandbox") }

        let process = Process()
        process.executableURL = try XCTUnwrap(host.executableURL)
        // The test app has its own main and signed sandbox. Keep Xcode's test injection environment in the runner.
        process.environment = ["PATH": "/usr/bin:/bin", "LANG": "en_US.UTF-8"]
        let output = Pipe()
        process.standardOutput = output
        let finished = expectation(description: "Sakina finished its in-process checks")
        process.terminationHandler = { _ in finished.fulfill() }
        try process.run()
        guard XCTWaiter.wait(for: [finished], timeout: 45) == .completed else {
            if process.isRunning { process.terminate() }
            return XCTFail("The Sakina test app timed out")
        }
        XCTAssertEqual(process.terminationReason, .exit)
        XCTAssertEqual(process.terminationStatus, 0, "See the test app’s diagnostic in the test log")
        let result = String(decoding: output.fileHandleForReading.readDataToEndOfFile(), as: UTF8.self)
        XCTAssertTrue(result.contains("Sakina app checks passed"), result)
    }
}
