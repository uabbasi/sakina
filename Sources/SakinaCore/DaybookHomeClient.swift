import CryptoKit
import Foundation

public struct DaybookHomeListing: Decodable {
    public struct Install: Decodable {
        public let id: String
        public let backups: [Copy]
    }
    public struct Copy: Decodable {
        public let name: String
        public let sessions: Int
        public let weights: Int
        public let moodEntries: Int?
        public let platform: String?
    }
    public let login: String
    public let installs: [Install]
    public let accountBoundUploads: Bool?
}

/// Health exports must stay on the host whose address the user reviewed.
private final class DaybookNoRedirect: NSObject, URLSessionTaskDelegate, @unchecked Sendable {
    func urlSession(_ session: URLSession, task: URLSessionTask,
                    willPerformHTTPRedirection response: HTTPURLResponse, newRequest request: URLRequest,
                    completionHandler: @escaping (URLRequest?) -> Void) {
        completionHandler(nil)
    }
}

public struct DaybookHomeClient {
    public let origin: URL
    private static let limit = 10 * 1024 * 1024
    private let configuration: URLSessionConfiguration

    public init(address: String) throws {
        try self.init(address: address, configuration: .ephemeral)
    }

    init(address: String, configuration: URLSessionConfiguration) throws {
        let value = address.trimmingCharacters(in: .whitespacesAndNewlines)
        guard let clean = PhoneServer.serveOrigin(value), let url = URL(string: clean) else {
            throw DaybookError("Enter the private HTTPS Tailscale address for your Daybook backup server.")
        }
        origin = url
        configuration.httpCookieStorage = nil
        configuration.urlCache = nil
        configuration.urlCredentialStorage = nil
        self.configuration = configuration
    }

    public func listing() async throws -> DaybookHomeListing {
        try JSONDecoder().decode(DaybookHomeListing.self, from: await request("v1/backups"))
    }

    public func download(install: String, name: String) async throws -> Data {
        guard UUID(uuidString: install) != nil, name.range(of: #"^\d{4}-\d{2}-\d{2}(-\d{6})?$"#, options: .regularExpression) != nil else {
            throw DaybookError("Choose a dated backup from this server.")
        }
        return try await request("v1/backup/" + install.lowercased() + "/" + name)
    }

    public func upload(_ data: Data, install: UUID, login: String) async throws {
        struct Receipt: Decodable { let sha256: String; let bytes: Int; let login: String; let install: String }
        guard data.count <= Self.limit else { throw DaybookError("The backup exceeds the server’s 10 MB limit.") }
        let current = try await listing()
        guard current.accountBoundUploads == true else {
            throw DaybookError("Update the Daybook backup receiver to support account-bound uploads before sending this journal.")
        }
        guard current.login == login, !login.isEmpty, login.utf8.allSatisfy({ (33...126).contains($0) }) else {
            throw DaybookError("Your Tailscale account changed. Check the connection again.")
        }
        let identifier = install.uuidString.lowercased()
        let response = try await request("v1/account-backup", body: data, install: identifier, login: login)
        let receipt = try JSONDecoder().decode(Receipt.self, from: response)
        let checksum = SHA256.hash(data: data).map { String(format: "%02x", $0) }.joined()
        guard receipt.sha256 == checksum, receipt.bytes == data.count, receipt.login == login, receipt.install == identifier else {
            throw DaybookError("The server receipt did not match this backup. Check the server before retrying.")
        }
    }

    private func request(_ path: String, body: Data? = nil, install: String? = nil, login: String? = nil) async throws -> Data {
        var request = URLRequest(url: origin.appendingPathComponent(path))
        request.timeoutInterval = 20
        if let body {
            request.httpMethod = "PUT"
            request.httpBody = body
            request.setValue("application/json", forHTTPHeaderField: "Content-Type")
            request.setValue(install, forHTTPHeaderField: "X-Daybook-Install")
            request.setValue(login, forHTTPHeaderField: "X-Daybook-Expected-Login")
        }
        let session = URLSession(configuration: configuration, delegate: DaybookNoRedirect(), delegateQueue: nil)
        defer { session.invalidateAndCancel() }
        let (bytes, raw) = try await session.bytes(for: request)
        guard let response = raw as? HTTPURLResponse else { throw DaybookError("The backup server did not respond.") }
        switch response.statusCode {
        case 200: break
        case 401, 403: throw DaybookError("Connect to Tailscale and enroll this account on your backup server.")
        case 409: throw DaybookError("This installation is already linked to a different backup account.")
        case 412: throw DaybookError("The backup account changed. Check the connection again before sending your journal.")
        case 422: throw DaybookError("Add a journal entry before making your first backup.")
        default: throw DaybookError("The backup server returned HTTP " + String(response.statusCode) + ".")
        }
        guard response.expectedContentLength <= Self.limit else { throw DaybookError("This backup exceeds 10 MB.") }
        var data = Data()
        for try await byte in bytes {
            guard data.count < Self.limit else { throw DaybookError("This backup exceeds 10 MB.") }
            data.append(byte)
        }
        return data
    }
}
