import CFNetwork
import Foundation

struct PhoneRequest {
    let method: String
    let path: String
    let headers: [String: String]
    let body: Data

    static let headerLimit = 16 * 1024
    static let bodyLimit = 8 * 1024
    private static let delimiter = Data("\r\n\r\n".utf8)

    /// One bounded, content-length-framed request per connection. Serve supplies plain HTTP/1.1.
    static func parse(_ data: Data) throws -> Self? {
        guard let end = data.range(of: delimiter)?.upperBound else {
            guard data.count < headerLimit else { throw PhoneHTTPError.badRequest }
            return nil
        }
        guard end <= headerLimit, let head = String(data: data[..<end], encoding: .utf8) else {
            throw PhoneHTTPError.badRequest
        }
        let lines = head.components(separatedBy: "\r\n")
        guard lines.allSatisfy({ line in line.utf8.allSatisfy { $0 == 9 || ($0 >= 32 && $0 != 127) } }) else {
            throw PhoneHTTPError.badRequest
        }
        let start = lines[0].split(separator: " ", omittingEmptySubsequences: false)
        guard start.count == 3, start[1].first == "/", start[2] == "HTTP/1.1" else {
            throw PhoneHTTPError.badRequest
        }
        // CFHTTPMessage combines repeated fields. Reject ambiguity before it normalizes them.
        var names: Set<String> = []
        for line in lines.dropFirst().dropLast(2) {
            guard let colon = line.firstIndex(of: ":") else { throw PhoneHTTPError.badRequest }
            let name = line[..<colon].lowercased()
            guard !name.isEmpty, name.utf8.allSatisfy({ (97...122).contains($0) || (48...57).contains($0) || $0 == 45 }),
                  names.insert(name).inserted else { throw PhoneHTTPError.badRequest }
        }
        let message = CFHTTPMessageCreateEmpty(nil, true).takeRetainedValue()
        let parsed = data.withUnsafeBytes { raw in
            CFHTTPMessageAppendBytes(message, raw.bindMemory(to: UInt8.self).baseAddress!, end)
        }
        guard parsed, CFHTTPMessageIsHeaderComplete(message),
              let fields = CFHTTPMessageCopyAllHeaderFields(message)?.takeRetainedValue() as? [String: String],
              let method = CFHTTPMessageCopyRequestMethod(message)?.takeRetainedValue() as String? else {
            throw PhoneHTTPError.badRequest
        }
        let headers = Dictionary(uniqueKeysWithValues: fields.map { ($0.key.lowercased(), $0.value) })
        let length = headers["content-length"] ?? "0"
        guard !length.isEmpty, length.utf8.allSatisfy({ (48...57).contains($0) }),
              let count = Int(length), count <= bodyLimit, headers["transfer-encoding"] == nil,
              data.count <= end + count else { throw PhoneHTTPError.badRequest }
        guard data.count == end + count else { return nil }
        return Self(method: method, path: String(start[1]), headers: headers, body: Data(data[end...]))
    }
}

enum PhoneHTTPError: Error { case badRequest }

struct PhoneResponse {
    var status = "200 OK"
    var type = "text/plain; charset=utf-8"
    var body = Data()
    var cookie: String?
    var nonce: String?

    init(_ status: String, _ text: String) {
        self.status = status
        body = Data(text.utf8)
    }

    init(type: String, body: Data) {
        self.type = type
        self.body = body
    }

    var data: Data {
        let policy = nonce.map { "script-src 'nonce-\($0)'; style-src 'nonce-\($0)'; connect-src 'self'; " } ?? ""
        var headers = ["HTTP/1.1 \(status)", "Content-Type: \(type)", "Content-Length: \(body.count)",
                       "Cache-Control: no-store", "Connection: close", "X-Content-Type-Options: nosniff",
                       "Referrer-Policy: no-referrer", "X-Frame-Options: DENY",
                       "Content-Security-Policy: default-src 'none'; \(policy)base-uri 'none'; frame-ancestors 'none'; form-action 'none'"]
        if let cookie { headers.append("Set-Cookie: \(cookie)") }
        return Data((headers.joined(separator: "\r\n") + "\r\n\r\n").utf8) + body
    }
}
