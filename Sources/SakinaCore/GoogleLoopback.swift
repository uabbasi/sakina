import Foundation
import Network

@MainActor
public final class GoogleLoopback {
    public init() {}

    public func authorize(client: GoogleDesktopClient, sources: Set<GoogleSource>, api: GoogleAPI,
                          open: @escaping @MainActor (URL) -> Bool) async throws -> GoogleGrant {
        let auth = GoogleAuthorization()
        let listener = OAuthLoopback<String>(callback: { auth.callback(path: $0)?.mapError { $0 as Error } })
        let (code, redirect) = try await api.record(.googleSignIn) {
            try await listener.receive(path: "/", failure: GoogleError.signIn, timeout: GoogleError.timedOut) {
                open(auth.url(client: client, sources: sources, redirect: $0))
            }
        }
        return try await api.exchange(code: code, verifier: auth.verifier, redirect: redirect, client: client, sources: sources)
    }
}

/// Each authorization attempt owns one listener, bound only to the IPv4 loopback interface.
@MainActor
final class OAuthLoopback<Value> {
    private let queue = DispatchQueue(label: "Sakina browser sign-in")
    private var listener: NWListener?
    private var clients: [ObjectIdentifier: NWConnection] = [:]
    private var waiting: CheckedContinuation<Value, Error>?
    private var timeout: Task<Void, Never>?
    private let callback: (String) -> Result<Value, Error>?

    init(callback: @escaping (String) -> Result<Value, Error>?) { self.callback = callback }

    func receive(path: String, failure: Error, timeout timeoutError: Error,
                 open: @escaping @MainActor (String) -> Bool) async throws -> (Value, String) {
        try Task.checkCancellation()
        let parameters = NWParameters.tcp
        parameters.requiredLocalEndpoint = .hostPort(host: "127.0.0.1", port: .any)
        let listener = try NWListener(using: parameters)
        self.listener = listener
        var redirect = ""
        let value: Value = try await withTaskCancellationHandler {
            try await withCheckedThrowingContinuation { continuation in
                self.waiting = continuation
                listener.stateUpdateHandler = { [weak self, weak listener] state in
                    Task { @MainActor in
                        guard let self, let listener, self.listener === listener else { return }
                        switch state {
                        case .ready:
                            guard let port = listener.port, redirect.isEmpty else { return }
                            redirect = "http://127.0.0.1:\(port.rawValue)\(path)"
                            if !open(redirect) {
                                self.finish(.failure(failure))
                            }
                        case .waiting, .failed, .cancelled: self.finish(.failure(failure))
                        default: break
                        }
                    }
                }
                listener.newConnectionHandler = { [weak self, weak listener] connection in
                    Task { @MainActor in
                        guard let self, let listener, self.listener === listener, let port = listener.port,
                              self.clients.count < 8 else { connection.cancel(); return }
                        self.clients[ObjectIdentifier(connection)] = connection
                        connection.start(queue: self.queue)
                        self.read(connection, buffer: Data(), port: port.rawValue)
                    }
                }
                timeout = Task {
                    do { try await Task.sleep(for: .seconds(180)) } catch { return }
                    finish(.failure(timeoutError))
                }
                listener.start(queue: queue)
            }
        } onCancel: { Task { @MainActor in self.finish(.failure(CancellationError())) } }
        try Task.checkCancellation()
        return (value, redirect)
    }

    private func read(_ connection: NWConnection, buffer: Data, port: UInt16) {
        connection.receive(minimumIncompleteLength: 1, maximumLength: 4096) { [weak self] piece, _, done, failure in
            Task { @MainActor in
                let id = ObjectIdentifier(connection)
                guard let self, self.clients[id] != nil else { return }
                var bytes = buffer
                if let piece { bytes.append(piece) }
                do {
                    if let request = try PhoneRequest.parse(bytes) {
                        let result = request.method == "GET" && request.headers["host"] == "127.0.0.1:\(port)" && request.body.isEmpty
                            ? self.callback(request.path) : nil
                        self.clients.removeValue(forKey: id)
                        let response = result == nil ? PhoneResponse("400 Bad Request", "This sign-in link is unavailable.")
                            : PhoneResponse("200 OK", "Return to Sakina to finish. You can close this tab.")
                        connection.send(content: response.data, completion: .contentProcessed { _ in connection.cancel() })
                        if let result { self.finish(result) }
                        return
                    }
                    guard !done, failure == nil, !bytes.isEmpty else { throw PhoneHTTPError.badRequest }
                    self.read(connection, buffer: bytes, port: port)
                } catch {
                    self.clients.removeValue(forKey: id)
                    connection.cancel()
                }
            }
        }
    }

    private func finish(_ result: Result<Value, Error>) {
        timeout?.cancel()
        timeout = nil
        listener?.cancel()
        listener = nil
        clients.values.forEach { $0.cancel() }
        clients.removeAll()
        waiting?.resume(with: result)
        waiting = nil
    }
}
