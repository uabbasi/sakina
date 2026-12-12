import AppKit
import Security
import SakinaCore
import SwiftUI

@MainActor
enum AppCheck {
    static func run() async throws {
        let bundleID = "org.sakina.workspace.apptests"
        try require(Bundle.main.bundleIdentifier == bundleID && Bundle.main.bundleURL.pathExtension == "app",
                    "Requires the isolated Sakina app host.")
        try checkSandbox(bundleID: bundleID)
        try checkJournalRecovery()

        let defaults = UserDefaults.standard
        let arguments = defaults.volatileDomain(forName: UserDefaults.argumentDomain)
        let savedSchedule = defaults.object(forKey: "rhythm.briefMinute") as? Int
        let savedAssistant = defaults.object(forKey: "todayAssistantEnabled") as? Bool
        let googleFixture = ProcessInfo.processInfo.environment["SAKINA_GOOGLE_TEST_ID"] ?? "empty"
        try require(defaults.data(forKey: "vaultBookmark") == nil &&
                    !defaults.bool(forKey: "google-test-\(googleFixture)-saved") &&
                    !FileManager.default.fileExists(atPath: URL.applicationSupportDirectory
                        .appending(path: "Sakina/Coach Messaging/state.json").path),
                    "The fixture host must start without a saved vault, Google account, or messaging connection.")

        defaults.setVolatileDomain(arguments.merging([
            "samples": true, "courseExample": false, "ai.answerRoute": AnswerRoute.off.rawValue
        ]) { _, fixture in fixture }, forName: UserDefaults.argumentDomain)
        defer { defaults.setVolatileDomain(arguments, forName: UserDefaults.argumentDomain) }

        let model = AppModel()
        try require(model.samples && model.ai.route == .off && model.vaultName == nil,
                    "Expected fictional data, paused AI, and no vault in the app host.")
        let channels = CoachChannels()
        let chats = CoachChats()
        let roster = CoachDirectory.make(model: model, google: GoogleConnection(), apple: AppleAgenda(),
                                         reminders: AppleReminders(), tiller: TillerConnection(), news: NewsDesk())
        try require(roster.map(\.id) == ["day", "gmail", "news", "health", "finance"] && roster.allSatisfy(\.example),
                    "The example workspace should offer five fictional conversations.")
        chats.update(roster, vaultScope: model.coachVaultScope, vaultLocation: nil, restoring: [], channels: channels)
        guard let health = roster.first(where: { $0.id == "health" }),
              let day = roster.first(where: { $0.id == "day" }) else {
            throw Failure("Missing the Health or Day planner conversation.")
        }

        func frame(_ profile: CoachProfile) throws -> Data {
            let view = CoachRoom(profile: profile, chats: chats, model: model, channels: channels, configure: {})
                .frame(width: 780, height: 640)
                .background(.white)
                .environment(\.colorScheme, .light)
            return try render(view)
        }

        let healthRoom = try frame(health)
        let dayRoom = try frame(day)
        try require(healthRoom != dayRoom, "The fictional Health and Day planner rooms should render distinct profiles.")

        chats.ask(health.starter, of: health, model: model)
        try await waitForAnswer(health, in: chats)
        let posts = chats.threads[health.id] ?? []
        try require(posts.map(\.fromCoach) == [false, true] && posts.first?.text == health.starter,
                    "Health should record the starter question and its reply.")
        try require(posts.last?.text.contains("4,320") == true &&
                    posts.last?.credit == "Example data · on this Mac" && posts.last?.sources == ["Example Fitbit"],
                    "Health should answer from the example step count and name its source.")

        chats.ask("What do you remember?", of: health, model: model)
        try await waitForAnswer(health, in: chats)
        guard let memoryReply = chats.threads[health.id]?.last else { throw Failure("Missing the memory reply.") }
        try require(memoryReply.text.contains("This is an example.") && memoryReply.sources.isEmpty,
                    "The example memory reply should not cite saved reflections.")

        let request = "Brief me at 7:30 every morning."
        chats.ask(request, of: day, model: model)
        let dayPosts = chats.threads[day.id] ?? []
        try require(dayPosts.map(\.fromCoach) == [false, true] && dayPosts.first?.text == request &&
                    dayPosts.last?.text.contains("This is the example day.") == true && dayPosts.last?.briefMinute == nil,
                    "The fictional Day planner should acknowledge the request without offering to save it.")
        try require(chats.threads[health.id]?.last?.id == memoryReply.id &&
                    defaults.object(forKey: "rhythm.briefMinute") as? Int == savedSchedule &&
                    defaults.object(forKey: "todayAssistantEnabled") as? Bool == savedAssistant,
                    "The Day planner should preserve the Health thread and daily brief preferences.")
    }

    private static func checkJournalRecovery() throws {
        let url = FileManager.default.temporaryDirectory.appendingPathComponent("daybook-\(UUID()).json")
        defer { try? FileManager.default.removeItem(at: url) }
        var fixture = DaybookJournal.fresh
        try fixture.saveWeight(76, recorded: Date(timeIntervalSince1970: 1_700_000_000))
        let saved = try fixture.backup()
        try saved.write(to: url)

        var unlocked = false
        let store = DaybookStore(url: url, protectedDataAvailable: { unlocked })
        func checkBlocked() throws {
            try require((try? store.readJournal().backup()) == nil, "Unavailable journal must never produce backup bytes.")
            try require(!store.change { $0.weights.removeAll() }, "Unavailable journal must reject writes.")
        }
        try checkBlocked()
        let afterLock = try Data(contentsOf: url)
        try require(afterLock == saved, "A locked start must preserve the original file.")
        unlocked = true
        store.retryLoadingIfNeeded()
        let loaded = try store.readJournal()
        try require(loaded.weights == fixture.weights, "Unlock must restore the saved journal in the same process.")

        let damaged = Data("truncated journal".utf8)
        store.markLocked()
        try damaged.write(to: url)
        try checkBlocked()
        let afterCorruption = try Data(contentsOf: url)
        try require(afterCorruption == damaged, "A corrupt journal must remain intact for recovery.")
        try FileManager.default.removeItem(at: url)
        try checkBlocked()
        try require(!FileManager.default.fileExists(atPath: url.path), "A known journal cannot become a new file after a failed read.")
        try saved.write(to: url)
        let recovered = try store.readJournal()
        try require(recovered.weights == fixture.weights, "Restoring the original file must recover the current store.")
    }

    private static func checkSandbox(bundleID: String) throws {
        let sandbox = "com.apple.security.app-sandbox"
        var caller: SecCode?
        var code: SecStaticCode?
        var info: CFDictionary?
        guard SecCodeCopySelf([], &caller) == errSecSuccess, let caller,
              SecCodeCopyStaticCode(caller, [], &code) == errSecSuccess, let code,
              SecCodeCopySigningInformation(code, SecCSFlags(rawValue: kSecCSSigningInformation), &info) == errSecSuccess,
              let entitlements = (info as NSDictionary?)?[kSecCodeInfoEntitlementsDict] as? [String: Bool],
              entitlements == [sandbox: true],
              let task = SecTaskCreateFromSelf(nil),
              SecTaskCopyValueForEntitlement(task, sandbox as CFString, nil) as? Bool == true,
              URL.applicationSupportDirectory.path.contains("/Library/Containers/\(bundleID)/Data/") else {
            throw Failure("The running test app must use its own sandbox with only the App Sandbox entitlement.")
        }
    }

    private static func waitForAnswer(_ profile: CoachProfile, in chats: CoachChats) async throws {
        let deadline = ContinuousClock.now + .seconds(4)
        while chats.busy.contains(profile.id), ContinuousClock.now < deadline {
            try await Task.sleep(for: .milliseconds(20))
        }
        try require(!chats.busy.contains(profile.id), "Timed out waiting for \(profile.title).")
    }

    private static func render(_ view: some View) throws -> Data {
        guard let image = ImageRenderer(content: view).cgImage,
              let sample = CGContext(data: nil, width: 32, height: 32, bitsPerComponent: 8, bytesPerRow: 0,
                                     space: CGColorSpaceCreateDeviceRGB(), bitmapInfo: CGImageAlphaInfo.noneSkipLast.rawValue),
              let pixels = sample.data?.assumingMemoryBound(to: UInt8.self),
              let png = NSBitmapImageRep(cgImage: image).representation(using: .png, properties: [:]) else {
            throw Failure("Could not render the SwiftUI conversation to an offscreen bitmap.")
        }
        sample.draw(image, in: CGRect(x: 0, y: 0, width: sample.width, height: sample.height))
        let nonwhite = (0..<sample.height).contains { row in
            (0..<sample.width).contains { column in pixels[row * sample.bytesPerRow + column * 4] < 240 }
        }
        try require(nonwhite, "The rendered SwiftUI conversation was blank.")
        return png
    }

    private static func require(_ condition: @autoclosure () -> Bool, _ message: String) throws {
        guard condition() else { throw Failure(message) }
    }

    private struct Failure: LocalizedError {
        let errorDescription: String?
        init(_ message: String) { errorDescription = message }
    }
}
