import SakinaCore
import SwiftUI

@MainActor
struct CoachRoom: View {
    let profile: CoachProfile
    @ObservedObject var chats: CoachChats
    @ObservedObject var model: AppModel
    @ObservedObject var channels: CoachChannels
    let configure: () -> Void
    private var draft: String {
        get { chats.drafts[profile.id] ?? "" }
        nonmutating set { chats.drafts[profile.id] = newValue.isEmpty ? nil : newValue }
    }
    @State private var memory = ""
    @State private var memoryOpen = false
    @State private var review: Review?
    @State private var edited = ""
    @State private var notice: String?
    @State private var working = false
    private var inbound: CoachInbound? {
        get { chats.incomingDrafts[profile.id] }
        nonmutating set { chats.incomingDrafts[profile.id] = newValue }
    }
    @FocusState private var focused: Bool

    private enum Review {
        case memory, task(UUID), channel(CoachInbound)
        var title: String {
            switch self { case .memory: "Remember in Obsidian"; case .task: "Add a to-do"; case .channel(let item): "Reply in " + item.channel }
        }
    }

    var body: some View {
        VStack(spacing: 0) {
            HStack(spacing: 12) {
                CoachAvatar(profile: profile)
                VStack(alignment: .leading, spacing: 3) {
                    Text(profile.title).font(.title2.weight(.semibold)).accessibilityAddTraits(.isHeader)
                    Text((profile.example ? "Fictional example · " : "") + profile.source).font(.callout).foregroundStyle(.secondary)
                }
                Spacer()
                Button { memoryOpen.toggle(); notice = nil } label: { Label("Memory", systemImage: "book.pages") }
                    .accessibilityIdentifier("coach.memory")
                Menu {
                    Button("Messaging connections", action: configure)
                    Button("Clear this conversation") { chats.clear(profile.id); draft = ""; inbound = nil; review = nil }
                } label: { Image(systemName: "ellipsis.circle") }.menuStyle(.borderlessButton)
                    .fixedSize().accessibilityLabel("Conversation options")
            }.padding(.horizontal, 24).padding(.vertical, 15)
            Divider()
            ScrollViewReader { proxy in
                ScrollView {
                    VStack(alignment: .leading, spacing: 22) {
                        if memoryOpen { memorySection }
                        if (chats.threads[profile.id] ?? []).isEmpty {
                            VStack(alignment: .leading, spacing: 12) {
                                Text(profile.subtitle).font(.system(size: 25, weight: .medium, design: .serif))
                                    .fixedSize(horizontal: false, vertical: true)
                                if let first = profile.facts.first {
                                    Text(verbatim: first).font(.body).foregroundStyle(.secondary).textSelection(.enabled)
                                }
                                Button { chats.ask(profile.starter, of: profile, model: model) } label: {
                                    Label(profile.starter, systemImage: "arrow.turn.down.right")
                                }.buttonStyle(.bordered).disabled(chats.busy.contains(profile.id)).accessibilityIdentifier("coach.starter")
                            }.frame(maxWidth: .infinity, alignment: .leading).padding(.vertical, 8)
                        }
                        ForEach(chats.threads[profile.id] ?? []) { post in message(post) }
                        if chats.busy.contains(profile.id) {
                            HStack { ProgressView().controlSize(.small); Text("Reading on this Mac…"); Button("Stop") { chats.stop(profile.id) } }
                                .font(.callout).foregroundStyle(.secondary)
                        }
                        if let issue = chats.issues[profile.id] { Text(issue).font(.callout) }
                        if let review { editor(review) }
                        if let notice { Text(notice).foregroundStyle(.secondary).font(.callout).accessibilityIdentifier("coach.notice") }
                        Color.clear.frame(height: 1).id("last")
                    }.padding(24).frame(maxWidth: 790, alignment: .leading).frame(maxWidth: .infinity)
                }.onChange(of: chats.threads[profile.id]?.count) { _, _ in proxy.scrollTo("last", anchor: .bottom) }
                .onChange(of: review != nil) { _, open in if open { proxy.scrollTo("last", anchor: .bottom) } }
            }
            VStack(alignment: .leading, spacing: 8) {
                if let item = channels.inbox.first(where: { $0.coachID == profile.id }), !profile.example {
                    HStack {
                        VStack(alignment: .leading) {
                            Text(item.channel + " · " + item.recipient).font(.caption.weight(.semibold))
                            Text(verbatim: item.text).lineLimit(2)
                        }
                        Spacer()
                        Button("Use message") { inbound = item; draft = item.text; channels.consume(item.id); focused = true }
                        Button("Dismiss") { channels.dismiss(item.id) }
                    }.font(.callout)
                }
                if let inbound {
                    HStack { Text("From " + inbound.channel + " · " + inbound.recipient); Spacer(); Button("Discard") { channels.dismiss(inbound.id); self.inbound = nil; draft = "" } }.font(.caption)
                }
                HStack(alignment: .bottom, spacing: 10) {
                    TextField("Message " + profile.title, text: Binding(get: { draft }, set: { draft = $0 }), axis: .vertical)
                        .lineLimit(1...5).textFieldStyle(.plain).focused($focused)
                        .onSubmit(send).accessibilityIdentifier("coach.composer")
                    Button(action: send) { Image(systemName: "arrow.up").fontWeight(.bold).padding(3) }
                        .buttonStyle(.borderedProminent).clipShape(.circle).keyboardShortcut(.return, modifiers: [.command])
                        .disabled(cannotSend).accessibilityLabel("Send message").accessibilityIdentifier("coach.send")
                }.padding(13).background(.primary.opacity(0.045), in: RoundedRectangle(cornerRadius: 12))
                    .overlay { RoundedRectangle(cornerRadius: 12).strokeBorder(.secondary.opacity(0.32)).allowsHitTesting(false) }
                HStack {
                    Label(model.ai.route == .off ? "Source facts · on this Mac" : "On this Mac · " + model.ai.engine.rawValue, systemImage: "laptopcomputer")
                    Spacer()
                    if draft.utf8.count > 2000 { Text("Shorten your message to send it.") }
                    else { Text("⌘ Return to send") }
                }.font(.caption).foregroundStyle(.secondary)
            }.padding(.horizontal, 24).padding(.bottom, 14).padding(.top, 8)
        }
        .task(id: memoryOpen) { if memoryOpen { await loadMemory() } }
        .onChange(of: inbound.map { channels.canReply(to: $0) }, initial: true) { _, allowed in
            if allowed == false { inbound = nil; draft = ""; review = nil }
        }
        .onChange(of: profile.scope) { _, _ in draft = ""; review = nil; inbound = nil; memory = ""; notice = nil }
    }

    private var cannotSend: Bool { draft.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty || draft.utf8.count > 2000 || chats.busy.contains(profile.id) }
    private func send() {
        guard !cannotSend else { return }
        chats.ask(draft, of: profile, model: model, from: inbound)
        draft = ""; inbound = nil; notice = nil; focused = true
    }

    private func message(_ post: CoachPost) -> some View {
        VStack(alignment: .leading, spacing: 7) {
            HStack(alignment: .firstTextBaseline) {
                Text(post.fromCoach ? profile.title : "You").fontWeight(.semibold)
                Text(post.date.formatted(date: .omitted, time: .shortened)).font(.caption).foregroundStyle(.secondary)
                if !post.credit.isEmpty { Text(verbatim: post.credit).font(.caption).foregroundStyle(.secondary) }
            }
            Text(verbatim: post.text).textSelection(.enabled).fixedSize(horizontal: false, vertical: true).accessibilityIdentifier(post.fromCoach ? "coach.reply" : "coach.question")
            if post.fromCoach && !post.sources.isEmpty {
                ForEach(post.sources.prefix(4), id: \.self) { source in
                    Label { Text(verbatim: source) } icon: { Image(systemName: "text.quote") }
                        .font(.caption).foregroundStyle(.secondary).textSelection(.enabled)
                }
            }
            if let minute = post.briefMinute, !profile.example {
                Button("Set daily brief for " + BriefSchedule.label(minute)) {
                    UserDefaults.standard.set(minute, forKey: "rhythm.briefMinute")
                    UserDefaults.standard.set(true, forKey: "todayAssistantEnabled")
                    notice = "Your daily brief is set for " + BriefSchedule.label(minute) + "."
                }.accessibilityIdentifier("coach.schedule.confirm")
            }
            HStack(spacing: 14) {
                if !profile.example {
                    Button("Remember…") { begin(.memory, post.text) }
                    Button("Make a to-do…") { begin(.task(post.id), post.text) }
                    if let recipient = post.inbound, channels.canReply(to: recipient) {
                        Button("Reply in " + recipient.channel + "…") { begin(.channel(recipient), post.text) }
                    }
                }
            }.font(.callout).buttonStyle(.borderless)
        }.frame(maxWidth: .infinity, alignment: .leading)
    }

    private var memorySection: some View {
        VStack(alignment: .leading, spacing: 9) {
            Label("Conversation memory", systemImage: "book.pages").font(.headline)
            if profile.example { Text("This fictional conversation keeps no vault memory.") }
            else if model.vaultName == nil {
                Text("Choose an Obsidian vault to keep memories and to-dos.")
                Button("Choose a vault…") { model.connectVault() }
            } else {
                Text(verbatim: memory.isEmpty ? "Choose Remember on a message to save something for your next conversation." : memory)
                    .textSelection(.enabled)
                if !memory.isEmpty { Button("Open memory note") { model.openCoachMemory(profile.id) } }
            }
        }.font(.callout).padding(14).frame(maxWidth: .infinity, alignment: .leading)
            .background(.primary.opacity(0.05), in: RoundedRectangle(cornerRadius: 12))
    }

    private func loadMemory() async {
        guard !profile.example, model.vaultName != nil else { return }
        do { memory = try await model.coachMemory(profile.id) } catch { notice = error.localizedDescription }
    }

    private func begin(_ value: Review, _ text: String) {
        review = value
        if case .task = value {
            edited = String((text.split(whereSeparator: \.isNewline).first ?? "").prefix(300))
        } else { edited = text }
        notice = nil
    }

    @ViewBuilder private func editor(_ value: Review) -> some View {
        VStack(alignment: .leading, spacing: 9) {
            Text(value.title).font(.headline)
            switch value {
            case .channel(let item): Text("To " + item.recipient + " on " + item.channel + ". Only the text below will be sent.")
            case .memory: Text("Save this text to this conversation’s Markdown note in " + (model.vaultName ?? "your chosen vault") + ".")
            case .task: Text("Save one unchecked task in Sakina Tasks.md. Use one line, up to 300 characters.")
            }
            TextField("Text to save or send", text: $edited, axis: .vertical).lineLimit(2...6)
                .textFieldStyle(.roundedBorder).accessibilityIdentifier("coach.reviewText")
            HStack {
                if requiresVault(value) && model.vaultName == nil { Button("Choose a vault…") { model.connectVault() } }
                else { Button(confirmation(value)) { commit(value) }.buttonStyle(.borderedProminent).disabled(!valid(value) || working).accessibilityIdentifier("coach.confirm") }
                Button("Cancel") { review = nil }.disabled(working)
            }
        }.font(.callout).padding(14).frame(maxWidth: .infinity, alignment: .leading)
            .background(.primary.opacity(0.06), in: RoundedRectangle(cornerRadius: 12))
    }
    private func valid(_ value: Review) -> Bool {
        guard !edited.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty else { return false }
        switch value {
        case .task: return edited.count <= 300 && !edited.contains(where: \.isNewline)
        case .memory: return edited.utf8.count <= 16 * 1024
        case .channel(let item): return channels.canReply(to: item)
        }
    }
    private func requiresVault(_ value: Review) -> Bool { if case .channel = value { false } else { true } }
    private func confirmation(_ value: Review) -> String {
        switch value { case .memory: "Save memory"; case .task: "Add to my to-dos"; case .channel(let item): "Send to " + item.channel }
    }
    private func commit(_ value: Review) {
        guard !working, valid(value) else { return }
        let text = edited.trimmingCharacters(in: .whitespacesAndNewlines), scope = model.coachVaultScope
        working = true
        Task {
            defer { working = false }
            do {
                switch value {
                case .memory:
                    try await model.saveCoachMemory(text, coachID: profile.id, expectedScope: scope)
                    await loadMemory(); notice = "Saved to your memory note."
                case .task(let id):
                    try await model.saveCoachTask(text, id: id, expectedScope: scope)
                    notice = "Added to Sakina Tasks.md."
                case .channel(let item):
                    try await channels.send(text, inReplyTo: item)
                    notice = "Sent to " + item.recipient + " on " + item.channel + "."
                }
                review = nil
            } catch { notice = error.localizedDescription }
        }
    }
}

struct CoachAvatar: View {
    let profile: CoachProfile
    var body: some View {
        Image(systemName: profile.symbol).font(.system(size: 19, weight: .medium))
            .frame(width: 40, height: 40).background(.tint.opacity(0.14), in: RoundedRectangle(cornerRadius: 12))
            .foregroundStyle(.tint).accessibilityHidden(true)
    }
}
