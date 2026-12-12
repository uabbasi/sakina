import CryptoKit
import Foundation
import SakinaCore
import SwiftUI

struct CoachInbound: Identifiable, Codable, Equatable {
    let id: String
    let coachID: String
    let text: String
    let channel: String
    let recipient: String
}

@MainActor final class CoachChannels: ObservableObject {
    private struct Route: Codable {
        let id: UUID
        let channel: Messenger
        let coach: String
        let scope: String
        var owner = ""
        var aci = ""
        var recipient = ""
        var offset: Int64?
    }
    private struct Ticket: Codable {
        let route: UUID
        let message: CoachInbound
        var opened = false
    }
    private struct Saved: Codable {
        var routes = [Messenger: Route]()
        var tickets = [Ticket]()
        var seen = [String]()
    }

    @Published private(set) var inbox = [CoachInbound]()
    @Published private(set) var status = [Messenger: String]()
    @Published private(set) var pairingCode = [Messenger: String]()
    @Published private(set) var signalQR: String?
    private var file: URL { URL.applicationSupportDirectory.appending(path: "Sakina/Coach Messaging/state.json") }
    private var saved = Saved()
    private var jobs = [Messenger: Task<Void, Never>]()
    private var api = [Messenger: MessengerAPI]()
    private var signal: CoachSignal?
    private var sending = [Messenger: UUID]()
    private var allowed = Set<String>()
    private var scopes = [String: String]()
    private var loadFailed = false

    init() {
        do { saved = try JSONDecoder().decode(Saved.self, from: Data(contentsOf: file)) }
        catch let e as CocoaError where e.code == .fileReadNoSuchFile {}
        catch {
            loadFailed = true
            for channel in Messenger.allCases { status[channel] = "Sakina couldn’t read the saved messaging connections." }
        }
    }

    private func save(_ update: (inout Saved) -> Void) throws {
        guard !loadFailed else { throw CocoaError(.fileReadCorruptFile) }
        var next = saved
        update(&next)
        var dir = file.deletingLastPathComponent()
        try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true, attributes: [.posixPermissions: 0o700])
        var options = URLResourceValues()
        options.isExcludedFromBackup = true
        try dir.setResourceValues(options)
        try JSONEncoder().encode(next).write(to: file, options: [.atomic])
        saved = next
        updateInbox()
    }

    private func updateInbox() {
        inbox = saved.tickets.filter { ticket in
            let message = ticket.message
            guard !ticket.opened, let channel = Messenger(rawValue: message.channel),
                  let route = saved.routes[channel], message.coachID == route.coach else { return false }
            return MessengerScope.matches(ticket: ticket.route, route: route.id, saved: route.scope,
                                          active: allowed.contains(route.coach) ? scopes[route.coach] : nil)
        }.map(\.message)
    }

    func routeCoach(_ channel: Messenger) -> String? { saved.routes[channel]?.coach }
    func consume(_ id: String) {
        do {
            try save { data in
                if let i = data.tickets.firstIndex(where: { $0.message.id == id }) { data.tickets[i].opened = true }
            }
        } catch {
            if let row = inbox.first(where: { $0.id == id }), let channel = Messenger(rawValue: row.channel) {
                status[channel] = "Sakina couldn’t mark this message as opened."
            }
        }
    }

    func setScope(_ roster: [CoachProfile], vaultLocation: String?, restoring: Set<String> = []) {
        scopes = Dictionary(uniqueKeysWithValues: roster.filter { !$0.example && !restoring.contains($0.id) }.map { coach in
            let identity = Data((coach.scope + "\u{0}" + (vaultLocation ?? "")).utf8)
            return (coach.id, SHA256.hash(data: identity).map { String(format: "%02x", $0) }.joined())
        })
        // Older builds allowed pairing a messenger to every source. Pause retired routes until the owner chooses a new one.
        let retired = Set(saved.routes.values.map(\.coach).filter {
            ["notes", "tasks", "apple-calendar", "reminders", "calendar", "drive", "trello", "canvas"].contains($0) || $0.hasPrefix("quotes.")
        })
        for (channel, route) in saved.routes where !retired.contains(route.coach) && !restoring.contains(route.coach) && scopes[route.coach] != route.scope { disconnect(channel) }
        allowed = Set(scopes.keys)
        for (channel, route) in saved.routes {
            if retired.contains(route.coach) {
                if jobs[channel] != nil { stop(channel) }
                status[channel] = "This conversation is no longer offered. Disconnect this chat to choose another conversation."
                continue
            }
            if restoring.contains(route.coach) {
                if jobs[channel] != nil { stop(channel) }
                status[channel] = "Waiting for the source to finish connecting."
            } else if allowed.contains(route.coach), jobs[channel] == nil, !route.owner.isEmpty,
                      status[channel] == nil || status[channel] == "Waiting for the source to finish connecting." {
                run(route, credential: nil)
            } else if jobs[channel] == nil, route.owner.isEmpty, status[channel] == nil { disconnect(channel) }
        }
        updateInbox()
    }

    func revokeRoutes(except ids: Set<String>) {
        allowed = ids
        for (channel, route) in saved.routes {
            if !ids.contains(route.coach) { disconnect(channel) }
        }
        updateInbox()
    }

    func connect(_ channel: Messenger, coach: String, credential: String) {
        guard let scope = scopes[coach], allowed.contains(coach), saved.routes[channel] == nil, !loadFailed else { return }
        let route = Route(id: UUID(), channel: channel, coach: coach, scope: scope)
        do {
            if channel != .signal {
                _ = try MessengerAPI(channel, credential: credential)
                try LocalSecrets.save(Data(credential.utf8), account: "coach-channel-" + route.id.uuidString)
            }
            try save { $0.routes[channel] = route }
            run(route, credential: channel == .signal ? nil : credential)
        } catch {
            try? LocalSecrets.remove("coach-channel-" + route.id.uuidString)
            status[channel] = error.localizedDescription
        }
    }

    private func stop(_ channel: Messenger) {
        jobs.removeValue(forKey: channel)?.cancel()
        api.removeValue(forKey: channel)?.close()
        sending[channel] = nil
        if channel == .signal {
            let old = signal
            signal = nil
            old?.stop()
            signalQR = nil
        }
        pairingCode[channel] = nil
    }

    func disconnect(_ channel: Messenger) {
        guard let route = saved.routes[channel] else { return }
        stop(channel)
        func detach(_ data: inout Saved) {
            data.routes[channel] = nil
            data.tickets.removeAll { $0.route == route.id }
            data.seen.removeAll { $0.hasPrefix(route.id.uuidString + "/") }
        }
        var cleared = true
        do { try save(detach) }
        catch {
            detach(&saved)
            updateInbox()
            cleared = false
        }
        do {
            if channel == .signal {
                let directory = CoachSignal.directory(route.id)
                if FileManager.default.fileExists(atPath: directory.path) { try FileManager.default.removeItem(at: directory) }
            } else { try LocalSecrets.remove("coach-channel-" + route.id.uuidString) }
        } catch { cleared = false }
        status[channel] = cleared ? nil : "Disconnected. Sakina couldn’t clear all the saved connection data on this Mac."
    }

    private func current(_ route: Route) -> Bool { saved.routes[route.channel]?.id == route.id && scopes[route.coach] == route.scope && allowed.contains(route.coach) && jobs[route.channel] != nil && !Task.isCancelled }

    private func run(_ route: Route, credential: String?) {
        let channel = route.channel
        status[channel] = "Connecting…"
        jobs[channel] = Task { [weak self] in
            guard let self, current(route) else { return }
            do {
                if channel == .signal { try await listenSignal(route) }
                else {
                    let key = try credential ?? LocalSecrets.read("coach-channel-" + route.id.uuidString).flatMap { String(data: $0, encoding: .utf8) }
                    guard let key else { throw MessengerError.credential }
                    let service = try MessengerAPI(channel, credential: key)
                    api[channel] = service
                    try await listenHTTP(route, service)
                }
            } catch {
                guard current(route) else { return }
                jobs[channel] = nil
                api.removeValue(forKey: channel)?.close()
                if channel == .signal { signal?.stop(); signal = nil; signalQR = nil }
                pairingCode[channel] = nil
                status[channel] = error.localizedDescription + " Disconnect and reconnect to try again."
            }
        }
    }

    private func listenSignal(_ route: Route) async throws {
        let client = try CoachSignal(id: route.id, receive: { [weak self] json in
            guard let self, current(route), let linked = saved.routes[.signal],
                  let message = signalCoachMessage(json, account: linked.owner, aci: linked.aci) else { return }
            do { try store(message, route: linked) }
            catch { status[.signal] = "Sakina couldn’t save the incoming Signal question." }
        }, ended: { [weak self] in
            guard let self, current(route) else { return }
            jobs[.signal] = nil
            signal = nil
            signalQR = nil
            status[.signal] = "Signal stopped. Disconnect and reconnect to listen again."
        })
        signal = client
        if route.owner.isEmpty {
            guard let data = try await client.call("startLink") as? [String: Any], let link = data["deviceLinkUri"] as? String,
                  link.hasPrefix("sgnl://linkdevice?"), current(route) else { throw MessengerError.response }
            signalQR = link
            status[.signal] = "Scan this code in Signal → Settings → Linked devices."
            guard let linked = try await client.call("finishLink", ["deviceLinkUri": link, "deviceName": "Sakina"], timeout: 150) as? [String: Any],
                  let owner = (linked["number"] as? String) ?? (linked["aci"] as? String), !owner.isEmpty,
                  current(route) else { throw MessengerError.response }
            try save {
                $0.routes[.signal]?.owner = owner
                $0.routes[.signal]?.aci = linked["aci"] as? String ?? ""
                $0.routes[.signal]?.recipient = "Signal Note to Self"
            }
            signalQR = nil
        }
        guard current(route) else { throw MessengerError.route }
        _ = try await client.call("subscribeReceive")
        if current(route) { status[.signal] = "Listening to /ask questions in Note to Self." }
    }

    private func listenHTTP(_ route: Route, _ service: MessengerAPI) async throws {
        let channel = route.channel
        let code = UUID().uuidString.replacingOccurrences(of: "-", with: "")
        let expires = Date.now.addingTimeInterval(600)
        if route.owner.isEmpty {
            let name = channel == .telegram ? try await service.telegramName() : ""
            guard current(route) else { return }
            pairingCode[channel] = "/start " + code
            status[channel] = channel == .telegram ? "Send the pairing code to @" + name + " in a private Telegram chat." : "Send the pairing code to the agent you created in WhatsApp."
        } else { status[channel] = "Listening in " + route.recipient + "." }
        while current(route), !Task.isCancelled {
            guard let active = saved.routes[channel] else { return }
            if active.owner.isEmpty && Date.now >= expires { throw MessengerError.pairing }
            let batch: MessengerBatch
            do { batch = try await service.poll(offset: active.offset) }
            catch MessengerError.credential { throw MessengerError.credential }
            catch {
                guard current(route), !Task.isCancelled else { return }
                status[channel] = "Can’t reach " + channel.rawValue + ". Check the credential and connection. Listening will retry."
                try await Task.sleep(nanoseconds: 15_000_000_000)
                continue
            }
            guard current(route), !Task.isCancelled else { return }
            for message in batch.messages {
                guard let bound = saved.routes[channel] else { return }
                if bound.owner.isEmpty {
                    guard Date.now < expires, message.text == "/start " + code else { continue }
                    try save { $0.routes[channel]?.owner = message.sender; $0.routes[channel]?.recipient = message.recipient }
                    pairingCode[channel] = nil
                } else if bound.owner == message.sender, message.text != "/start " + code {
                    try store(message, route: bound)
                }
            }
            if batch.next != active.offset { try save { $0.routes[channel]?.offset = batch.next } }
            if let owner = saved.routes[channel], !owner.owner.isEmpty { status[channel] = "Listening in " + owner.recipient + "." }
            if channel == .whatsApp { try await Task.sleep(nanoseconds: 4_100_000_000) }
        }
    }

    private func store(_ event: MessengerText, route: Route) throws {
        let id = route.id.uuidString + "/" + event.id
        guard !saved.seen.contains(id), !event.text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty else { return }
        let message = CoachInbound(id: id, coachID: route.coach, text: event.text, channel: route.channel.rawValue, recipient: route.recipient)
        try save {
            $0.tickets.append(.init(route: route.id, message: message))
            $0.seen.append(id)
            if $0.seen.count > 4000 { $0.seen.removeFirst() }
        }
    }

    func dismiss(_ id: String) {
        guard let row = saved.tickets.first(where: { $0.message.id == id }) else { return }
        do { try save { $0.tickets.removeAll { $0.message.id == id } } }
        catch { if let channel = Messenger(rawValue: row.message.channel) { status[channel] = "Sakina couldn’t dismiss the message." } }
    }

    func canReply(to message: CoachInbound) -> Bool {
        guard let channel = Messenger(rawValue: message.channel), let route = saved.routes[channel], !route.owner.isEmpty,
              current(route) else { return false }
        return saved.tickets.contains { $0.message == message && $0.route == route.id }
    }

    func send(_ text: String, inReplyTo message: CoachInbound) async throws {
        guard !text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty, text.utf16.count <= 4096 else { throw MessengerError.length }
        guard canReply(to: message), let channel = Messenger(rawValue: message.channel), let route = saved.routes[channel] else { throw MessengerError.route }
        guard sending[channel] == nil else { throw MessengerError.sending }
        let attempt = UUID()
        sending[channel] = attempt
        defer { if sending[channel] == attempt { sending[channel] = nil } }
        // Consume authorization before the network call. A timeout can mean the recipient already has the reply.
        let receipt = try AIActivity.shared.beginMessenger(channel, recipient: message.recipient, text: text)
        do { try save { $0.tickets.removeAll { $0.message.id == message.id } } }
        catch { AIActivity.shared.finishContact(receipt, succeeded: false); throw error }
        do {
            if channel == .signal {
                guard let signal else { throw MessengerError.route }
                let result = try await signal.call("send", ["account": route.owner, "noteToSelf": true, "message": text])
                guard let data = result as? [String: Any], data["timestamp"] as? Int64 != nil else { throw MessengerError.delivery }
            } else {
                guard let service = api[channel] else { throw MessengerError.route }
                try await service.send(text, to: route.owner)
            }
            AIActivity.shared.finishContact(receipt, succeeded: true)
        } catch { throw MessengerError.delivery }
    }
}
