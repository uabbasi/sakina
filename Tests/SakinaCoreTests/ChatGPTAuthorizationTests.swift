import CryptoKit
import Security
import XCTest
@testable import SakinaCore

private typealias Auth = ChatGPTAuthorization

private struct TestSigner {
    let key: SecKey
    let jwks: Data

    init() throws {
        let attributes = [kSecAttrKeyType: kSecAttrKeyTypeRSA, kSecAttrKeySizeInBits: 2048] as CFDictionary
        key = try XCTUnwrap(SecKeyCreateRandomKey(attributes, nil))
        let publicKey = try XCTUnwrap(SecKeyCopyPublicKey(key))
        let der = try XCTUnwrap(SecKeyCopyExternalRepresentation(publicKey, nil)) as Data
        // Apple's 2048-bit PKCS#1 key has a 256-byte modulus followed by INTEGER 65537.
        XCTAssertEqual(Array(der.suffix(5)), [2, 3, 1, 0, 1])
        let modulus = GoogleAuthorization.base64URL(Data(der.dropLast(5).suffix(256)))
        jwks = try JSONSerialization.data(withJSONObject: ["keys": [
            ["kid": "fixture", "alg": "RS256", "use": "sig", "kty": "RSA", "n": modulus, "e": "AQAB"]
        ]])
    }

    func sign(nonce: String, claims: [String: Any] = [:], alg: String = "RS256") throws -> String {
        let head = try JSONSerialization.data(withJSONObject: ["alg": alg, "kid": "fixture"])
        var body: [String: Any] = ["iss": Auth.issuer, "sub": "account", "aud": "oaiapp_fixture", "nonce": nonce,
            "exp": Int(Date().timeIntervalSince1970) + 600, "email": "hello+fixture@example.com"]
        body.merge(claims) { _, value in value }
        let message = GoogleAuthorization.base64URL(head) + "." + GoogleAuthorization.base64URL(try JSONSerialization.data(withJSONObject: body))
        let signature = try XCTUnwrap(SecKeyCreateSignature(key, .rsaSignatureMessagePKCS1v15SHA256, Data(message.utf8) as CFData, nil))
        return message + "." + GoogleAuthorization.base64URL(signature as Data)
    }
}

private final class ChatGPTAuthProtocol: AIStubProtocol {
    static let signer = try! TestSigner()
    static let redirect = "http://127.0.0.1:1337/auth/callback"

    override func startLoading() {
        do {
            let url = try XCTUnwrap(request.url)
            XCTAssertEqual(url.scheme, "https")
            XCTAssertEqual(url.host, "auth.openai.com")
            XCTAssertNil(url.query)
            if url.path == "/.well-known/jwks.json" {
                XCTAssertEqual(request.httpMethod, "GET")
                return respond(200, String(decoding: Self.signer.jwks, as: UTF8.self))
            }
            XCTAssertEqual(request.httpMethod, "POST")
            XCTAssertEqual(request.value(forHTTPHeaderField: "Content-Type"), "application/x-www-form-urlencoded")
            var data = request.httpBody ?? Data()
            if data.isEmpty, let stream = request.httpBodyStream {
                stream.open()
                defer { stream.close() }
                var buffer = [UInt8](repeating: 0, count: 8192)
                let count = stream.read(&buffer, maxLength: buffer.count)
                if count > 0 { data.append(contentsOf: buffer.prefix(count)) }
            }
            var form = URLComponents()
            form.percentEncodedQuery = String(decoding: data, as: UTF8.self)
            let fields = Dictionary(uniqueKeysWithValues: (form.queryItems ?? []).map { ($0.name, $0.value ?? "") })
            XCTAssertEqual(fields["client_id"], "oaiapp_fixture")
            XCTAssertNil(fields["scope"])
            if url.path == "/api/accounts/oauth/revoke" {
                XCTAssertEqual(fields, ["client_id": "oaiapp_fixture", "token_type_hint": "refresh_token", "token": "rotated"])
                return respond(200, "")
            }
            XCTAssertEqual(url.path, "/api/accounts/oauth/token")
            XCTAssertEqual(fields["resource"], "https://api.openai.com/v1")
            var tokens: [String: Any] = ["access_token": "access", "refresh_token": "rotated", "token_type": "Bearer", "expires_in": 3600]
            switch fields["grant_type"] {
            case "authorization_code":
                let code = try XCTUnwrap(fields["code"]).components(separatedBy: "|")
                if code == ["spent"] { return respond(400, #"{"error":"invalid_grant"}"#) }
                if code.count == 3 {
                    XCTAssertEqual(fields["redirect_uri"], code[2])
                    let verifier = try XCTUnwrap(fields["code_verifier"])
                    XCTAssertEqual(code[1], GoogleAuthorization.base64URL(Data(SHA256.hash(data: Data(verifier.utf8)))))
                } else {
                    XCTAssertEqual(fields["redirect_uri"], Self.redirect)
                    XCTAssertEqual(code.last, fields["code_verifier"])
                }
                tokens["id_token"] = try Self.signer.sign(nonce: code[0])
                tokens["scope"] = "openid offline_access resource.invoke chatgpt.tokens.use.direct"
            case "refresh_token":
                switch fields["refresh_token"] {
                case "rotated": tokens["scope"] = "openid"; tokens["refresh_token"] = "replacement"
                case "revoked": return respond(400, #"{"error":{"code":"refresh_token_reused"}}"#)
                case "unavailable": return respond(503, "")
                case "changed-subject": tokens["id_token"] = try Self.signer.sign(nonce: "n", claims: ["sub": "someone-else"])
                case "same-scope": break
                default: XCTFail("Unexpected refresh fixture")
                }
            default: XCTFail("Unexpected grant type")
            }
            respond(200, String(decoding: try JSONSerialization.data(withJSONObject: tokens), as: UTF8.self))
        } catch { client?.urlProtocol(self, didFailWithError: error) }
    }
}

final class ChatGPTAuthorizationTests: XCTestCase {
    private let hostID = "urn:uuid:" + UUID().uuidString.lowercased()

    private func registration(refresh: String = "same-scope", subject: String = "account") -> ChatGPTRegistration {
        ChatGPTRegistration(hostID: hostID, clientID: "oaiapp_fixture", subject: subject, email: "hello+fixture@example.com",
                            accessToken: "access", expires: .distantPast, refreshToken: refresh, idToken: "hint", nonce: "n",
                            scopes: ["chatgpt.tokens.use.direct"])
    }

    func testProviderSessionDoesNotPersistCredentialsOrCacheResponses() {
        let session = AIHTTP.session()
        defer { session.invalidateAndCancel() }
        XCTAssertNil(session.configuration.urlCredentialStorage)
        XCTAssertNil(session.configuration.httpCookieStorage)
        XCTAssertNil(session.configuration.urlCache)
        XCTAssertFalse(session.configuration.httpShouldSetCookies)
        XCTAssertEqual(session.configuration.timeoutIntervalForResource, 90)
    }

    func testFreshAuthorizationUsesPKCEAndRejectsMisboundCallbacks() throws {
        let attempt = Auth.Attempt(hostID: hostID, previous: nil)
        let url = attempt.url(redirect: ChatGPTAuthProtocol.redirect)
        let query = Dictionary(uniqueKeysWithValues: URLComponents(url: url, resolvingAgainstBaseURL: false)!.queryItems!.map { ($0.name, $0.value!) })
        XCTAssertEqual(url.host, "auth.openai.com")
        XCTAssertEqual(query["client_id"], "dynamic_agent_client")
        XCTAssertEqual(query["agent_name_hint"], "Sakina")
        XCTAssertEqual(query["ext_agent_host_id"], hostID)
        XCTAssertEqual(query["code_challenge"], GoogleAuthorization.base64URL(Data(SHA256.hash(data: Data(attempt.verifier.utf8)))))
        XCTAssertNotEqual(query["nonce"], query["state"])
        XCTAssertTrue(try XCTUnwrap(query["scope"]).contains("chatgpt.tokens.use.direct"))
        let path = "/auth/callback?state=" + attempt.state
        XCTAssertNil(attempt.callback("/auth/callback?state=other&code=abc"))
        XCTAssertNil(attempt.callback("/?state=" + attempt.state))
        XCTAssertNil(attempt.callback(path + "&state=" + attempt.state))
        for suffix in ["&error=access_denied", "&code=abc", "&code=abc&client_id=dynamic_agent_client",
                       "&code=abc&code=other&client_id=issued", "&code=abc&client_id=x&client_id=y"] {
            XCTAssertThrowsError(try XCTUnwrap(attempt.callback(path + suffix)).get())
        }
        XCTAssertEqual(try attempt.callback(path + "&code=abc&client_id=issued")?.get().clientID, "issued")
        let resumed = Auth.Attempt(hostID: hostID, previous: nil, pendingClientID: "already-issued")
        let resumedURL = resumed.url(redirect: ChatGPTAuthProtocol.redirect).absoluteString
        XCTAssertTrue(resumedURL.contains("client_id=already-issued"))
        XCTAssertFalse(resumedURL.contains("agent_name_hint"))
        XCTAssertThrowsError(try XCTUnwrap(resumed.callback("/auth/callback?state=" + resumed.state + "&code=good&client_id=different")).get())
        let previous = registration()
        let returning = Auth.Attempt(hostID: hostID, previous: previous)
        let returningURL = returning.url(redirect: ChatGPTAuthProtocol.redirect).absoluteString
        XCTAssertFalse(returningURL.contains("agent_name_hint"))
        XCTAssertTrue(returningURL.contains("id_token_hint=hint"))
        XCTAssertTrue(returningURL.contains("hello%2Bfixture"))
        let returned = "/auth/callback?state=" + returning.state + "&code=abc"
        XCTAssertEqual(try returning.callback(returned)?.get().clientID, previous.clientID)
        XCTAssertThrowsError(try XCTUnwrap(returning.callback(returned + "&client_id=different")).get())
    }

    @MainActor
    func testSpentCodeRetriesOnceWithSameClientAndNewBrowserState() async throws {
        let session = ChatGPTAuthProtocol.session()
        defer { session.invalidateAndCancel() }
        var clients: [String] = []
        var states: [String] = []
        var issued: [String] = []
        let task = Task {
            try await Auth.signIn(hostID: hostID, previous: nil, issued: { issued.append($0) }, session: session) { url in
                let params = URLComponents(url: url, resolvingAgainstBaseURL: false)?.queryItems ?? []
                let query = Dictionary(uniqueKeysWithValues: params.map { ($0.name, $0.value ?? "") })
                guard let state = query["state"], let redirect = query["redirect_uri"],
                      var callback = URLComponents(string: redirect), let client = query["client_id"],
                      let nonce = query["nonce"], let challenge = query["code_challenge"] else { return false }
                clients.append(client)
                states.append(state)
                XCTAssertEqual(callback.host, "127.0.0.1")
                XCTAssertEqual(callback.path, "/auth/callback")
                let first = clients.count == 1
                XCTAssertEqual(query["agent_name_hint"], first ? "Sakina" : nil)
                callback.queryItems = [.init(name: "state", value: state),
                    .init(name: "code", value: first ? "spent" : [nonce, challenge, redirect].joined(separator: "|"))]
                if first { callback.queryItems?.append(.init(name: "client_id", value: "oaiapp_fixture")) }
                guard let localURL = callback.url else { return false }
                Task {
                    do { _ = try await URLSession.shared.data(from: localURL) }
                    catch { XCTFail("Local sign-in callback failed") }
                }
                return true
            }
        }
        let deadline = Task { try await Task.sleep(for: .seconds(8)); task.cancel() }
        defer { deadline.cancel() }
        let result = try await task.value
        XCTAssertTrue(result.canUsePlan)
        XCTAssertEqual(clients, ["dynamic_agent_client", "oaiapp_fixture"])
        XCTAssertEqual(Set(states).count, 2)
        XCTAssertEqual(issued, ["oaiapp_fixture"])
    }

    func testVerifiesSignedIdentityIncludingAudienceExpiryAndNonce() throws {
        let signer = try TestSigner()
        func verify(_ token: String, keys: Data? = nil) throws -> String {
            try Auth.verified(token, keys: keys ?? signer.jwks, clientID: "oaiapp_fixture", nonce: "expected", refreshing: false).subject
        }
        let valid = try signer.sign(nonce: "expected")
        XCTAssertEqual(try verify(valid), "account")
        for change: [String: Any] in [["iss": "https://example.org"], ["aud": "other"], ["aud": ["oaiapp_fixture", "other"]],
                                       ["azp": "other"], ["exp": 0], ["sub": ""], ["nonce": "different"]] {
            XCTAssertThrowsError(try verify(signer.sign(nonce: "expected", claims: change)))
        }
        XCTAssertThrowsError(try verify(signer.sign(nonce: "expected", alg: "none")))
        XCTAssertThrowsError(try verify(valid, keys: TestSigner().jwks))
        let fields = valid.split(separator: ".")
        let tampered = fields[0] + "." + GoogleAuthorization.base64URL(Data("{}".utf8)) + "." + fields[2]
        XCTAssertThrowsError(try verify(String(tampered)))
    }

    func testExchangeRefreshAndSignOutKeepTheRegistrationAndReplaceSecrets() async throws {
        let session = ChatGPTAuthProtocol.session()
        defer { session.invalidateAndCancel() }
        let attempt = Auth.Attempt(hostID: hostID, previous: nil)
        let callback = Auth.Attempt.Callback(clientID: "oaiapp_fixture", code: attempt.nonce + "|" + attempt.verifier)
        let issued = try await Auth.exchange(attempt, callback: callback, redirect: ChatGPTAuthProtocol.redirect, session: session)
        XCTAssertTrue(issued.canUsePlan)
        XCTAssertEqual(issued.subject, "account")
        XCTAssertEqual(issued.email, "hello+fixture@example.com")
        XCTAssertGreaterThan(issued.expires, Date())
        let refreshed = try await Auth.refresh(issued, session: session)
        XCTAssertFalse(refreshed.canUsePlan)
        XCTAssertEqual(refreshed.refreshToken, "replacement")
        XCTAssertEqual(refreshed.idToken, issued.idToken)
        let restored = try JSONDecoder().decode(ChatGPTRegistration.self, from: JSONEncoder().encode(issued.signedOut))
        XCTAssertEqual(restored.clientID, issued.clientID)
        XCTAssertEqual(restored.subject, issued.subject)
        XCTAssertEqual(restored.hostID, issued.hostID)
        XCTAssertNil(restored.refreshToken)
        XCTAssertNil(restored.idToken)
        XCTAssertFalse(restored.isSignedIn)
        XCTAssertFalse(restored.canUsePlan)
        XCTAssertFalse(Auth.Attempt(hostID: hostID, previous: restored).url(redirect: ChatGPTAuthProtocol.redirect).absoluteString.contains("id_token_hint"))
        try await Auth.revoke(issued, session: session)
    }

    func testRefreshPreservesUnchangedScopesAndDistinguishesTerminalErrors() async throws {
        let session = ChatGPTAuthProtocol.session()
        defer { session.invalidateAndCancel() }
        let unchanged = try await Auth.refresh(registration(), session: session)
        XCTAssertTrue(unchanged.canUsePlan)
        XCTAssertEqual(unchanged.refreshToken, "rotated")
        for (token, expected): (String, Auth.Problem) in [("revoked", .reconnect), ("unavailable", .unavailable), ("changed-subject", .wrongAccount)] {
            do { _ = try await Auth.refresh(registration(refresh: token), session: session); XCTFail("Expected refresh failure") }
            catch { XCTAssertEqual(error as? Auth.Problem, expected) }
        }
        let reconnect = Auth.Attempt(hostID: hostID, previous: registration(subject: "different"))
        let code = reconnect.nonce + "|" + reconnect.verifier
        do {
            _ = try await Auth.exchange(reconnect, callback: .init(clientID: "oaiapp_fixture", code: code),
                                        redirect: ChatGPTAuthProtocol.redirect, session: session)
            XCTFail("Expected pinned subject mismatch")
        } catch { XCTAssertEqual(error as? Auth.Problem, .wrongAccount) }
    }
}
