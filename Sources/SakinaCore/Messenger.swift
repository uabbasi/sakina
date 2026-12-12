import Foundation

public enum Messenger: String, Codable, CaseIterable, Identifiable {
    case signal = "Signal", telegram = "Telegram", whatsApp = "WhatsApp"
    public var id: Self { self }
}

public enum MessengerScope {
    public static func matches(ticket: UUID, route: UUID, saved: String, active: String?) -> Bool {
        ticket == route && active == saved
    }
}

public struct MessengerText: Equatable {
    public let id: String
    public let sender: String
    public let text: String
    public let recipient: String
}

public enum MessengerError: LocalizedError {
    case credential, unavailable, response, route, delivery, length, pairing, sending
    public var errorDescription: String? {
        switch self {
        case .sending: "Wait for the current reply to finish sending."
        case .credential: "Check the credential for this messaging account."
        case .unavailable: "The bundled Signal connection requires the Apple Silicon edition of Sakina."
        case .response: "The messaging service couldn’t complete the request. Check the connection and try again."
        case .route: "This conversation’s connection changed. Open a new message from the paired chat."
        case .delivery: "Delivery is unconfirmed. Check your messaging app before sending again."
        case .length: "Use a reply between 1 and 4,096 characters."
        case .pairing: "The pairing code expired. Start a new connection."
        }
    }
}

/// Only a Note to Self sync sent from a linked owner device can become a coach question.
public func signalCoachMessage(_ notification: [String: Any], account: String, aci: String) -> MessengerText? {
    guard notification["method"] as? String == "receive",
          let params = notification["params"] as? [String: Any] else { return nil }
    let payload = params["result"] as? [String: Any] ?? params
    let owner = Set([account, aci].filter { !$0.isEmpty }.map { $0.lowercased() })
    func isOwner(_ fields: [String: Any], _ keys: [String]) -> Bool {
        keys.compactMap { fields[$0] as? String }.contains { owner.contains($0.lowercased()) }
    }
    guard isOwner(payload, ["account"]), let envelope = payload["envelope"] as? [String: Any],
          isOwner(envelope, ["sourceUuid", "sourceNumber", "source"]),
          let sync = envelope["syncMessage"] as? [String: Any], let sent = sync["sentMessage"] as? [String: Any],
          isOwner(sent, ["destinationUuid", "destinationNumber", "destination"]),
          sent["groupInfo"] == nil, sent["groupV2"] == nil, sent["storyContext"] == nil,
          let timestamp = sent["timestamp"] as? Int64, let text = sent["message"] as? String,
          text.utf8.count <= 16_384,
          let command = ["/ask ", "/coach "].first(where: text.hasPrefix) else { return nil }
    let question = text.dropFirst(command.count).trimmingCharacters(in: .whitespacesAndNewlines)
    guard !question.isEmpty else { return nil }
    return MessengerText(id: String(timestamp), sender: account, text: question, recipient: "Signal Note to Self")
}

public struct MessengerBatch {
    public let next: Int64?
    public let messages: [MessengerText]
}

/// Private Telegram bot chats and the WhatsApp personal Agent Platform both support outbound HTTPS polling.
public struct MessengerAPI {
    private let channel: Messenger
    private let key: String
    private let session: URLSession

    public init(_ channel: Messenger, credential: String, session: URLSession? = nil) throws {
        guard channel != .signal, AIHTTP.validCredential(credential), credential.count <= 2048 else { throw MessengerError.credential }
        if channel == .telegram {
            guard credential.wholeMatch(of: #/[0-9]+:[A-Za-z0-9_-]+/#) != nil else { throw MessengerError.credential }
        }
        self.channel = channel
        self.key = credential
        self.session = session ?? AIHTTP.session()
    }

    private func request(_ operation: String, query: [URLQueryItem] = [], body: [String: Any]? = nil) async throws -> [String: Any] {
        let telegram = channel == .telegram
        var url = URLComponents()
        url.scheme = "https"
        url.host = telegram ? "api.telegram.org" : "api.whatsapp.com"
        url.path = telegram ? "/bot" + key + "/" + operation : "/agent/v1/" + operation
        if !query.isEmpty { url.queryItems = query }
        guard let endpoint = url.url else { throw MessengerError.credential }
        var request = URLRequest(url: endpoint)
        request.timeoutInterval = 45
        if !telegram { request.setValue("Bearer " + key, forHTTPHeaderField: "Authorization") }
        if let body {
            request.httpMethod = "POST"
            request.setValue("application/json", forHTTPHeaderField: "Content-Type")
            request.httpBody = try JSONSerialization.data(withJSONObject: body)
        }
        do {
            let (bytes, result) = try await session.bytes(for: request)
            guard let http = result as? HTTPURLResponse, (200..<300).contains(http.statusCode) else {
                if (result as? HTTPURLResponse)?.statusCode == 401 { throw MessengerError.credential }
                throw MessengerError.response
            }
            if http.statusCode == 204, !telegram, operation == "updates" { return [:] }
            let data = try await AIHTTP.read(bytes, limit: 2_097_152)
            guard let json = try JSONSerialization.jsonObject(with: data) as? [String: Any],
                  !telegram || json["ok"] as? Bool == true else { throw MessengerError.response }
            return json
        } catch is CancellationError { throw CancellationError() }
        catch let error as MessengerError { throw error }
        catch { throw MessengerError.response }  // URL errors can contain a bot token.
    }

    public func close() { session.invalidateAndCancel() }

    public func telegramName() async throws -> String {
        guard channel == .telegram,
              let result = try await request("getMe")["result"] as? [String: Any],
              let name = result["username"] as? String,
              name.wholeMatch(of: #/[A-Za-z0-9_]{1,64}/#) != nil else { throw MessengerError.credential }
        return name
    }

    public func poll(offset: Int64?) async throws -> MessengerBatch {
        if channel == .telegram {
            var params: [String: Any] = ["timeout": 20, "limit": 30, "allowed_updates": ["message"]]
            if let offset { params["offset"] = offset }
            let json = try await request("getUpdates", body: params)
            guard let rows = json["result"] as? [[String: Any]] else { throw MessengerError.response }
            let ids = rows.compactMap { $0["update_id"] as? Int64 }
            let messages = rows.compactMap { row -> MessengerText? in
                guard let id = row["update_id"] as? Int64, let message = row["message"] as? [String: Any],
                      let from = message["from"] as? [String: Any], from["is_bot"] as? Bool == false,
                      let sender = from["id"] as? Int64, let chat = message["chat"] as? [String: Any],
                      chat["type"] as? String == "private", chat["id"] as? Int64 == sender,
                      let text = message["text"] as? String, text.utf8.count <= 16_384 else { return nil }
                let label = (from["username"] as? String).flatMap {
                    $0.wholeMatch(of: #/[A-Za-z0-9_]{1,64}/#) != nil ? "@" + $0 : nil
                } ?? String(sender)
                return .init(id: String(id), sender: String(sender), text: text, recipient: "Telegram private chat · " + label)
            }
            guard ids.allSatisfy({ $0 >= 0 && $0 < Int64.max }) else { throw MessengerError.response }
            return .init(next: ids.max().map { $0 + 1 } ?? offset, messages: messages)
        }
        var query = [URLQueryItem(name: "timeout", value: "20"), URLQueryItem(name: "limit", value: "30")]
        if let offset { query.append(.init(name: "offset", value: String(offset))) }
        let json = try await request("updates", query: query)
        if json.isEmpty { return .init(next: offset, messages: []) }
        guard json["object"] as? String == "whatsapp_agent_platform", let entries = json["entry"] as? [[String: Any]],
              let next = json["next_offset"] as? Int64, next >= 0 else { throw MessengerError.response }
        var messages = [MessengerText]()
        for entry in entries {
            for change in entry["changes"] as? [[String: Any]] ?? [] {
                guard change["field"] as? String == "messages", let value = change["value"] as? [String: Any],
                      value["messaging_product"] as? String == "whatsapp" else { continue }
                for row in value["messages"] as? [[String: Any]] ?? [] {
                    guard row["type"] as? String == "text", let id = row["id"] as? String, !id.isEmpty,
                          let sender = row["from"] as? String, sender.hasPrefix("user:"), sender.count > 5,
                          let content = row["text"] as? [String: String], let text = content["body"],
                          text.utf8.count <= 16_384 else { continue }
                    messages.append(.init(id: id, sender: sender, text: text, recipient: "Your WhatsApp agent chat"))
                }
            }
        }
        return .init(next: next, messages: messages)
    }

    public func send(_ text: String, to recipient: String) async throws {
        guard !text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty, text.utf16.count <= 4096 else { throw MessengerError.length }
        if channel == .telegram {
            guard let id = Int64(recipient), id > 0 else { throw MessengerError.route }
            let reply = try await request("sendMessage", body: ["chat_id": id, "text": text])
            guard let row = reply["result"] as? [String: Any], row["message_id"] as? Int64 != nil else { throw MessengerError.delivery }
        } else {
            guard recipient.hasPrefix("user:"), recipient.count > 5 else { throw MessengerError.route }
            let body: [String: Any] = ["messaging_product": "whatsapp", "to": recipient, "type": "text", "text": ["body": text]]
            let reply = try await request("messages", body: body)
            guard let rows = reply["messages"] as? [[String: Any]], rows.first?["id"] as? String != nil else { throw MessengerError.delivery }
        }
    }
}
