import AppKit
import SakinaCore
import SwiftUI
import UniformTypeIdentifiers

@MainActor
struct HermesSkillsView: View {
    @ObservedObject var model: AppModel
    @ObservedObject var rhythm: RhythmStore
    @AppStorage("hermes.reviewedSkill") private var saved: Data?
    @AppStorage(HermesRuntime.preference) private var hermesEnabled = false
    @State private var pending: HermesSkill?
    @State private var issue: String?
    @State private var job: Task<Void, Never>?
    @State private var result: LocalGeneration?
    @State private var sourceDraft: String?
    @State private var runIssue: String?
    @State private var confirmingRemoval = false

    private var selected: HermesSkill? { saved.flatMap { try? JSONDecoder().decode(HermesSkill.self, from: $0) } }
    private var snapshot: HermesBriefSnapshot? { HermesExchange.current(rhythm) }

    private var unavailable: String? {
        guard model.ai.route != .off else { return "AI is paused. You can read the brief facts below." }
        let ready = model.downloadedModel(for: model.ai.engine).map { $0.state == .ready && $0.unavailableReason == nil }
        guard ready ?? LocalAnswer.appleReady else {
            return "\(model.ai.engine.rawValue) is unavailable on this Mac. You can read the brief facts below."
        }
        return nil
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            Text("Run a skill on this Mac").font(.title2.weight(.semibold)).accessibilityAddTraits(.isHeader)
            if let pending {
                Text("Review skill").font(.headline).accessibilityIdentifier("hermes.review")
                Text(verbatim: pending.name.replacingOccurrences(of: "-", with: " ").capitalized).fontWeight(.semibold)
                Text(verbatim: pending.name).font(.caption.monospaced()).foregroundStyle(.secondary)
                Text(verbatim: pending.summary)
                Text(verbatim: pending.instructions).textSelection(.enabled)
                if pending == selected {
                    Button("Done") { self.pending = nil }
                } else {
                    HStack {
                        Button(saved == nil ? "Use this skill" : "Replace saved skill") { save(pending) }
                            .buttonStyle(.borderedProminent).accessibilityIdentifier("hermes.use")
                        Button("Cancel") { self.pending = nil; issue = nil }
                    }
                }
            } else {
                Text("Try the starter or choose a SKILL.md file. Sakina uses its written instructions with the lines in your morning brief.")
                    .font(.callout).foregroundStyle(.secondary)
                HStack {
                    Button("Review Sakina Daily Brief") { review(starterURL) }
                        .buttonStyle(.borderedProminent).accessibilityIdentifier("hermes.starter")
                    Button("Choose an instruction file…", action: choose).accessibilityIdentifier("hermes.import")
                }
                if let skill = selected {
                    Divider()
                    HStack {
                        Text(verbatim: skill.name.replacingOccurrences(of: "-", with: " ").capitalized).font(.headline)
                        Spacer()
                        removeButton
                    }
                    Text(verbatim: skill.summary)
                    Button("Review instructions") { clearRun(); pending = skill; issue = nil }
                    runSection(skill)
                    if let runIssue { Text(verbatim: runIssue).font(.callout).accessibilityIdentifier("hermes.run.issue") }
                } else if saved != nil {
                    Text("Sakina couldn’t read the skill saved on this Mac.")
                    removeButton
                }
            }
            if let issue { Text(verbatim: issue).foregroundStyle(.secondary) }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .onChange(of: snapshot) { _, _ in inputsChanged() }
        .onChange(of: rhythm.input) { _, _ in inputsChanged() }
        .onChange(of: saved) { _, _ in clearRun() }
        .onChange(of: hermesEnabled) { _, _ in clearRun() }
        .onChange(of: model.inferenceRevision) { _, _ in inputsChanged() }
        .onChange(of: unavailable) { _, _ in inputsChanged() }
        .onDisappear(perform: clearRun)
        .confirmationDialog("Remove saved skill?", isPresented: $confirmingRemoval) {
            Button("Remove skill", role: .destructive) { clearRun(); saved = nil; issue = nil }
        }
    }

    private var removeButton: some View {
        Button("Remove…") { confirmingRemoval = true }.accessibilityIdentifier("hermes.remove")
    }

    @ViewBuilder private func runSection(_ skill: HermesSkill) -> some View {
        if let snapshot {
            Divider()
            Text(snapshot.example ? "From the example brief" : "From your morning brief").font(.headline)
            if let unavailable { Text(verbatim: unavailable).font(.callout).accessibilityIdentifier("hermes.status") }
            Text(verbatim: snapshot.facts.joined(separator: "\n")).textSelection(.enabled).accessibilityIdentifier("hermes.facts")
            Button("Run on this Mac") { run(skill, with: snapshot) }
                .disabled(unavailable != nil || job != nil).accessibilityIdentifier("hermes.run")
            if job != nil { ProgressView("Running \(skill.name) on this Mac…").controlSize(.small) }
            if result != nil, hermesEnabled && HermesRuntime.available {
                Text("Brief read by " + HermesRuntime.title + " on this Mac").font(.caption).foregroundStyle(.secondary)
            }
            if let sourceDraft, let result {
                Text("From the brief").font(.headline).accessibilityIdentifier("hermes.sourceDraft")
                Text(verbatim: sourceDraft).textSelection(.enabled).accessibilityIdentifier("hermes.result")
                Text("\(result.model) returned a different draft in \(result.durationText). These lines come from your brief. Read the model’s reply in AI & cloud activity.")
                    .font(.caption).foregroundStyle(.secondary).accessibilityIdentifier("hermes.attemptCredit")
            } else if let result {
                Text("Short draft").font(.headline)
                Text(verbatim: result.text).textSelection(.enabled).accessibilityIdentifier("hermes.result")
                Text("This run produced a text draft. Checking other apps, sending messages and updating tasks are separate actions.")
                    .font(.callout).foregroundStyle(.secondary)
                Text(verbatim: result.credit + (model.ai.engine == .apple ? "" : " · Up to \(LocalModelArtifact.skillReplyTokens) generated tokens"))
                    .font(.caption).foregroundStyle(.secondary).accessibilityIdentifier("hermes.modelCredit")
            }
        } else if rhythm.input?.enabled == true, rhythm.brief == nil {
            Button("Prepare morning brief", action: rhythm.refreshBrief)
        } else if rhythm.input?.enabled == true {
            Text("Try the fictional example day in Today, or connect a source with facts for your morning brief.")
                .font(.callout).foregroundStyle(.secondary)
        } else {
            Text("Turn on “Prepare my day on this Mac” in Today preferences to use a skill with a morning brief.")
                .font(.callout).foregroundStyle(.secondary)
        }
    }

    private var starterURL: URL { HermesExchange.connectorURL.appendingPathComponent("SKILL.md") }

    private func choose() {
        let panel = NSOpenPanel()
        #if SAKINA_UI_TESTING
        if let path = ProcessInfo.processInfo.environment["SAKINA_IMPORT_DIRECTORY"] {
            panel.directoryURL = URL(fileURLWithPath: path, isDirectory: true)
        }
        #endif
        panel.allowedContentTypes = [UTType(filenameExtension: "md") ?? .plainText]
        panel.prompt = "Review skill"
        panel.message = "Choose a SKILL.md file to review its instructions."
        guard panel.runModal() == .OK, let url = panel.url else { return }
        let access = url.startAccessingSecurityScopedResource()
        defer { if access { url.stopAccessingSecurityScopedResource() } }
        review(url)
    }

    private func review(_ url: URL) {
        do {
            pending = try HermesSkill.read(at: url)
            clearRun()
            issue = nil
        } catch { issue = error.localizedDescription }
    }

    private func save(_ skill: HermesSkill) {
        do {
            saved = try JSONEncoder().encode(skill)
            pending = nil
            issue = nil
        } catch { issue = "Sakina couldn’t save the skill on this Mac." }
    }

    private func run(_ skill: HermesSkill, with brief: HermesBriefSnapshot) {
        guard unavailable == nil, job == nil else { return }
        clearRun()
        let scope = rhythm.input
        let revision = model.inferenceRevision
        let instructions = "You are writing inside the Sakina app. Apply the reviewed skill to the Sakina facts in this message. The facts have already been supplied. Address the reader as you. Use names, dates and times only when they appear in a fact. You have no tools. Return only the requested short draft."
        let isStarter = (try? HermesSkill.read(at: starterURL)) == skill
        let label = brief.example ? "Example brief" : "Morning brief"
        let useHermes = hermesEnabled && HermesRuntime.available
        func makePrompt(_ lines: [String]) -> String {
            let facts = lines.joined(separator: "\n")
            return """
            Reviewed skill
            \(skill.instructions)

            \(label)
            Sakina facts (\(brief.facts.count) supplied)
            \(facts)

            Write the short draft now using these Sakina facts.
            """
        }
        job = Task {
            @MainActor func current() async -> Bool {
                guard !Task.isCancelled else { return false }
                let verified = await HermesExchange.verify(brief, scope: scope, rhythm: rhythm, model: model)
                guard !Task.isCancelled else { return false }
                guard verified, model.inferenceRevision == revision, rhythm.input == scope, snapshot == brief,
                      selected == skill, (hermesEnabled && HermesRuntime.available) == useHermes, unavailable == nil else { inputsChanged(); return false }
                return true
            }
            guard await current() else { return }
            let lines: [String]
            do { lines = useHermes ? try await HermesRuntime.readBrief(brief.facts) : brief.facts }
            catch {
                guard await current() else { return }
                job = nil; runIssue = error.localizedDescription
                return
            }
            guard await current() else { return }
            let prompt = makePrompt(lines)
            let source = useHermes ? skill.name + " · " + HermesRuntime.title : skill.name
            let reply = await model.localReply(purpose: .hermesSkill, source: source, instructions: instructions, prompt: prompt) {
                try $0.skillPrompt(instructions: instructions, input: prompt)
            }
            guard await current() else { return }
            job = nil
            switch reply {
            case .generated(let answer):
                result = answer
                if isStarter { sourceDraft = brief.starterFallback(for: answer.text) }
            case .failed(let reason), .unavailable(let reason): runIssue = reason
            }
        }
    }

    private func inputsChanged() {
        guard job != nil || result != nil else { return }
        clearRun()
        runIssue = "The brief or AI settings changed. Review the current facts before running the skill again."
    }

    private func clearRun() {
        job?.cancel()
        job = nil
        result = nil
        sourceDraft = nil
        runIssue = nil
    }
}
