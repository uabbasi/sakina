import SakinaCore
import SwiftUI

typealias AnswerMode = SakinaCore.AnswerMode

struct AnswerRoutePicker: View {
    @ObservedObject var model: AppModel

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            Text("Where should Sakina answer?").font(.headline)
            if model.ai.route == .off {
                Text("Your previous choice paused AI. Choose an option when you’re ready to use it.").font(.callout)
            }
            option(.mac, "Questions and summaries stay on this Mac.", "mac")
            option(.localFirst, "Get an answer here first. You can then review a question and passage and choose to send them to ChatGPT.", "localFirst")
            option(.subscription, "When you ask, send your question and one matching note passage to your ChatGPT plan. You can preview and shorten the message first. Automatic summaries stay on this Mac.", "subscription")
        }.fixedSize(horizontal: false, vertical: true)
    }

    private func option(_ route: AnswerRoute, _ detail: String, _ id: String) -> some View {
        Button { model.ai.route = route } label: {
            HStack(alignment: .top, spacing: 8) {
                Image(systemName: model.ai.route == route ? "largecircle.fill.circle" : "circle")
                    .foregroundStyle(model.ai.route == route ? Color.accentColor : .secondary)
                VStack(alignment: .leading, spacing: 2) {
                    Text(route.rawValue).fontWeight(.semibold)
                    Text(detail).font(.callout).foregroundStyle(.secondary)
                }
                Spacer(minLength: 0)
            }.padding(.vertical, 3).contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityAddTraits(model.ai.route == route ? .isSelected : [])
        .accessibilityIdentifier("ai.route." + id)
    }
}

struct AISetupView: View {
    @ObservedObject var model: AppModel
    @State private var confirmReset = false
    @State private var confirmOldKeys = false

    var body: some View {
        VStack(alignment: .leading, spacing: 16) {
            AnswerRoutePicker(model: model)
            if model.ai.route.allowsCloud {
                ChatGPTAccountSettings(connection: model.chatGPT)
            }
            if model.ai.route != .off {
                Divider()
                Text("Model on this Mac").font(.headline)
                Picker("Model on this Mac", selection: $model.ai.engine) {
                    ForEach(MacEngine.allCases, id: \.self) { engine in
                        Text(model.downloadedModel(for: engine)?.artifact.displayName ?? engine.rawValue).tag(engine)
                    }
                }.pickerStyle(.radioGroup).labelsHidden().accessibilityIdentifier("ai.localEngine")
                if let download = model.downloadedModel(for: model.ai.engine) {
                    QwenSetupView(model: download)
                } else {
                    Text(model.modelStatus).font(.callout).foregroundStyle(.secondary)
                }
                Toggle("Automatic summaries on this Mac", isOn: $model.ai.automaticSummaries)
                    .toggleStyle(.checkbox).accessibilityIdentifier("ai.summaries")
                Text("Summarize new information from the sources you connect.").font(.callout).foregroundStyle(.secondary)
            }
            if model.legacyAIKeys {
                Button("Remove unused API keys from the previous preview…") { confirmOldKeys = true }
                    .confirmationDialog("Remove Sakina’s old API keys from this Mac?", isPresented: $confirmOldKeys) {
                        Button("Remove old keys", role: .destructive, action: model.removeLegacyAIKeys)
                        Button("Cancel", role: .cancel) {}
                    }
            }
            HStack {
                Button("Export AI preferences…") { model.exportAIPreferences() }
                Button("Forget AI preferences…") { confirmReset = true }
            }
        }
        .confirmationDialog("Forget your AI preferences?", isPresented: $confirmReset) {
            Button("Forget preferences", role: .destructive) { model.forgetAIPreferences() }
            Button("Cancel", role: .cancel) {}
        } message: { Text("Sakina will use its starting choices again. You can manage your ChatGPT sign-in separately.") }
    }
}
