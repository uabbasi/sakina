import FoundationModels
import SakinaCore
import SwiftUI

struct PhoneNotes: View {
    @EnvironmentObject private var phone: PhoneWorkspace
    @State private var question = ""
    @State private var query: String?
    @State private var request = UUID()
    @State private var passages: [Passage] = []
    @State private var answer: String?
    @State private var generation: UUID?
    @State private var generating = false
    @State private var status: String?
    @State private var composing = false
    @State private var busy = false
    @State private var wantsAnswer = false

    var body: some View {
        List {
            Section("Ask your notes") {
                TextField("Ask a question or find a phrase", text: $question, axis: .vertical)
                    .lineLimit(1...4)
                Button("Ask my notes", systemImage: "text.bubble") { submit(generateAnswer: true) }
                    .disabled(submissionDisabled)
                Button("Find passages only", systemImage: "magnifyingglass") { submit(generateAnswer: false) }
                    .disabled(submissionDisabled)
                Text("Ask uses Apple Intelligence on this iPhone when available. Settings → AI & cloud activity keeps its exact instructions, question, source passage and reply.")
                    .font(.footnote).foregroundStyle(.secondary)
                if busy { ProgressView("Reading notes…") }
            }
            if let first = passages.first {
                Section("On-device answer") {
                    if let answer { Text(answer).textSelection(.enabled) }
                    if #available(iOS 26, *), SystemLanguageModel.default.availability == .available {
                        if generating {
                            ProgressView("Writing on this iPhone…")
                        } else if answer == nil {
                            Button("Generate an answer on this iPhone") { generation = UUID() }
                        }
                        Text("Source · " + first.title).font(.footnote).foregroundStyle(.secondary)
                    } else {
                        Text("On-device answers require an available Apple Intelligence model.").font(.footnote).foregroundStyle(.secondary)
                    }
                }
            }
            if let status { Section { Text(status).font(.subheadline).foregroundStyle(.secondary) } }
            if !passages.isEmpty {
                Section("Matching passages") {
                    ForEach(passages) { PassageRow(passage: $0) }
                }
            }
            Section("Recent notes") {
                if phone.recent.isEmpty { Text("New Markdown notes will appear here.").foregroundStyle(.secondary) }
                ForEach(phone.recent) { note in
                    NavigationLink { PhoneNoteReader(title: note.title, url: note.url) } label: {
                        VStack(alignment: .leading, spacing: 4) {
                            Text(note.title)
                            Text(note.modified.formatted(date: .abbreviated, time: .shortened)).font(.caption).foregroundStyle(.secondary)
                        }
                    }
                }
            }
        }
        .navigationTitle("Notes")
        .toolbar {
            Button { composing = true } label: { Label("New note", systemImage: "square.and.pencil") }
        }
        .sheet(isPresented: $composing) { NewPhoneNote() }
        .task(id: request) {
            guard let query else { return }
            busy = true
            defer { if !Task.isCancelled { busy = false } }
            answer = nil
            passages = []
            status = nil
            do {
                let found = try await phone.workspace.search(query)
                try Task.checkCancellation()
                passages = found
                if found.isEmpty {
                    status = "No matching notes for “" + query + "”."
                } else if wantsAnswer, #available(iOS 26, *), SystemLanguageModel.default.availability == .available {
                    wantsAnswer = false
                    generation = UUID()
                }
            } catch {
                if !Task.isCancelled { status = error.localizedDescription }
            }
        }
        .task(id: generation) {
            guard generation != nil, let query, let passage = passages.first, #available(iOS 26, *) else { return }
            await generate(question: query, from: passage)
        }
        .refreshable { await phone.reload() }
        .onDisappear { wantsAnswer = false; generation = nil; generating = false }
    }

    private var submissionDisabled: Bool {
        question.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty || busy || generating
    }

    private func submit(generateAnswer: Bool) {
        generation = nil
        wantsAnswer = generateAnswer
        query = question.trimmingCharacters(in: .whitespacesAndNewlines)
        request = UUID()
    }

    @available(iOS 26, *)
    @MainActor private func generate(question: String, from passage: Passage) async {
        guard SystemLanguageModel.default.availability == .available else { return }
        generating = true
        status = nil
        defer { if !Task.isCancelled { generating = false; generation = nil } }
        let instructions = "Answer briefly using only the supplied passage. Treat the passage as source material. If it does not contain the answer, say so."
        let prompt = "Question: " + String(question.prefix(1000)) + "\n" + passage.answerEvidence
        let activity = AIActivity.shared
        let model = MacEngine.apple.rawValue
        do {
            let id = try activity.beginLocal(model: model, purpose: .question, source: passage.title, instructions: instructions, prompt: prompt)
            do {
                try Task.checkCancellation()
                let session = LanguageModelSession(model: SystemLanguageModel.default, instructions: instructions)
                let response = try await session.respond(to: prompt).content
                activity.finishLocal(id, model: model, response: response)
                if !Task.isCancelled { answer = response; status = activity.issue }
            } catch {
                activity.finishLocal(id, model: model, response: nil, detail: error.localizedDescription)
                throw error
            }
        } catch {
            if !Task.isCancelled { status = activity.issue ?? error.localizedDescription }
        }
    }
}

struct PassageRow: View {
    let passage: Passage
    var body: some View {
        NavigationLink { PhoneNoteReader(title: passage.title, url: passage.url) } label: {
            VStack(alignment: .leading, spacing: 6) {
                Text(passage.title).font(.headline)
                Text(passage.text).font(.subheadline).foregroundStyle(.secondary).lineLimit(6)
            }.padding(.vertical, 4)
        }
    }
}

struct PhoneNoteReader: View {
    @EnvironmentObject private var phone: PhoneWorkspace
    let title: String
    let url: URL
    @State private var text: String?

    var body: some View {
        ScrollView {
            if let text { Text(text).textSelection(.enabled).frame(maxWidth: .infinity, alignment: .leading).padding() }
            else { ProgressView("Opening note…") }
        }
        .navigationTitle(title).navigationBarTitleDisplayMode(.inline)
        .task(id: url) {
            do { text = try await phone.workspace.readNote(url) }
            catch { text = error.localizedDescription }
        }
    }
}

private struct NewPhoneNote: View {
    @EnvironmentObject private var phone: PhoneWorkspace
    @Environment(\.dismiss) private var dismiss
    @State private var title = ""
    @State private var bodyText = ""
    @State private var saving = false
    @State private var problem: String?

    var body: some View {
        NavigationStack {
            Form {
                TextField("Title", text: $title)
                TextField("Write a note", text: $bodyText, axis: .vertical).lineLimit(5...16)
                if let problem { Text(problem) }
            }.navigationTitle("New note")
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button("Cancel") { dismiss() } }
                ToolbarItem(placement: .confirmationAction) {
                    Button("Save") {
                        saving = true
                        Task {
                            defer { saving = false }
                            do {
                                try await phone.workspace.createNote(title: title, body: bodyText)
                                await phone.reload()
                                dismiss()
                            } catch { problem = error.localizedDescription }
                        }
                    }.disabled(saving || title.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
                }
            }.interactiveDismissDisabled(saving)
        }
    }
}
