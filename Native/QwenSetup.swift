import SwiftUI

struct QwenSetupView: View {
    @ObservedObject var model: QwenModel

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            Text("\(model.artifact.displayName) answers from one note passage on this Mac. The optional download is \(model.artifact.downloadSize) from Hugging Face.")
                .foregroundStyle(.secondary)
            if model.artifact == .gemma {
                Link("Gemma terms of use", destination: URL(string: "https://ai.google.dev/gemma/terms")!)
            }
            if let reason = model.unavailableReason {
                Text(reason)
            } else {
                if ProcessInfo.processInfo.physicalMemory < 16 * 1_073_741_824 {
                    Text("On Macs with less than 16 GB, this model is experimental. Passage search is always available.").font(.caption)
                }
                switch model.state {
                case .missing:
                    Button("Download \(model.artifact.name) (\(model.artifact.downloadSize))", action: model.install)
                case .downloading(let progress):
                    ProgressView(value: progress) {
                        Text("Downloading \(model.artifact.name) · \(Int(progress * 100))%")
                    }
                    Button("Cancel download", action: model.cancelInstall)
                case .verifying:
                    ProgressView("Checking the download…").controlSize(.small)
                    Button("Cancel", action: model.cancelInstall)
                case .ready:
                    Label("Downloaded · ready offline", systemImage: "checkmark.circle")
                    Button("Remove downloaded model", action: model.remove)
                case .damaged:
                    Text("The saved model is damaged. Remove it to download a fresh copy.")
                    Button("Remove damaged model", action: model.remove)
                }
            }
            if let issue = model.issue { Text(issue).font(.callout) }
        }
    }
}
