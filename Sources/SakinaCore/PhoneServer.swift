import Foundation
import Network

public struct PhoneSetupDetails: Decodable {
    private let host: String
    public let owner: String
    private let port: Int
    private let request: String
    private let expiresAt: Int

    public var origin: String {
        let name = host.hasSuffix(".") ? String(host.dropLast()) : host
        return "https://\(name):\(port)"
    }

    public enum ReadError: Error { case invalid, expired }

    public static func read(_ clipboard: String?, request: String?, now: Date = .now) throws -> Self {
        guard let clipboard, clipboard.utf8.count < 4096, let request,
              let details = try? JSONDecoder().decode(Self.self, from: Data(clipboard.utf8)),
              details.request == request, (47833..<47865).contains(details.port) else { throw ReadError.invalid }
        let remaining = Double(details.expiresAt) - now.timeIntervalSince1970
        guard remaining > 0 else { throw ReadError.expired }
        guard remaining <= 120 else { throw ReadError.invalid }
        return details
    }
}

@MainActor
public final class PhoneServer {
    public static var setupScript: URL? { Bundle.module.url(forResource: "PhoneConnection", withExtension: "sh") }
    public var onAuthenticatedRead: (() -> Void)?
    public var onUnexpectedStop: ((Error) -> Void)?
    public var sharedSections: (() -> [PhoneSection])?
    public struct PairedPhone: Identifiable, Equatable {
        public let id: UUID
        public let label: String
        public let pairedAt: Date
    }
    public var onPairingsChanged: (([PairedPhone]) -> Void)?
    public var answerQuestion: ((UUID, String, String) async -> PhoneAnswer?)?
    private var paired: [String: PairedPhone] = [:]
    private func reportPairings() { onPairingsChanged?(paired.values.sorted { $0.pairedAt < $1.pairedAt }) }

    public func revokePhone(_ id: UUID) {
        paired = paired.filter { $0.value.id != id }
        reportPairings()
    }
    public var cloudReview: ((UUID, String, String, String?) async -> PhoneCloudReview?)?
    public var cloudSend: ((UUID, UUID) async throws -> PhoneAnswer?)?
    private var activeQuestion: UUID?
    private let service: any TodayService
    private let port: UInt16
    private let readTimeout: TimeInterval
    private let queue = DispatchQueue(label: "Sakina phone listener")
    private var listener: NWListener?
    private var starting: CheckedContinuation<(port: UInt16, code: String), Error>?
    private var clients: [ObjectIdentifier: NWConnection] = [:]
    private var requests: [ObjectIdentifier: Task<Void, Never>] = [:]
    private var origin = ""
    private var owner = ""
    private var code: String?
    private var expires = ContinuousClock.now
    private static let cookieName = "__Host-sakina"
    private static let page = Bundle.module.url(forResource: "Phone", withExtension: "html").flatMap { try? String(contentsOf: $0, encoding: .utf8) }

    public convenience init(service: any TodayService) { self.init(service: service, port: 47832) }

    init(service: any TodayService, port: UInt16, readTimeout: TimeInterval = 15) {
        self.service = service
        self.port = port
        self.readTimeout = readTimeout
    }

    public func start(origin: String, owner: String) async throws -> (port: UInt16, code: String) {
        guard listener == nil else { throw SharingError.alreadyRunning }
        guard let origin = Self.serveOrigin(origin), !owner.isEmpty, owner.utf8.count <= 254,
              owner.utf8.allSatisfy({ (33...126).contains($0) && $0 != 44 }) else { throw SharingError.configuration }
        let parameters = NWParameters.tcp
        parameters.requiredLocalEndpoint = .hostPort(host: "127.0.0.1", port: NWEndpoint.Port(rawValue: port)!)
        let listener = try NWListener(using: parameters)
        self.listener = listener
        self.origin = origin
        self.owner = owner
        let code = makePairingCode()
        listener.newConnectionHandler = { [weak self, weak listener] connection in
            Task { @MainActor in
                guard let self, let listener, self.listener === listener else { connection.cancel(); return }
                self.accept(connection)
            }
        }
        listener.stateUpdateHandler = { [weak self, weak listener] state in
            Task { @MainActor in
                guard let self, let listener, self.listener === listener else { return }
                switch state {
                case .ready:
                    guard let port = listener.port else { self.end(SharingError.unavailable); return }
                    self.starting?.resume(returning: (port.rawValue, code))
                    self.starting = nil
                case .failed(let error), .waiting(let error): self.end(error, unexpected: true)
                case .cancelled: self.end(SharingError.unavailable, unexpected: true)
                default: break
                }
            }
        }
        return try await withTaskCancellationHandler {
            try await withCheckedThrowingContinuation { continuation in
                starting = continuation
                listener.start(queue: queue)
            }
        } onCancel: {
            Task { @MainActor [weak self] in
                if self?.listener === listener { self?.stop() }
            }
        }
    }

    public func renewPairingCode() -> String? {
        guard listener != nil, starting == nil else { return nil }
        return makePairingCode()
    }

    private func makePairingCode() -> String {
        let alphabet = "23456789ABCDEFGHJKLMNPQRSTUVWXYZ"
        let code = (0..<3).map { _ in String((0..<4).map { _ in alphabet.randomElement()! }) }.joined(separator: "-")
        self.code = code
        expires = .now.advanced(by: .seconds(600))
        return code
    }

    public func stop() { end(CancellationError()) }

    private func end(_ error: Error, unexpected: Bool = false) {
        let oldListener = listener
        let notify = unexpected && oldListener != nil && starting == nil
        listener = nil
        code = nil
        paired.removeAll()
        reportPairings()
        origin = ""
        owner = ""
        starting?.resume(throwing: error)
        starting = nil
        oldListener?.cancel()
        for task in requests.values { task.cancel() }
        requests.removeAll()
        for connection in clients.values { connection.cancel() }
        clients.removeAll()
        if notify { onUnexpectedStop?(error) }
    }

    public nonisolated static func serveOrigin(_ input: String) -> String? {
        guard let parts = URLComponents(string: input), parts.scheme == "https",
              parts.user == nil, parts.password == nil, parts.query == nil, parts.fragment == nil,
              parts.path.isEmpty || parts.path == "/", let host = parts.percentEncodedHost?.lowercased(),
              host.hasSuffix(".ts.net"), host.count <= 253 else { return nil }
        let labels = host.split(separator: ".", omittingEmptySubsequences: false)
        guard labels.allSatisfy({ label in
            !label.isEmpty && label.count <= 63 && label.first != "-" && label.last != "-" &&
                label.utf8.allSatisfy { (97...122).contains($0) || (48...57).contains($0) || $0 == 45 }
        }) else { return nil }
        if let port = parts.port {
            guard (1...65535).contains(port) else { return nil }
            return "https://" + host + (port == 443 ? "" : ":\(port)")
        }
        return "https://" + host
    }

    private func accept(_ connection: NWConnection) {
        guard clients.count < 24 else { connection.cancel(); return }
        let id = ObjectIdentifier(connection)
        clients[id] = connection
        connection.start(queue: queue)
        // An incomplete request gets 15 seconds. A fully parsed request gets its own deadline.
        queue.asyncAfter(deadline: .now() + readTimeout) { [weak self, weak connection] in
            Task { @MainActor in
                guard let self, let connection, self.requests[id] == nil else { return }
                self.close(connection)
            }
        }
        receive(connection, buffered: Data())
    }

    private func close(_ connection: NWConnection) {
        let id = ObjectIdentifier(connection)
        guard clients.removeValue(forKey: id) != nil else { return }
        requests.removeValue(forKey: id)?.cancel()
        connection.cancel()
    }

    private func receive(_ connection: NWConnection, buffered: Data) {
        connection.receive(minimumIncompleteLength: 1, maximumLength: 8192) { [weak self] bytes, _, finished, error in
            Task { @MainActor in
                let id = ObjectIdentifier(connection)
                guard let self, self.clients[id] != nil else { return }
                guard error == nil, let bytes, !bytes.isEmpty else { self.close(connection); return }
                let data = buffered + bytes
                do {
                    if let request = try PhoneRequest.parse(data) {
                        self.queue.asyncAfter(deadline: .now() + 120) { [weak self, weak connection] in
                            Task { @MainActor in
                                if let connection { self?.close(connection) }
                            }
                        }
                        self.requests[id] = Task { @MainActor in
                            guard !Task.isCancelled else { return }
                            let response = await self.respond(to: request)
                            if !Task.isCancelled, self.clients[id] != nil { self.send(response, to: connection) }
                        }
                    } else if finished {
                        self.close(connection)
                    } else {
                        self.receive(connection, buffered: data)
                    }
                } catch { self.send(PhoneResponse("400 Bad Request", "Invalid request."), to: connection) }
            }
        }
    }

    private func send(_ response: PhoneResponse, to connection: NWConnection) {
        connection.send(content: response.data, completion: .contentProcessed { [weak self] _ in
            Task { @MainActor in self?.close(connection) }
        })
    }

    private func respond(to request: PhoneRequest) async -> PhoneResponse {
        let headers = request.headers
        guard headers["tailscale-user-login"] == owner, headers["tailscale-funnel-request"] == nil,
              headers["x-forwarded-proto"] == "https", let host = headers["x-forwarded-host"],
              "https://" + host.lowercased() == origin else {
            return PhoneResponse("403 Forbidden", "Open the private Serve address from your configured Tailscale account.")
        }
        if request.method == "GET", request.path == "/" {
            guard let page = Self.page else { return PhoneResponse("500 Internal Server Error", "Phone page unavailable.") }
            let nonce = UUID().uuidString
            var response = PhoneResponse(type: "text/html; charset=utf-8", body: Data(page.replacingOccurrences(of: "__NONCE__", with: nonce).utf8))
            response.nonce = nonce
            return response
        }
        if request.method == "POST" {
            guard headers["origin"] == origin else { return PhoneResponse("403 Forbidden", "Open the private Serve address to make changes.") }
            guard headers["content-type"]?.split(separator: ";").first?.lowercased() == "application/json" else {
                return PhoneResponse("415 Unsupported Media Type", "JSON is required.")
            }
        }
        let decoder = JSONDecoder()
        if request.method == "POST", request.path == "/api/v1/pair" {
            struct Pair: Decodable { let code: String }
            guard let code, ContinuousClock.now < expires, let pair = try? decoder.decode(Pair.self, from: request.body),
                  pair.code.trimmingCharacters(in: .whitespacesAndNewlines).uppercased() == code else {
                return PhoneResponse("401 Unauthorized", "Check the pairing code. Choose Get a new code on your Mac to try again.")
            }
            guard paired.count < 8 else { return PhoneResponse("409 Conflict", "Remove an old phone on your Mac before pairing another.") }
            self.code = nil
            let token = UUID().uuidString + UUID().uuidString
            let agent = (headers["user-agent"] ?? "").lowercased()
            let label = agent.contains("android") ? "Android" : (agent.contains("iphone") || agent.contains("sakina") ? "iPhone" : "Browser")
            paired[token] = PairedPhone(id: UUID(), label: label, pairedAt: .now)
            reportPairings()
            var response = PhoneResponse("204 No Content", "")
            response.cookie = "\(Self.cookieName)=\(token); Path=/; HttpOnly; Secure; SameSite=Strict"
            return response
        }
        let prefix = Self.cookieName + "="
        let tokens = (headers["cookie"] ?? "").split(separator: ";").map { $0.trimmingCharacters(in: .whitespaces) }
            .filter { $0.hasPrefix(prefix) }
        guard tokens.count == 1, let cookie = tokens.first,
              let device = paired[String(cookie.dropFirst(prefix.count))] else { return PhoneResponse("401 Unauthorized", "Pair this browser with your Mac.") }
        if request.method == "POST", request.path == "/api/v1/cloud/review" {
            struct Input: Decodable { let conversationID: String; let question: String; let excerpt: String? }
            guard let input = try? decoder.decode(Input.self, from: request.body),
                  input.conversationID.utf8.count <= 80, !input.question.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty,
                  input.question.utf8.count <= 800, let cloudReview,
                  let review = await cloudReview(device.id, input.conversationID, input.question, input.excerpt),
                  paired[String(cookie.dropFirst(prefix.count))] == device, !Task.isCancelled,
                  let data = try? JSONEncoder().encode(review) else {
                return PhoneResponse("409 Conflict", "Review unavailable. Check the shared notes and ChatGPT settings on your Mac.")
            }
            return PhoneResponse(type: "application/json", body: data)
        }
        if request.method == "POST", request.path == "/api/v1/cloud/send" {
            struct Input: Decodable { let reviewID: UUID }
            guard let input = try? decoder.decode(Input.self, from: request.body), let cloudSend else {
                return PhoneResponse("409 Conflict", "Review the message again before sending.")
            }
            do {
                guard let reply = try await cloudSend(device.id, input.reviewID), !Task.isCancelled,
                      paired[String(cookie.dropFirst(prefix.count))] == device else {
                    return PhoneResponse("409 Conflict", "This review expired. Review a new message before sending.")
                }
                return PhoneResponse(type: "application/json", body: try JSONEncoder().encode(reply))
            } catch {
                return PhoneResponse("409 Conflict", "The request could not finish. Check AI activity on your Mac before retrying.")
            }
        }
        if request.method == "POST", request.path == "/api/v1/ask" {
            struct Question: Decodable { let conversationID: String; let question: String }
            guard let input = try? decoder.decode(Question.self, from: request.body),
                  input.conversationID.utf8.count <= 80, input.question.utf8.count <= 800,
                  !input.question.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty else {
                return PhoneResponse("400 Bad Request", "Enter a short question.")
            }
            guard let answerQuestion else { return PhoneResponse("403 Forbidden", "Enable this conversation on your Mac.") }
            guard activeQuestion == nil else { return PhoneResponse("429 Too Many Requests", "A question is already being answered.") }
            let id = UUID()
            activeQuestion = id
            defer { if activeQuestion == id { activeQuestion = nil } }
            guard let reply = await answerQuestion(device.id, input.conversationID, input.question),
                  paired[String(cookie.dropFirst(prefix.count))] == device, !Task.isCancelled else {
                return PhoneResponse("403 Forbidden", "This conversation is no longer shared.")
            }
            guard let data = try? JSONEncoder().encode(reply) else { return PhoneResponse("500 Internal Server Error", "Try again.") }
            return PhoneResponse(type: "application/json", body: data)
        }
        do {
            var snapshot: TodaySnapshot
            switch (request.method, request.path) {
            case ("GET", "/api/v1/today"):
                snapshot = try await service.today()
                if !Task.isCancelled { onAuthenticatedRead?() }
            case ("POST", "/api/v1/tasks"):
                struct Capture: Decodable { let id: UUID; let title: String }
                let values = try decoder.decode(Capture.self, from: request.body)
                snapshot = try await service.capture(id: values.id, title: values.title)
            case ("POST", "/api/v1/tasks/complete"):
                struct Complete: Decodable { let id: UUID; let completed: Bool }
                let values = try decoder.decode(Complete.self, from: request.body)
                snapshot = try await service.complete(id: values.id, completed: values.completed)
            default: return PhoneResponse("404 Not Found", "Unknown route.")
            }
            guard !Task.isCancelled, paired[String(cookie.dropFirst(prefix.count))] == device else {
                return PhoneResponse("401 Unauthorized", "Pair this phone again.")
            }
            snapshot.sharedSections = sharedSections?()
            return try PhoneResponse(type: "application/json", body: JSONEncoder().encode(snapshot))
        } catch let error as WorkspaceError {
            switch error {
            case .missing: return PhoneResponse("404 Not Found", error.localizedDescription)
            case .invalidTitle: return PhoneResponse("400 Bad Request", error.localizedDescription)
            default: return PhoneResponse("409 Conflict", error.localizedDescription)
            }
        } catch is DecodingError { return PhoneResponse("400 Bad Request", "Check the task details and retry.") }
        catch { return PhoneResponse("503 Service Unavailable", "Could not read or save your tasks. Check the vault on your Mac.") }
    }

    private enum SharingError: LocalizedError {
        case alreadyRunning, configuration, unavailable
        var errorDescription: String? {
            switch self {
            case .alreadyRunning: return "Stop phone sharing before starting it again."
            case .configuration: return "Enter the private HTTPS ts.net address and your exact Tailscale owner login."
            case .unavailable: return "The private listener could not start."
            }
        }
    }
}
