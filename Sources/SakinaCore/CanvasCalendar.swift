import Foundation

public struct CanvasCourse: Codable, Identifiable, Equatable, Sendable {
    public let id: Int
    public let name: String

    public init(id: Int, name: String) {
        self.id = id
        self.name = name
    }
}

public struct CanvasAssignment: Identifiable, Equatable, Sendable {
    public let id: Int
    public let name: String
    public let dueAt: Date?
    public let url: URL
    public let allDay: Bool

    public init(id: Int, name: String, dueAt: Date?, url: URL, allDay: Bool = false) {
        self.id = id
        self.name = name
        self.dueAt = dueAt
        self.url = url
        self.allDay = allDay
    }
}

public enum CanvasCalendar {
    public enum Problem: LocalizedError {
        case link, read

        public var errorDescription: String? {
            switch self {
            case .link: "Copy the HTTPS link from Calendar Feed in Canvas."
            case .read: "Sakina couldn’t read this Canvas feed. Check your connection or copy the current link from Canvas."
            }
        }
    }

    public struct Snapshot: Sendable {
        public let courses: [CanvasCourse]
        fileprivate let rows: [Int: [CanvasAssignment]]

        public func assignments(for courseID: Int, now: Date = .now) -> [CanvasAssignment] {
            let today = Calendar.current.startOfDay(for: now)
            return Array((rows[courseID] ?? []).lazy.filter { row in
                guard let due = row.dueAt else { return false }
                return due >= (row.allDay ? today : now)
            }.prefix(200))
        }
    }

    private static let limit = 4 * 1024 * 1024

    public static func link(_ raw: String) throws -> URL {
        guard raw.utf8.count <= 2048,
              var parts = URLComponents(string: raw.trimmingCharacters(in: .whitespacesAndNewlines)),
              let host = httpsHost(parts), parts.query == nil, parts.fragment == nil,
              parts.percentEncodedPath.wholeMatch(of: #/\/feeds\/calendars\/user_[A-Za-z0-9_-]{1,200}\.ics/#) != nil
        else { throw Problem.link }
        parts.scheme = "https"
        parts.host = host
        parts.port = nil
        guard let url = parts.url else { throw Problem.link }
        return url
    }

    public static func fetch(_ url: URL) async throws -> Snapshot {
        let session = AIHTTP.session()
        defer { session.invalidateAndCancel() }
        return try await fetch(url) { request in
            try await AIActivity.shared.contact(.canvas) {
                let (bytes, response) = try await session.bytes(for: request)
                let http = try checkedResponse(response, for: request.url)
                return (try await AIHTTP.read(bytes, limit: limit), http)
            }
        }
    }

    static func fetch(_ url: URL, transport: (URLRequest) async throws -> (Data, HTTPURLResponse)) async throws -> Snapshot {
        let url = try link(url.absoluteString)
        var request = URLRequest(url: url, timeoutInterval: 20)
        request.setValue("text/calendar", forHTTPHeaderField: "Accept")
        do {
            try Task.checkCancellation()
            let (data, response) = try await transport(request)
            _ = try checkedResponse(response, for: url)
            try Task.checkCancellation()
            return try parse(data, feed: url)
        } catch {
            try Task.checkCancellation()
            throw Problem.read
        }
    }

    private static func checkedResponse(_ response: URLResponse, for url: URL?) throws -> HTTPURLResponse {
        guard let http = response as? HTTPURLResponse, let url, http.url == url, http.statusCode == 200,
              http.expectedContentLength <= Int64(limit) else { throw Problem.read }
        return http
    }

    private static func httpsHost(_ parts: URLComponents) -> String? {
        guard parts.scheme?.lowercased() == "https", parts.user == nil, parts.password == nil,
              parts.port == nil || parts.port == 443, let host = parts.percentEncodedHost?.lowercased(), host.utf8.count <= 253,
              host.wholeMatch(of: #/(?:[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?\.)+[a-z](?:[a-z0-9-]{0,61}[a-z0-9])?/#) != nil
        else { return nil }
        return host
    }

    private struct Event {
        var fields: [String: Substring] = [:]
        var date: (parameters: Substring, value: Substring)?
        var ambiguous = false
    }

    private static func parse(_ data: Data, feed: URL) throws -> Snapshot {
        guard data.count <= limit, let text = String(data: data, encoding: .utf8), !text.utf8.contains(0),
              let host = feed.host else { throw Problem.read }
        let unfolded = text.replacingOccurrences(of: "\r\n", with: "\n")
            .replacingOccurrences(of: "\n ", with: "").replacingOccurrences(of: "\n\t", with: "")
        let lines = unfolded.split(separator: "\n")
        guard lines.first == "BEGIN:VCALENDAR", lines.last == "END:VCALENDAR" else { throw Problem.read }
        var components: [Substring] = []
        var versionSeen = false
        var event = Event()
        var courses: [Int: CanvasCourse] = [:]
        var assignments: [Int: [Int: (row: CanvasAssignment, override: Bool)]] = [:]
        let dateOnly = dateFormatter("yyyyMMdd", zone: .current)
        let utc = dateFormatter("yyyyMMdd'T'HHmmss", zone: TimeZone(secondsFromGMT: 0)!)
        for line in lines.dropFirst().dropLast() {
            if let component = line.firstMatch(of: #/^BEGIN:([A-Z][A-Z0-9-]*)$/#)?.output.1 {
                guard component != "VCALENDAR", components.count < 8 else { throw Problem.read }
                if components.isEmpty && component == "VEVENT" { event = Event() }
                components.append(component)
            } else if line.hasPrefix("END:") {
                guard let component = components.popLast(), component == line.dropFirst(4) else { throw Problem.read }
                if components.isEmpty, component == "VEVENT",
                   let parsed = assignment(event, host: host, dateOnly: dateOnly, utc: utc) {
                    courses[parsed.course.id] = parsed.course
                    let old = assignments[parsed.course.id]?[parsed.row.id]
                    if old == nil || parsed.override && old?.override == false {
                        assignments[parsed.course.id, default: [:]][parsed.row.id] = (parsed.row, parsed.override)
                    }
                }
            } else if components.isEmpty && line == "VERSION:2.0" {
                versionSeen = true
            } else if components == ["VEVENT"], let colon = line.firstIndex(of: ":") {
                let property = line[..<colon]
                let key = property.prefix { $0 != ";" }
                let value = line[line.index(after: colon)...]
                switch key {
                case "UID", "SUMMARY", "URL", "STATUS":
                    if event.fields.updateValue(value, forKey: String(key)) != nil { event.ambiguous = true }
                case "DTSTART":
                    if event.date != nil { event.ambiguous = true }
                    event.date = (property.dropFirst(key.count), value)
                default: break
                }
            }
        }
        guard components.isEmpty, versionSeen else { throw Problem.read }
        return Snapshot(courses: courses.values.sorted { $0.name == $1.name ? $0.id < $1.id : $0.name.localizedStandardCompare($1.name) == .orderedAscending },
                        rows: assignments.mapValues { values in
                            values.values.map(\.row).sorted { lhs, rhs in
                                let left = lhs.dueAt ?? .distantFuture, right = rhs.dueAt ?? .distantFuture
                                return left == right ? lhs.id < rhs.id : left < right
                            }
                        })
    }

    private static func assignment(_ event: Event, host: String, dateOnly: DateFormatter, utc: DateFormatter)
        -> (course: CanvasCourse, row: CanvasAssignment, override: Bool)? {
        guard !event.ambiguous, event.fields["STATUS"]?.uppercased() != "CANCELLED",
              let uid = event.fields["UID"]?.wholeMatch(of: #/event-(assignment-override|sub-assignment|assignment)-([1-9][0-9]*)/#),
              let itemID = Int(uid.output.2), let date = event.date,
              let rawURL = event.fields["URL"], rawURL.utf8.count <= 2048,
              let source = URLComponents(string: unescape(rawURL)), httpsHost(source) == host,
              source.percentEncodedPath == "/calendar",
              let target = source.percentEncodedFragment?.wholeMatch(of: #/assignment_([1-9][0-9]*)/#),
              let assignmentID = Int(target.output.1), uid.output.1 != "assignment" || itemID == assignmentID,
              let queries = source.queryItems, queries.count == 3,
              let context = queries.first(where: { $0.name == "include_contexts" })?.value?.wholeMatch(of: #/course_([1-9][0-9]*)/#),
              let courseID = Int(context.output.1),
              queries.contains(where: { $0.name == "month" && $0.value?.wholeMatch(of: #/(0[1-9]|1[0-2])/#) != nil }),
              queries.contains(where: { $0.name == "year" && $0.value?.wholeMatch(of: #/[0-9]{4}/#) != nil }),
              let url = URL(string: "https://\(host)/courses/\(courseID)/assignments/\(assignmentID)"),
              let summary = event.fields["SUMMARY"].map(unescape), summary.hasSuffix("]"),
              let split = summary.range(of: " [", options: .backwards),
              let title = label(summary[..<split.lowerBound]),
              let course = label(summary[split.upperBound...].dropLast()) else { return nil }

        let allDay = date.parameters == ";VALUE=DATE"
        let stamp = String(date.value.hasSuffix("Z") ? date.value.dropLast() : date.value)
        let formatter = allDay ? dateOnly : utc
        guard allDay ? (date.value.count == 8) : (date.parameters == ";TZID=UTC" || date.value.hasSuffix("Z")),
              let due = formatter.date(from: stamp), formatter.string(from: due) == stamp else { return nil }
        let id = uid.output.1 == "sub-assignment" ? itemID : assignmentID
        return (CanvasCourse(id: courseID, name: course), CanvasAssignment(id: id, name: title, dueAt: due, url: url, allDay: allDay),
                uid.output.1 == "assignment-override")
    }

    private static func dateFormatter(_ format: String, zone: TimeZone) -> DateFormatter {
        let formatter = DateFormatter()
        formatter.locale = Locale(identifier: "en_US_POSIX")
        formatter.calendar = Calendar(identifier: .gregorian)
        formatter.timeZone = zone
        formatter.dateFormat = format
        return formatter
    }

    private static func label(_ raw: Substring) -> String? {
        let value = raw.split(whereSeparator: \.isWhitespace).joined(separator: " ")
        guard !value.isEmpty, value.utf8.count <= 500,
              !value.unicodeScalars.contains(where: CharacterSet.controlCharacters.contains) else { return nil }
        return value
    }

    private static func unescape(_ raw: Substring) -> String {
        String(raw).replacing(#/\\([,;\\nN])/#) { match in
            match.output.1 == "n" || match.output.1 == "N" ? " " : String(match.output.1)
        }
    }
}
