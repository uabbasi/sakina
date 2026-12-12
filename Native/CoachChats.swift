import Foundation
import SakinaCore
import SwiftUI

struct CoachPost: Identifiable {
    let id = UUID()
    let date = Date()
    let fromCoach: Bool
    let text: String
    let credit: String
    let sources: [String]
    let inbound: CoachInbound?
    var briefMinute: Int? = nil
}

@MainActor
final class CoachChats: ObservableObject {
    @Published private(set) var threads: [String: [CoachPost]] = [:]
    @Published private(set) var busy = Set<String>()
    @Published private(set) var issues: [String: String] = [:]
    @Published var drafts: [String: String] = [:]
    @Published var incomingDrafts: [String: CoachInbound] = [:]
    private var profiles: [String: CoachProfile] = [:]
    private var vault: UUID?
    private var jobs: [String: Task<Void, Never>] = [:]
    private var tickets: [String: UUID] = [:]
    private var memories: [String: String] = [:]

    func update(_ roster: [CoachProfile], vaultScope: UUID, vaultLocation: String?, restoring: Set<String>, channels: CoachChannels) {
        let incoming = Dictionary(uniqueKeysWithValues: roster.map { ($0.id, $0) })
        let replacedVault = vault != nil && vault != vaultScope
        let replaced = profiles.keys.filter { replacedVault || incoming[$0]?.scope != profiles[$0]?.scope }
        for key in replaced { clear(key) }
        if replacedVault { channels.revokeRoutes(except: []) }
        channels.setScope(roster, vaultLocation: vaultLocation, restoring: restoring)
        for (key, old) in profiles where tickets[key] != nil && incoming[key] != old { stop(key) }
        vault = vaultScope
        profiles = incoming
    }

    func clear(_ id: String) {
        stop(id)
        threads.removeValue(forKey: id)
        issues.removeValue(forKey: id)
        memories.removeValue(forKey: id)
        drafts[id] = nil
        incomingDrafts[id] = nil
    }

    func stop(_ id: String) {
        tickets[id] = nil
        jobs.removeValue(forKey: id)?.cancel()
        busy.remove(id)
    }

    func ask(_ question: String, of profile: CoachProfile, model: AppModel, from inbound: CoachInbound? = nil) {
        let question = question.trimmingCharacters(in: .whitespacesAndNewlines)
        let id = profile.id, scope = model.coachVaultScope, revision = model.inferenceRevision
        guard !question.isEmpty, question.utf8.count <= 2000, !busy.contains(id), profiles[id] == profile,
              vault == scope, inbound == nil || (inbound?.coachID == id && !profile.example) else { return }
        if profile.id == "day", let minute = BriefSchedule.requestedMinute(question) {
            threads[id, default: []].append(CoachPost(fromCoach: false, text: question, credit: inbound?.channel ?? "", sources: [], inbound: nil))
            let reply = profile.example ? "In your own workspace, I can set the daily brief for " + BriefSchedule.label(minute) + ". This is the example day." :
                "I can prepare your daily brief at " + BriefSchedule.label(minute) + " while Sakina is running. If your Mac is asleep, it will be ready after you return."
            threads[id, default: []].append(CoachPost(fromCoach: true, text: reply, credit: "Sakina · on this Mac", sources: [], inbound: inbound, briefMinute: profile.example ? nil : minute))
            return
        }
        let ticket = UUID()
        tickets[id] = ticket
        busy.insert(id)
        issues[id] = nil
        jobs[id] = Task {
            @MainActor func current() -> Bool {
                !Task.isCancelled && self.tickets[id] == ticket && self.profiles[id] == profile &&
                    model.coachVaultScope == scope && model.inferenceRevision == revision
            }
            defer { if self.tickets[id] == ticket { self.busy.remove(id); self.jobs[id] = nil; self.tickets[id] = nil } }
            do {
                let usesVault = !profile.example && model.vaultName != nil
                let memory = usesVault ? try await model.coachMemory(id) : ""
                guard current() else { return }
                if let previous = self.memories[id], !memory.hasPrefix(previous) { self.threads[id] = [] }
                self.memories[id] = memory
                let history = (self.threads[id] ?? []).suffix(6).map {
                    ($0.fromCoach ? "Coach: " : "You: ") + String($0.text.prefix(450))
                }
                self.threads[id, default: []].append(CoachPost(fromCoach: false, text: question, credit: inbound?.channel ?? "", sources: [], inbound: nil))
                let reply = await CoachAnswer.reply(profile: profile, question: question, history: history, memory: memory, model: model)
                guard current() else { return }
                if usesVault {
                    let latest = try await model.coachMemory(id)
                    guard current() else { return }
                    guard latest == memory else {
                        self.threads[id] = []; self.memories[id] = latest
                        self.issues[id] = "Your memory note changed. Ask again to use the current version."
                        return
                    }
                }
                self.threads[id, default: []].append(CoachPost(fromCoach: true, text: reply.text, credit: reply.credit, sources: reply.sources, inbound: inbound))
                if let count = self.threads[id]?.count, count > 80 { self.threads[id]?.removeFirst(count - 80) }
            } catch { if current() { self.issues[id] = error.localizedDescription } }
        }
    }
}
