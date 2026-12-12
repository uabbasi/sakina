import Foundation
import SakinaCore

@MainActor
final class PhoneCloudQuestions {
    struct Draft {
        let review: PhoneCloudReview
        let account: String
        let authRevision: Int
        let revision: Int
        let scope: String
        let vault: UUID
        let expires: ContinuousClock.Instant
    }
    private var drafts: [UUID: Draft] = [:]
    private var pendingReviews: [UUID: UUID] = [:]
    private var epoch = UUID()

    func reset() {
        drafts.removeAll()
        pendingReviews.removeAll()
        epoch = UUID()
    }

    func retainDevices(_ devices: Set<UUID>) {
        drafts = drafts.filter { devices.contains($0.key) }
        pendingReviews = pendingReviews.filter { devices.contains($0.key) }
    }

    private func allowed(_ model: AppModel, _ device: UUID, _ scope: String) -> Bool {
        model.phoneShareCloud && model.ai.route.permits(.reviewed) && !model.samples &&
            model.phoneDevices.contains { $0.id == device } && model.phoneSharedScopes.contains(scope) &&
            scope == CoachDirectory.scopeID("paired-vault", identity: model.coachVaultScope.uuidString)
    }

    func review(model: AppModel, device: UUID, scope: String, question: String, excerpt: String?) async -> PhoneCloudReview? {
        drafts[device] = nil
        let ticket = UUID()
        pendingReviews[device] = ticket
        defer { if pendingReviews[device] == ticket { pendingReviews[device] = nil } }
        guard allowed(model, device, scope), let account = model.chatGPT.activeAccount, account.canUsePlan else { return nil }
        let revision = model.inferenceRevision
        let accountRevision = model.chatGPT.revision
        guard let passage = await model.phonePassage(question), allowed(model, device, scope), pendingReviews[device] == ticket,
              model.inferenceRevision == revision, model.chatGPT.revision == accountRevision else { return nil }
        let evidence = passage.answerEvidence
        let selected = excerpt ?? evidence
        guard ReviewedExcerpt.isValid(selected, within: evidence) else { return nil }
        let review = PhoneCloudReview(recipient: account.label + " at OpenAI", question: question, excerpt: selected)
        drafts[device] = Draft(review: review, account: account.id, authRevision: accountRevision, revision: revision,
                               scope: scope, vault: model.coachVaultScope, expires: .now.advanced(by: .seconds(300)))
        return review
    }

    func send(model: AppModel, device: UUID, id: UUID) async throws -> PhoneAnswer? {
        guard let draft = drafts[device], draft.review.id == id, draft.expires > .now else { return nil }
        drafts[device] = nil
        let token = epoch
        let check: @MainActor @Sendable () throws -> (revision: Int, cloudEnabled: Bool) = { [self] in
            try Task.checkCancellation()
            guard token == epoch, allowed(model, device, draft.scope), model.coachVaultScope == draft.vault,
                  model.chatGPT.activeAccount?.id == draft.account, model.chatGPT.revision == draft.authRevision,
                  model.inferenceRevision == draft.revision else { throw CancellationError() }
            return (draft.revision, true)
        }
        _ = try check()
        guard let source = await model.phonePassage(draft.review.question),
              ReviewedExcerpt.isValid(draft.review.excerpt, within: source.answerEvidence) else { return nil }
        _ = try check()
        guard let paired = model.phoneDevices.first(where: { $0.id == device }) else { return nil }
        let permit = try CamelCloudPermit(question: draft.review.question, excerpt: draft.review.excerpt,
                                          accountID: draft.account, revision: draft.revision)
        let clock = ContinuousClock.now
        let answer = try await model.chatGPT.answer(question: draft.review.question, excerpt: draft.review.excerpt,
                                                   accountID: draft.account, permit: permit, consent: .reviewed,
                                                   phoneReview: .init(deviceID: device, deviceLabel: paired.label, recipient: draft.review.recipient),
                                                   policy: check)
        _ = try check()
        let elapsed = clock.duration(to: .now).formatted(.units(allowed: [.seconds, .milliseconds], maximumUnitCount: 2))
        return PhoneAnswer(text: answer.text, credit: "OpenAI · " + answer.model + " · " + elapsed, sources: [source.title])
    }
}
