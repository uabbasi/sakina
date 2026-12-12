import SakinaCore
import SwiftUI

struct InspectAIText: View {
    let title: String
    let text: String
    @State private var expanded = false

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            Button { expanded.toggle() } label: {
                Label(expanded ? "Hide " + title : "Show " + title, systemImage: "doc.text.magnifyingglass")
                    .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .accessibilityValue(expanded ? "Expanded" : "Collapsed")
            if expanded {
                Text(verbatim: text).textSelection(.enabled)
                    .accessibilityIdentifier("ai.inspectedText")
            }
        }.font(.callout)
    }
}

struct HostedQuestionReview: View {
    @ObservedObject var model: AppModel
    @ObservedObject var chatGPT: ChatGPTConnection
    let question: String
    let excerpt: String
    let reviewID: UUID
    @State private var editing = false
    @State private var draft = ""
    @State private var shortening = false
    @State private var detail: String?

    private var sharedText: String { editing ? draft : excerpt }
    private var canSend: Bool { !shortening && ReviewedExcerpt.isValid(sharedText, within: excerpt) }

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            Text("Review what you’ll send to ChatGPT").font(.headline)
            Text(chatGPT.activeAccount.map { "To " + $0.label + " at OpenAI" } ?? "To your ChatGPT account at OpenAI")
                .font(.callout).foregroundStyle(.secondary)
            Text(question).fontWeight(.medium).textSelection(.enabled)
            if editing {
                Text("Keep one continuous part of the excerpt. Remove the title line if you want it to stay private.")
                    .font(.callout)
                TextEditor(text: Binding(get: { draft }, set: { draft = $0; detail = nil }))
                    .frame(minHeight: 72).disabled(shortening)
                    .accessibilityLabel("Excerpt to send")
                if shortening {
                    HStack {
                        ProgressView().controlSize(.small)
                        Text("Finding a shorter passage on this Mac…")
                        Button("Stop shortening") { shortening = false }
                    }
                } else {
                    HStack {
                        Button("Find a shorter passage on this Mac") { detail = nil; shortening = true }
                            .disabled(!canSend)
                        Button("Restore original excerpt") { editing = false; detail = nil }
                    }
                }
                if !ReviewedExcerpt.isValid(draft, within: excerpt) {
                    Text("Choose text that appears together in the original note to send it.").font(.callout)
                }
                if let detail { Text(detail).font(.caption) }
            } else {
                Text(excerpt).textSelection(.enabled)
                    .padding(10).frame(maxWidth: .infinity, alignment: .leading)
                    .background(.quaternary.opacity(0.5), in: RoundedRectangle(cornerRadius: 8))
                Button("Share less") { draft = excerpt; editing = true }
            }
            InspectAIText(title: "exact message, including instructions",
                          text: ChatGPTPlanInference.reviewedInput(question: question, excerpt: sharedText))
            if let account = chatGPT.activeAccount, account.canUsePlan, chatGPT.busy == nil {
                if let status = chatGPT.status { Text(status).font(.callout) }
                HStack {
                    Button("Send to ChatGPT") {
                        model.sendReviewedQuestion(usingPlan: account.id, excerpt: sharedText, reviewID: reviewID, question: question)
                    }.buttonStyle(.borderedProminent).disabled(!canSend)
                    Button("Cancel") { model.cancelAsk() }
                }
            } else {
                ChatGPTAccountSettings(connection: chatGPT)
                Button("Cancel") { model.cancelAsk() }
            }
        }
        .task(id: shortening) { if shortening { await findShorterPassage() } }
        .onDisappear {
            shortening = false
            // Leaving an edited review must not resurrect its full excerpt on return.
            if editing, model.reviewID == reviewID, model.pendingQuestion?.utf8.elementsEqual(question.utf8) == true,
               model.passages.first?.answerEvidence.utf8.elementsEqual(excerpt.utf8) == true {
                model.cancelAsk()
            }
        }
    }

    @MainActor private func findShorterPassage() async {
        defer { if !Task.isCancelled { shortening = false } }
        let input = draft
        let revision = model.inferenceRevision
        let source = model.passages.first?.id
        func isCurrent() -> Bool {
            !Task.isCancelled && shortening && editing && model.reviewID == reviewID && model.ai.route.allowsCloud &&
            model.inferenceRevision == revision && source != nil && model.passages.first?.id == source &&
            model.pendingQuestion?.utf8.elementsEqual(question.utf8) == true &&
            model.passages.first?.answerEvidence.utf8.elementsEqual(excerpt.utf8) == true &&
            draft.utf8.elementsEqual(input.utf8)
        }
        guard isCurrent(), ReviewedExcerpt.isValid(input, within: excerpt) else { return }
        let instruction = "Copy the shortest continuous quote from the passage that answers the question. Return only the exact quote, without quotation marks or explanation."
        let reply = await model.localReply(purpose: .shorterPassage, question: instruction + "\nQuestion: " + question, passage: input,
                                           appleInstructions: instruction, applePrompt: "Question: " + question + "\nPassage: " + input)
        guard isCurrent() else { return }
        switch reply {
        case .generated(let result):
            if let quote = ReviewedExcerpt.shorter(result.text, within: input) {
                draft = quote
                detail = result.credit
            } else {
                detail = result.credit + ". No shorter quote matched. You can edit the excerpt yourself."
            }
        case .unavailable(let reason), .failed(let reason):
            detail = reason + " You can edit the excerpt yourself."
        }
    }
}
