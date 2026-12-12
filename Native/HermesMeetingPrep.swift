import SakinaCore
import SwiftUI

@MainActor
struct HermesMeetingPrep: View {
    @ObservedObject var rhythm: RhythmStore
    @ObservedObject var model: AppModel
    let event: RhythmEvent
    @AppStorage(HermesRuntime.preference) private var enabled = false
    @State private var review: Review?
    @State private var excerpt = ""
    @State private var job: Task<Void, Never>?
    @State private var result: Result?
    @State private var issue: String?

    private struct Review {
        let id = UUID()
        let title: String
        let original: String
        let note: Passage?
        let event: RhythmEvent
        let vaultScope: UUID
        let accountRevision: Int?
        let engine: MacEngine
        let modelName: String
        let inferenceRevision: Int
    }

    private struct Result {
        let items: [HermesRuntime.MeetingItem]
        let generation: LocalGeneration
    }

    private static let exampleTitle = "What should the Harbor tide chart handout say about the weather?"
    private static let exampleExcerpt = """
    The harbor workshop starts by reading a tide chart. We agreed to include a weather note. Which conditions can make predictions inaccurate?

    NOAA Tides & Currents: We cannot predict the effect that wind, rain, freshwater runoff, and other short-term meteorological events will have on the tides.
    """
    private static let exampleSource = URL(string: "https://tidesandcurrents.noaa.gov/faq.html")!

    private var modelName: String {
        model.downloadedModel(for: model.ai.engine)?.artifact.displayName ?? model.ai.engine.rawValue
    }

    private var unavailable: String? {
        if model.ai.route == .off { return "AI is paused. Your plain meeting prep is available." }
        let ready = model.downloadedModel(for: model.ai.engine).map { $0.state == .ready && $0.unavailableReason == nil }
        return ready ?? LocalAnswer.appleReady ? nil : "\(modelName) is unavailable. Your plain meeting prep is available."
    }

    var body: some View {
        if enabled, HermesRuntime.meetingAvailable {
            VStack(alignment: .leading, spacing: 9) {
                if let review {
                    reviewPanel(review)
                } else {
                    if rhythm.input?.example == false, let note = rhythm.notes.first {
                        Button("Review a note for Hermes…") { startReview(note: note) }
                            .accessibilityIdentifier("rhythm.prep.hermes.review")
                    }
                    Button("Try fictional meeting prep with Hermes…") { startReview(note: nil) }
                        .accessibilityIdentifier("rhythm.prep.hermes.example")
                }
                if let unavailable { Text(verbatim: unavailable).font(.caption).foregroundStyle(.secondary) }
                if let issue { Text(verbatim: issue).font(.callout).accessibilityIdentifier("rhythm.prep.hermes.issue") }
            }
            .onChange(of: event) { _, _ in invalidate() }
            .onChange(of: rhythm.notes.first) { _, _ in
                if review?.note != nil { invalidate() }
            }
            .onChange(of: model.coachVaultScope) { _, _ in
                if review?.note != nil { invalidate() }
            }
            .onChange(of: model.inferenceRevision) { _, _ in invalidate() }
            .onChange(of: unavailable) { _, _ in
                if unavailable != nil { invalidate() }
            }
            .onDisappear(perform: clear)
        }
    }

    private func reviewPanel(_ review: Review) -> some View {
        let valid = excerpt.utf8.count <= 2000 && ReviewedExcerpt.isValid(excerpt, within: review.original)
        return VStack(alignment: .leading, spacing: 9) {
            Text(review.note == nil ? "Fictional meeting and public research" : "Review meeting prep")
                .font(.headline)
            Text(verbatim: review.title).font(.callout).textSelection(.enabled)
            if let note = review.note {
                Text("Source · " + note.title).font(.caption).foregroundStyle(.secondary)
            } else {
                Link("NOAA Tides & Currents · Tide prediction accuracy", destination: Self.exampleSource)
                    .font(.caption)
                Text("The workshop is fictional. The NOAA excerpt is supplied with the example.").font(.caption)
            }
            Text("You can shorten the excerpt by deleting text.").font(.caption).foregroundStyle(.secondary)
            TextEditor(text: $excerpt).font(.callout).frame(minHeight: 90, idealHeight: 110)
                .accessibilityLabel("Exact reviewed excerpt").accessibilityIdentifier("rhythm.prep.hermes.excerpt")
                .disabled(job != nil || result != nil)
            Text("Plain meeting prep").font(.subheadline.weight(.semibold))
            Text(verbatim: RhythmStore.prepExcerpt(valid ? excerpt : review.original)).font(.callout)
                .fixedSize(horizontal: false, vertical: true).accessibilityIdentifier("rhythm.prep.hermes.plain")
            Text(verbatim: HermesRuntime.title + " · Meeting Action Items · " + review.modelName)
                .font(.caption.weight(.medium)).accessibilityIdentifier("rhythm.prep.hermes.runtime")
            if let result {
                Text("Hermes draft · " + result.generation.durationText + " on this Mac").font(.subheadline.weight(.semibold))
                    .accessibilityIdentifier("rhythm.prep.hermes.result")
                ForEach(result.items) { item in
                    VStack(alignment: .leading, spacing: 2) {
                        Text(item.kind.title).font(.caption.weight(.semibold))
                        Text(verbatim: "“" + item.quote + "”").font(.callout).textSelection(.enabled)
                    }
                }
                if result.items.isEmpty {
                    Text("The model returned no items supported by this excerpt.").font(.callout)
                }
            } else {
                Text("Run one draft using this title and excerpt. The local run is saved in AI & cloud activity.")
                    .font(.caption).foregroundStyle(.secondary)
                if !valid {
                    Text("Keep one continuous excerpt from the original note, up to 2,000 bytes.")
                        .font(.caption).foregroundStyle(.secondary)
                }
            }
            HStack {
                if result == nil {
                    Button("Run once on this Mac", action: run).buttonStyle(.borderedProminent)
                        .disabled(job != nil || !valid || unavailable != nil)
                        .accessibilityIdentifier("rhythm.prep.hermes.run")
                }
                Button(job != nil ? "Stop" : result == nil ? "Cancel" : "Close", action: clear)
                    .buttonStyle(.borderless).accessibilityIdentifier("rhythm.prep.hermes.close")
                if job != nil { ProgressView().controlSize(.small) }
            }
        }
        .padding(12).background(.background, in: RoundedRectangle(cornerRadius: 8))
    }

    private func startReview(note: Passage?) {
        clear()
        let title = note == nil ? Self.exampleTitle : event.title
        let original = note?.text ?? Self.exampleExcerpt
        guard title.utf8.count <= 512 else {
            issue = "This meeting title is too long for the Hermes trial."
            return
        }
        review = Review(title: title, original: original, note: note, event: event, vaultScope: model.coachVaultScope,
                        accountRevision: rhythm.input?.accountRevision, engine: model.ai.engine,
                        modelName: modelName, inferenceRevision: model.inferenceRevision)
        excerpt = original
    }

    private func run() {
        guard let review, job == nil, current(review), excerpt.utf8.count <= 2000,
              ReviewedExcerpt.isValid(excerpt, within: review.original) else { return }
        guard HermesRuntime.claimMeeting(review.id) else {
            issue = "Hermes is already preparing a meeting in another window."
            return
        }
        let approved = excerpt
        issue = nil
        job = Task {
            defer {
                HermesRuntime.releaseMeeting(review.id)
                if !Task.isCancelled { job = nil }
            }
            guard await verify(review) else { invalidateIfRunning(); return }
            do {
                let request = try await HermesRuntime.prepareMeeting(title: review.title, excerpt: approved)
                guard current(review) else { invalidateIfRunning(); return }
                let reply = await model.localReply(purpose: .hermesMeeting, source: HermesRuntime.title + " · Meeting Action Items",
                                                  instructions: request.instructions, prompt: request.prompt) {
                    try $0.skillPrompt(instructions: request.instructions, input: request.prompt)
                }
                guard await verify(review) else { invalidateIfRunning(); return }
                switch reply {
                case .generated(let generation):
                    guard generation.model == review.modelName else { throw HermesRuntime.Issue.changed }
                    let items = try await HermesRuntime.finishMeeting(title: review.title, excerpt: approved, response: generation.text)
                    guard await verify(review) else { invalidateIfRunning(); return }
                    result = Result(items: items, generation: generation)
                case .failed(let reason), .unavailable(let reason):
                    issue = reason
                }
            } catch {
                guard current(review) else { invalidateIfRunning(); return }
                issue = "Hermes couldn’t return a draft supported by the reviewed excerpt."
            }
        }
    }

    private func current(_ review: Review) -> Bool {
        guard !Task.isCancelled, self.review?.id == review.id, enabled, HermesRuntime.meetingAvailable, unavailable == nil,
              model.inferenceRevision == review.inferenceRevision, model.ai.engine == review.engine,
              rhythm.input?.enabled == true, rhythm.prepOpen || rhythm.hasPrepInterrupt else { return false }
        guard let note = review.note else { return true }
        return model.coachVaultScope == review.vaultScope && rhythm.input?.watchesNotes == true &&
            rhythm.input?.example == false && rhythm.input?.accountRevision == review.accountRevision &&
            rhythm.next == review.event && rhythm.next?.title.utf8.elementsEqual(review.title.utf8) == true &&
            sameNote(rhythm.notes.first, as: note)
    }

    private func verify(_ review: Review) async -> Bool {
        rhythm.synchronize?(false)
        guard current(review) else { return false }
        if let note = review.note {
            let fresh = await model.rhythmPrep(for: review.title).first
            guard sameNote(fresh, as: note) else { rhythm.synchronize?(true); return false }
        }
        rhythm.synchronize?(false)
        return current(review)
    }

    private func sameNote(_ candidate: Passage?, as note: Passage) -> Bool {
        guard let candidate else { return false }
        return candidate.url == note.url && candidate.title.utf8.elementsEqual(note.title.utf8) &&
            candidate.text.utf8.elementsEqual(note.text.utf8)
    }

    private func invalidateIfRunning() {
        if !Task.isCancelled { invalidate() }
    }

    private func invalidate() {
        guard review != nil else { return }
        clear()
        issue = "The meeting, note or model changed. Review the current excerpt to run again."
    }

    private func clear() {
        job?.cancel()
        job = nil
        review = nil
        excerpt = ""
        result = nil
        issue = nil
    }
}
