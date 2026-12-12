import Foundation

public enum NewsTopic: String, CaseIterable, Identifiable, Sendable {
    case world = "World & Civic Life"
    case technology = "Technology"
    case science = "Science & Climate"
    case work = "School, Work & Money"

    public var id: String { rawValue }
}

public struct NewsSource: Identifiable, Sendable {
    public let id: String
    public let name: String
    public let detail: String
    public let topic: NewsTopic
    public let feedURL: URL

    private init(_ id: String, _ name: String, _ detail: String, _ topic: NewsTopic, _ url: String) {
        self.id = id
        self.name = name
        self.detail = detail
        self.topic = topic
        self.feedURL = URL(string: url)!
    }

    public static let catalog: [Self] = [
        .init("bbc-world", "BBC News", "International reporting", .world, "https://feeds.bbci.co.uk/news/world/rss.xml"),
        .init("le-monde", "Le Monde in English", "World news from a European newsroom", .world, "https://www.lemonde.fr/en/international/rss_full.xml"),
        .init("ars-technica", "Ars Technica", "Reporting on technology and policy", .technology, "https://feeds.arstechnica.com/arstechnica/index/"),
        .init("hacker-news", "Hacker News", "Stories shared by the developer community", .technology, "https://news.ycombinator.com/rss"),
        .init("techmeme", "Techmeme", "Technology coverage selected by editors", .technology, "https://www.techmeme.com/feed.xml"),
        .init("nasa", "NASA News", "Earth, space and missions", .science, "https://www.nasa.gov/news-release/feed/"),
        .init("science-daily", "ScienceDaily", "Research on the Earth and climate", .science, "https://www.sciencedaily.com/rss/earth_climate.xml"),
        .init("hechinger", "The Hechinger Report", "Independent reporting on education", .work, "https://hechingerreport.org/feed/"),
        .init("bls", "U.S. Bureau of Labor Statistics", "Jobs, wages and prices", .work, "https://www.bls.gov/feed/bls_latest.rss")
    ]
}

public struct NewsHeadline: Codable, Equatable, Sendable {
    public let title: String
    public let url: URL
    public let description: String
}

public enum NewsReader {
    static let byteLimit = 2_000_000
    private static let itemLimit = 8

    private enum FeedError: Error { case invalid }

    public static func fetch(_ source: NewsSource) async throws -> [NewsHeadline] {
        try await AIActivity.shared.contact(.headlines, newsSource: source) { try await read(source) }
    }

    private static func read(_ source: NewsSource) async throws -> [NewsHeadline] {
        let configuration = URLSessionConfiguration.ephemeral
        configuration.timeoutIntervalForRequest = 12
        configuration.timeoutIntervalForResource = 20
        configuration.httpCookieStorage = nil
        configuration.urlCredentialStorage = nil
        let session = URLSession(configuration: configuration, delegate: FeedRedirects(), delegateQueue: nil)
        defer { session.invalidateAndCancel() }
        var request = URLRequest(url: source.feedURL)
        request.setValue("Sakina/1.0 RSS Reader", forHTTPHeaderField: "User-Agent")
        request.setValue("application/rss+xml, application/atom+xml, application/xml, text/xml, */*", forHTTPHeaderField: "Accept")
        let (bytes, response) = try await session.bytes(for: request)
        guard let http = response as? HTTPURLResponse, http.statusCode == 200,
              response.expectedContentLength <= byteLimit else { throw FeedError.invalid }
        var data = Data()
        for try await byte in bytes {
            guard data.count < byteLimit else { throw FeedError.invalid }
            data.append(byte)
        }
        return try parse(data)
    }

    static func parse(_ data: Data) throws -> [NewsHeadline] {
        guard data.count <= byteLimit, let xml = String(data: data, encoding: .utf8),
              !hasDocumentType(xml), !xml.utf8.contains(0) else { throw FeedError.invalid }
        let delegate = FeedParser()
        let parser = XMLParser(data: data)
        parser.shouldProcessNamespaces = true
        parser.externalEntityResolvingPolicy = .never
        parser.delegate = delegate
        let complete = parser.parse()
        guard delegate.validRoot, complete || delegate.entries.count == itemLimit else { throw FeedError.invalid }
        return delegate.entries
    }

    private static func hasDocumentType(_ xml: String) -> Bool {
        var prologue = xml.drop { $0.isWhitespace || $0 == "\u{FEFF}" }
        while prologue.hasPrefix("<?") || prologue.hasPrefix("<!--") {
            let delimiter = prologue.hasPrefix("<?") ? "?>" : "-->"
            guard let end = prologue.range(of: delimiter) else { return true }
            prologue = prologue[end.upperBound...].drop(while: \.isWhitespace)
        }
        return prologue.hasPrefix("<!DOCTYPE")
    }

    public static func brief(from entries: [String: [NewsHeadline]]) -> [(source: NewsSource, headline: NewsHeadline)] {
        let sourcesByTopic = NewsTopic.allCases.map { topic in
            NewsSource.catalog.filter { $0.topic == topic && entries[$0.id]?.isEmpty == false }
        }
        let sources = (0..<NewsSource.catalog.count).flatMap { index in
            sourcesByTopic.compactMap { $0.indices.contains(index) ? $0[index] : nil }
        }
        var urls: Set<URL> = []
        var titles: Set<String> = []
        var result: [(NewsSource, NewsHeadline)] = []
        for index in 0..<itemLimit {
            for source in sources {
                guard let items = entries[source.id], items.indices.contains(index) else { continue }
                let item = items[index]
                let title = item.title.lowercased()
                guard !urls.contains(item.url), !titles.contains(title) else { continue }
                urls.insert(item.url)
                titles.insert(title)
                let repeatsHeadline = ["techmeme", "hacker-news"].contains(source.id)
                let headline = repeatsHeadline ? NewsHeadline(title: item.title, url: item.url, description: "") : item
                result.append((source, headline))
                if result.count == itemLimit { return result }
            }
        }
        return result
    }

    private final class FeedRedirects: NSObject, URLSessionTaskDelegate {
        func urlSession(_ session: URLSession, task: URLSessionTask, willPerformHTTPRedirection response: HTTPURLResponse,
                        newRequest request: URLRequest, completionHandler: @escaping @Sendable (URLRequest?) -> Void) {
            guard let url = request.url, url.scheme == "https", url.host == task.originalRequest?.url?.host else {
                completionHandler(nil)
                return
            }
            completionHandler(request)
        }
    }

    private final class FeedParser: NSObject, XMLParserDelegate {
        private struct Entry {
            var title = ""
            var link = ""
            var description = ""
        }

        var validRoot = false
        var entries: [NewsHeadline] = []
        private var path: [String] = []
        private var entry: Entry?
        private var entryDepth = 0

        func parser(_ parser: XMLParser, didStartElement name: String, namespaceURI: String?,
                    qualifiedName: String?, attributes: [String: String]) {
            path.append(name)
            if path.count == 1 { validRoot = ["rss", "feed", "RDF"].contains(name) }
            if path == ["rss", "channel", "item"] || path == ["feed", "entry"] || path == ["RDF", "item"] {
                entry = Entry()
                entryDepth = path.count
            }
            if entry != nil, path.count == entryDepth + 1, name == "link",
               attributes["rel"] == nil || attributes["rel"] == "alternate", let href = attributes["href"] {
                entry?.link = href
            }
        }

        func parser(_ parser: XMLParser, foundCharacters value: String) { append(value) }

        func parser(_ parser: XMLParser, foundCDATA data: Data) {
            if let value = String(data: data, encoding: .utf8) { append(value) }
        }

        private func append(_ value: String) {
            guard entry != nil, path.indices.contains(entryDepth) else { return }
            switch path[entryDepth] {
            case "title": if let current = entry?.title, current.utf8.count < 1_000 { entry?.title += value }
            case "description", "summary": if let current = entry?.description, current.utf8.count < 2_000 { entry?.description += value }
            case "link": if let current = entry?.link, current.utf8.count < 2_000 { entry?.link += value }
            default: break
            }
        }

        func parser(_ parser: XMLParser, didEndElement name: String, namespaceURI: String?, qualifiedName: String?) {
            if let entry, path.count == entryDepth {
                self.entry = nil
                let title = plainText(entry.title, limit: 240)
                let link = entry.link.trimmingCharacters(in: .whitespacesAndNewlines)
                if !title.isEmpty, link.utf8.count <= 2_000, let url = URL(string: link),
                   url.scheme == "https", url.host?.isEmpty == false, url.user == nil, url.password == nil {
                    let summary = plainText(entry.description, limit: 170)
                    let detail = summary == title || summary == "Comments" ? "" : summary
                    entries.append(.init(title: title, url: url, description: detail))
                }
                if entries.count == itemLimit { parser.abortParsing() }
            }
            path.removeLast()
        }

        private func plainText(_ value: String, limit: Int) -> String {
            // Feed HTML is text. Importing it into a web view can load remote resources.
            var text = String(value.prefix(4_000))
            for _ in 0..<2 where text.contains("&") {
                text = text.replacing(Self.entity) { match in
                    let name = String(match.1)
                    if let known = Self.entities[name] { return known }
                    let hex = name.hasPrefix("#x") || name.hasPrefix("#X")
                    if name.hasPrefix("#"), let code = UInt32(name.dropFirst(hex ? 2 : 1), radix: hex ? 16 : 10),
                       code >= 32, let scalar = Unicode.Scalar(code) { return String(scalar) }
                    return String(match.0)
                }
            }
            text = text.replacingOccurrences(of: "<(?:/?[A-Za-z]|!DOCTYPE)[^>]*>", with: " ", options: .regularExpression)
            text = text.split(whereSeparator: \.isWhitespace).joined(separator: " ")
            return text.count <= limit ? text : String(text.prefix(limit - 1)) + "…"
        }

        private static let entity = #/&([a-zA-Z]+|#[0-9]+|#[xX][a-fA-F0-9]+);/#
        private static let entities = ["nbsp": " ", "amp": "&", "quot": "\"", "apos": "'", "lt": "<", "gt": ">",
                                       "mdash": "—", "ndash": "–", "hellip": "…", "lsquo": "‘", "rsquo": "’",
                                       "ldquo": "“", "rdquo": "”", "bull": "•", "middot": "·"]

    }
}
