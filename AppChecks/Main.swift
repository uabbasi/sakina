import AppKit

@main
enum AppCheckMain {
    @MainActor
    static func main() {
        let app = NSApplication.shared
        app.setActivationPolicy(.accessory)
        Task { @MainActor in
            do {
                try await AppCheck.run()
                print("Sakina app checks passed")
                exit(EXIT_SUCCESS)
            } catch {
                FileHandle.standardError.write(Data(("Sakina app check failed: \(error.localizedDescription)\n").utf8))
                exit(EXIT_FAILURE)
            }
        }
        app.run()
    }
}
