import CryptoKit
import Foundation
import Security

/// Store the entire record in Keychain so rotating credentials are replaced together.
public struct ChatGPTRegistration: Codable, Sendable {
    public let hostID: String
    public let clientID: String
    public let subject: String
    public let email: String?
    public let accessToken: String
    public let expires: Date
    let refreshToken: String?
    let idToken: String?
    let nonce: String?
    let scopes: Set<String>

    public var isSignedIn: Bool { !accessToken.isEmpty }
    public var canUsePlan: Bool { isSignedIn && scopes.contains("chatgpt.tokens.use.direct") }
    public var signedOut: Self {
        Self(hostID: hostID, clientID: clientID, subject: subject, email: email, accessToken: "",
             expires: .distantPast, refreshToken: nil, idToken: nil, nonce: nil, scopes: [])
    }
}

public enum ChatGPTAuthorization {
    public enum Problem: LocalizedError {
        case signIn, timedOut, denied, identity, wrongAccount, reconnect, unavailable
        public var errorDescription: String? {
            switch self {
            case .signIn: return "ChatGPT sign-in could not finish. Start sign-in again."
            case .timedOut: return "ChatGPT sign-in timed out. Start sign-in again."
            case .denied: return "You declined the ChatGPT connection."
            case .identity: return "Sakina could not verify the ChatGPT account."
            case .wrongAccount: return "This sign-in belongs to a different ChatGPT account. Add it as a separate account."
            case .reconnect: return "Your ChatGPT session has expired. Sign in again."
            case .unavailable: return "Sakina could not reach ChatGPT. Try again later."
            }
        }
    }

    private enum ExchangeError: Error { case expiredCode }

    static let issuer = "https://auth.openai.com"
    private static let tokenURL = URL(string: issuer + "/api/accounts/oauth/token")!
    private static let revokeURL = URL(string: issuer + "/api/accounts/oauth/revoke")!
    private static let keysURL = URL(string: issuer + "/.well-known/jwks.json")!
    private static let resource = "https://api.openai.com/v1"
    private static let dynamicClient = "dynamic_agent_client"

    struct Attempt {
        let state = GoogleAuthorization.randomValue()
        let nonce = GoogleAuthorization.randomValue()
        let verifier = GoogleAuthorization.randomValue()
        let hostID: String
        let previous: ChatGPTRegistration?
        var pendingClientID: String? = nil
        private var issuedClientID: String? { previous?.clientID ?? pendingClientID }

        func url(redirect: String) -> URL {
            var url = URLComponents(string: issuer + "/api/accounts/authorize")!
            var items = [
                URLQueryItem(name: "client_id", value: issuedClientID ?? dynamicClient),
                .init(name: "ext_agent_host_id", value: hostID), .init(name: "response_type", value: "code"),
                .init(name: "scope", value: "openid profile email offline_access resource.invoke chatgpt.tokens.use.direct"),
                .init(name: "resource", value: resource), .init(name: "redirect_uri", value: redirect),
                .init(name: "state", value: state), .init(name: "nonce", value: nonce),
                .init(name: "code_challenge_method", value: "S256"),
                .init(name: "code_challenge", value: GoogleAuthorization.base64URL(Data(SHA256.hash(data: Data(verifier.utf8)))))
            ]
            if let previous {
                if let token = previous.idToken { items.append(.init(name: "id_token_hint", value: token)) }
                if let email = previous.email { items.append(.init(name: "login_hint", value: email)) }
                if previous.isSignedIn && !previous.canUsePlan { items.append(.init(name: "prompt", value: "consent")) }
            } else if issuedClientID == nil { items.append(.init(name: "agent_name_hint", value: "Sakina")) }
            url.queryItems = items
            // OAuth query parameters use form semantics, where a literal plus means a space.
            url.percentEncodedQuery = url.percentEncodedQuery?.replacingOccurrences(of: "+", with: "%2B")
            return url.url!
        }

        struct Callback { let clientID: String; let code: String }

        func callback(_ path: String) -> Result<Callback, Error>? {
            guard let url = URLComponents(string: path), url.scheme == nil, url.host == nil,
                  url.percentEncodedPath == "/auth/callback", url.fragment == nil, let items = url.queryItems,
                  items.filter({ $0.name == "state" }).map(\.value) == [state] else { return nil }
            if let error = items.first(where: { $0.name == "error" }) {
                return .failure(error.value == "access_denied" ? Problem.denied : Problem.signIn)
            }
            let codes = items.filter { $0.name == "code" }
            let clients = items.filter { $0.name == "client_id" }
            guard codes.count == 1, let code = codes.first?.value, AIHTTP.validCredential(code),
                  clients.count <= 1, clients.isEmpty || clients[0].value != nil,
                  let client = clients.first?.value ?? issuedClientID, validClient(client) else { return .failure(Problem.signIn) }
            if let issuedClientID, client != issuedClientID { return .failure(Problem.wrongAccount) }
            return .success(Callback(clientID: client, code: code))
        }
    }

    private static func validClient(_ client: String) -> Bool {
        AIHTTP.validCredential(client) && client.utf8.count <= 512 && client != dynamicClient
    }

    @MainActor
    public static func signIn(hostID: String, previous: ChatGPTRegistration?,
                              pendingClientID: String? = nil, issued: @escaping @MainActor (String) throws -> Void = { _ in },
                              open: @escaping @MainActor (URL) -> Bool) async throws -> ChatGPTRegistration {
        let session = AIHTTP.session()
        defer { session.invalidateAndCancel() }
        return try await signIn(hostID: hostID, previous: previous, pendingClientID: pendingClientID,
                                issued: issued, session: session, open: open)
    }

    @MainActor
    static func signIn(hostID: String, previous: ChatGPTRegistration?, pendingClientID: String? = nil,
                       issued: @escaping @MainActor (String) throws -> Void = { _ in }, session: URLSession,
                       open: @escaping @MainActor (URL) -> Bool) async throws -> ChatGPTRegistration {
        guard hostID.hasPrefix("urn:uuid:"), UUID(uuidString: String(hostID.dropFirst(9))) != nil,
              pendingClientID.map({ previous == nil && validClient($0) }) ?? true,
              previous.map({ $0.hostID == hostID && validClient($0.clientID) && !$0.subject.isEmpty }) ?? true
        else { throw Problem.signIn }
        var pending = pendingClientID
        var retried = false
        while true {
            let attempt = Attempt(hostID: hostID, previous: previous, pendingClientID: pending)
            let listener = OAuthLoopback(callback: attempt.callback)
            let (callback, redirect) = try await listener.receive(path: "/auth/callback", failure: Problem.signIn, timeout: Problem.timedOut) {
                open(attempt.url(redirect: $0))
            }
            if previous == nil && pending == nil {
                try issued(callback.clientID)
                pending = callback.clientID
            }
            do { return try await exchange(attempt, callback: callback, redirect: redirect, session: session) }
            catch ExchangeError.expiredCode {
                // A spent code still belongs to an issued registration. Retry that client once.
                guard !retried else { throw Problem.signIn }
                retried = true
            }
        }
    }

    static func exchange(_ attempt: Attempt, callback: Attempt.Callback, redirect: String,
                         session: URLSession) async throws -> ChatGPTRegistration {
        let data = try await request(tokenURL, fields: ["grant_type": "authorization_code", "client_id": callback.clientID,
            "code": callback.code, "redirect_uri": redirect, "code_verifier": attempt.verifier, "resource": resource], session: session)
        let tokens = try Tokens(data)
        guard let token = tokens.id_token, let scopes = tokens.grantedScopes else { throw Problem.identity }
        let keys = try await request(keysURL, session: session)
        let identity = try verified(token, keys: keys, clientID: callback.clientID, nonce: attempt.nonce, refreshing: false)
        if let previous = attempt.previous, previous.subject != identity.subject || previous.clientID != callback.clientID {
            throw Problem.wrongAccount
        }
        return ChatGPTRegistration(hostID: attempt.hostID, clientID: callback.clientID, subject: identity.subject,
                                   email: identity.email, accessToken: tokens.access_token, expires: tokens.expiry,
                                   refreshToken: tokens.refresh_token, idToken: token, nonce: attempt.nonce, scopes: scopes)
    }

    public static func refresh(_ old: ChatGPTRegistration) async throws -> ChatGPTRegistration {
        let session = AIHTTP.session()
        defer { session.invalidateAndCancel() }
        return try await refresh(old, session: session)
    }

    static func refresh(_ old: ChatGPTRegistration, session: URLSession) async throws -> ChatGPTRegistration {
        guard old.isSignedIn, validClient(old.clientID), let refresh = old.refreshToken,
              AIHTTP.validCredential(refresh) else { throw Problem.reconnect }
        // Resolve verification keys before consuming a rotating refresh token.
        let keys = try await request(keysURL, session: session)
        let data = try await request(tokenURL, fields: ["grant_type": "refresh_token", "client_id": old.clientID,
            "refresh_token": refresh, "resource": resource], session: session)
        let tokens = try Tokens(data)
        guard let replacement = tokens.refresh_token else { throw Problem.signIn }
        var email = old.email
        if let token = tokens.id_token {
            let identity = try verified(token, keys: keys, clientID: old.clientID, nonce: old.nonce, refreshing: true)
            guard identity.subject == old.subject else { throw Problem.wrongAccount }
            email = identity.email ?? email
        }
        return ChatGPTRegistration(hostID: old.hostID, clientID: old.clientID, subject: old.subject, email: email,
                                   accessToken: tokens.access_token, expires: tokens.expiry, refreshToken: replacement,
                                   idToken: tokens.id_token ?? old.idToken, nonce: old.nonce, scopes: tokens.grantedScopes ?? old.scopes)
    }

    public static func revoke(_ old: ChatGPTRegistration) async throws {
        let session = AIHTTP.session()
        defer { session.invalidateAndCancel() }
        try await revoke(old, session: session)
    }

    static func revoke(_ old: ChatGPTRegistration, session: URLSession) async throws {
        guard let refresh = old.refreshToken else { return }
        let fields = ["token": refresh, "token_type_hint": "refresh_token", "client_id": old.clientID]
        do { _ = try await request(revokeURL, fields: fields, session: session) }
        catch Problem.unavailable {
            try await Task.sleep(for: .seconds(1))
            _ = try await request(revokeURL, fields: fields, session: session)
        }
    }

    private struct Tokens: Decodable {
        let access_token: String
        let refresh_token: String?
        let id_token: String?
        let token_type: String
        let expires_in: Int
        let scope: String?

        var expiry: Date { Date().addingTimeInterval(Double(expires_in)) }
        var grantedScopes: Set<String>? { scope.map { Set($0.split(separator: " ").map(String.init)) } }

        init(_ data: Data) throws {
            guard let tokens = try? JSONDecoder().decode(Self.self, from: data), tokens.token_type.lowercased() == "bearer",
                  AIHTTP.validCredential(tokens.access_token), tokens.expires_in > 0,
                  tokens.refresh_token.map(AIHTTP.validCredential) ?? true,
                  !(tokens.grantedScopes?.contains("offline_access") == true && tokens.refresh_token == nil) else { throw Problem.signIn }
            self = tokens
        }
    }

    private static func request(_ url: URL, fields: [String: String]? = nil, session: URLSession) async throws -> Data {
        var request = URLRequest(url: url, cachePolicy: .reloadIgnoringLocalCacheData, timeoutInterval: 25)
        request.setValue("application/json", forHTTPHeaderField: "Accept")
        if let fields {
            request.httpMethod = "POST"
            request.setValue("application/x-www-form-urlencoded", forHTTPHeaderField: "Content-Type")
            var form = URLComponents()
            form.queryItems = fields.map { URLQueryItem(name: $0.key, value: $0.value) }
            request.httpBody = Data((form.percentEncodedQuery ?? "").replacingOccurrences(of: "+", with: "%2B").utf8)
        }
        do {
            let (bytes, response) = try await session.bytes(for: request)
            let data = try await AIHTTP.read(bytes, limit: 256 * 1024)
            guard let http = response as? HTTPURLResponse else { throw Problem.signIn }
            if http.statusCode == 200 { return data }
            if http.statusCode >= 500 || http.statusCode == 429 { throw Problem.unavailable }
            let body = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any]
            let code = (body?["error"] as? [String: Any])?["code"] as? String ?? body?["error"] as? String
            if fields?["grant_type"] == "authorization_code", code == "invalid_grant" { throw ExchangeError.expiredCode }
            if fields?["grant_type"] == "refresh_token", ["invalid_grant", "invalid_refresh_token", "token_expired",
                "refresh_token_expired", "refresh_token_invalidated", "refresh_token_reused"].contains(code) {
                throw Problem.reconnect
            }
            throw Problem.signIn
        } catch is URLError {
            try Task.checkCancellation()
            throw Problem.unavailable
        }
    }

    struct Identity { let subject: String; let email: String? }

    static func verified(_ token: String, keys: Data, clientID: String, nonce: String?, refreshing: Bool,
                         now: Date = Date()) throws -> Identity {
        struct Header: Decodable { let alg: String; let kid: String; let crit: [String]? }
        struct JWK: Decodable { let kid: String?; let kty: String; let alg: String?; let use: String?; let n: String?; let e: String? }
        struct KeySet: Decodable { let keys: [JWK] }
        struct Claims: Decodable {
            let iss: String; let sub: String; let aud: Audience; let azp: String?; let nonce: String?
            let exp: Double; let nbf: Double?; let email: String?
        }
        let parts = token.split(separator: ".", omittingEmptySubsequences: false)
        let decoder = JSONDecoder()
        guard token.utf8.count <= 64 * 1024, parts.count == 3, let head = unbase64URL(parts[0]),
              let header = try? decoder.decode(Header.self, from: head), header.alg == "RS256", !header.kid.isEmpty, header.crit == nil,
              let keySet = try? decoder.decode(KeySet.self, from: keys) else { throw Problem.identity }
        let matching = keySet.keys.filter { $0.kid == header.kid }
        guard matching.count == 1, let jwk = matching.first, jwk.kty == "RSA", jwk.use == nil || jwk.use == "sig",
              jwk.alg == nil || jwk.alg == "RS256", let n = jwk.n.flatMap(unbase64URL), let e = jwk.e.flatMap(unbase64URL),
              (256...1024).contains(n.count), (1...8).contains(e.count), let signature = unbase64URL(parts[2]) else { throw Problem.identity }

        // Security imports a PKCS#1 RSAPublicKey: a DER sequence of two positive INTEGERs.
        func der(_ tag: UInt8, _ bytes: Data) -> Data {
            let count = bytes.count
            let length: [UInt8] = count < 128 ? [UInt8(count)] : count < 256
                ? [0x81, UInt8(count)] : [0x82, UInt8(count >> 8), UInt8(count & 0xff)]
            return Data([tag] + length) + bytes
        }
        func integer(_ bytes: Data) -> Data {
            der(0x02, bytes.first! >= 128 ? Data([0]) + bytes : bytes)
        }
        let attributes = [kSecAttrKeyType: kSecAttrKeyTypeRSA, kSecAttrKeyClass: kSecAttrKeyClassPublic] as CFDictionary
        let message = Data((parts[0] + "." + parts[1]).utf8)
        guard let key = SecKeyCreateWithData(der(0x30, integer(n) + integer(e)) as CFData, attributes, nil),
              SecKeyVerifySignature(key, .rsaSignatureMessagePKCS1v15SHA256, message as CFData, signature as CFData, nil),
              let body = unbase64URL(parts[1]), let claims = try? decoder.decode(Claims.self, from: body),
              claims.iss == issuer, !claims.sub.isEmpty, claims.aud.values.contains(clientID),
              claims.azp.map({ $0 == clientID }) ?? (claims.aud.values.count == 1),
              claims.exp > now.timeIntervalSince1970, (claims.nbf ?? 0) <= now.timeIntervalSince1970,
              (refreshing && claims.nonce == nil) || (nonce != nil && claims.nonce == nonce)
        else { throw Problem.identity }
        return Identity(subject: claims.sub, email: claims.email)
    }

    private struct Audience: Decodable {
        let values: [String]
        init(from decoder: Decoder) throws {
            let value = try decoder.singleValueContainer()
            if let single = try? value.decode(String.self) { values = [single] }
            else { values = try value.decode([String].self) }
        }
    }

    private static func unbase64URL<S: StringProtocol>(_ text: S) -> Data? {
        guard !text.isEmpty, text.utf8.allSatisfy({ (65...90).contains($0) || (97...122).contains($0)
            || (48...57).contains($0) || $0 == 45 || $0 == 95 }) else { return nil }
        let base64 = text.replacingOccurrences(of: "-", with: "+").replacingOccurrences(of: "_", with: "/")
        return Data(base64Encoded: base64 + String(repeating: "=", count: (4 - base64.count % 4) % 4))
    }
}
