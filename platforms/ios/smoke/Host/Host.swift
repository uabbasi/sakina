import SwiftUI

// Xcode needs a runner target. The UI tests launch the separately installed
// Rune preview by bundle ID, leaving both the reference app and its data alone.
@main
struct TestHost: App {
    var body: some Scene { WindowGroup { Text("Sakina preview tests") } }
}
