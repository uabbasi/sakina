import Darwin
import Foundation
import os

struct VaultAccess: Sendable {
    private let active = OSAllocatedUnfairLock(initialState: true)

    @discardableResult
    func revoke() -> Bool {
        active.withLock { value in
            let previous = value
            value = false
            return previous
        }
    }

    func check() throws { try whileActive {} }

    // Revocation and the final rename are ordered by the same lock.
    func whileActive(_ operation: () throws -> Void) throws {
        try active.withLock { value in
            guard value else { throw WorkspaceError.vaultRequired }
            try Task.checkCancellation()
            try operation()
        }
    }
}

struct VaultFiles: Sendable {
    let root: URL
    private let access: VaultAccess

    init(root: URL, access: VaultAccess = VaultAccess()) {
        self.root = root
        self.access = access
    }

    private static let note = "Sakina Tasks.md"
    private static let noteLimit = 4 * 1024 * 1024
    private static let coachNotePrefix = "Sakina Coach - "
    private static let coachNoteLimit = 256 * 1024
    private static let directoryFlags = O_RDONLY | O_DIRECTORY | O_NOFOLLOW | O_CLOEXEC
    private static let skippedDirectories: Set<String> = ["node_modules", "vendor", "build", "dist", "deriveddata", "__pycache__", "generated", "ai", "wiki"]
    private static let auxiliaryDirectories: Set<String> = ["archive", "archives", "trash", "cache", "templates", "private"]

    private func withRoot<T>(_ body: (Int32) throws -> T) throws -> T {
        try access.check()
        guard root.isFileURL else { throw WorkspaceError.unsafeFile }
        let directory = open(root.path, Self.directoryFlags)
        guard directory >= 0 else { throw WorkspaceError.unsafeFile }
        defer { close(directory) }
        let result = try body(directory)
        try access.check()
        return result
    }

    // Vault callers pass a directory descriptor. Explicit file selections pass an absolute path.
    static func read(_ name: String, in directory: Int32, limit: Int) throws -> Data? {
        let fd = openat(directory, name, O_RDONLY | O_NONBLOCK | O_CLOEXEC | O_NOFOLLOW)
        guard fd >= 0 else {
            if errno == ENOENT { return nil }
            throw WorkspaceError.unsafeFile
        }
        let handle = FileHandle(fileDescriptor: fd, closeOnDealloc: false)
        defer { close(fd) }
        var info = stat()
        guard fstat(fd, &info) == 0, info.st_mode & S_IFMT == S_IFREG,
              info.st_nlink == 1, info.st_size <= limit else { throw WorkspaceError.unsafeFile }
        let bytes = try handle.read(upToCount: Int(info.st_size) + 1) ?? Data()
        guard bytes.count == info.st_size else { throw WorkspaceError.conflict }
        return bytes
    }

    func tasks() throws -> [VaultTask] {
        try withRoot {
            let data = try Self.read(Self.note, in: $0, limit: Self.noteLimit)
            return try TaskNote(data).rows.map(\.task)
        }
    }

    func capture(id: UUID, title rawTitle: String) throws {
        let title = rawTitle.trimmingCharacters(in: .whitespaces)
        guard !title.isEmpty, title.count <= 300, title.utf8.count <= 4096,
              !rawTitle.unicodeScalars.contains(where: { $0.value < 32 || $0.value == 127 || CharacterSet.newlines.contains($0) }),
              !title.localizedCaseInsensitiveContains("<!-- sakina-task:") else { throw WorkspaceError.invalidTitle }
        try edit { note in
            if note.rows.contains(where: { $0.task.id == id }) { return nil }
            guard !note.openFence else { throw WorkspaceError.conflict }
            let newline = note.text.first(where: \.isNewline).map(String.init) ?? "\n"
            var text = note.text
            if let last = text.last, !last.isNewline { text += newline }
            text += "- [ ] " + title + " <!-- sakina-task:" + id.uuidString + " -->" + newline
            return text
        }
    }

    func complete(id: UUID, completed: Bool) throws {
        try edit { note in
            guard let row = note.rows.first(where: { $0.task.id == id }) else { throw WorkspaceError.missing }
            guard row.task.completed != completed else { return nil }
            var text = note.text
            text.replaceSubrange(row.checkbox, with: completed ? "x" : " ")
            return text
        }
    }

    private func edit(_ transform: (TaskNote) throws -> String?) throws {
        try edit(Self.note, limit: Self.noteLimit) { old in
            try transform(TaskNote(old)).map { Data($0.utf8) }
        }
    }

    private static func coachNote(_ id: String) throws -> String {
        guard id.utf8.count <= 112,
              id.range(of: #"\A[a-z][a-z0-9-]*(?:\.[a-z0-9][a-z0-9-]*)*\z"#, options: .regularExpression) != nil
        else { throw WorkspaceError.unsafeFile }
        return coachNotePrefix + id + ".md"
    }

    func coachMemory(_ id: String) throws -> String {
        let name = try Self.coachNote(id)
        return try withRoot { directory in
            guard let data = try Self.read(name, in: directory, limit: Self.coachNoteLimit) else { return "" }
            guard let text = String(data: data, encoding: .utf8) else { throw WorkspaceError.unsafeFile }
            return text
        }
    }

    func coachMemoryURL(_ id: String) throws -> URL? {
        let name = try Self.coachNote(id)
        return try withRoot { directory in
            guard try Self.read(name, in: directory, limit: Self.coachNoteLimit) != nil else { return nil }
            return root.appendingPathComponent(name)
        }
    }

    func saveCoachMemory(_ text: String, coachID: String) throws {
        let name = try Self.coachNote(coachID)
        let entry = text.trimmingCharacters(in: .newlines)
        guard entry.utf8.count <= 16 * 1024, !entry.contains("\0"),
              !entry.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty else { throw WorkspaceError.unsafeFile }
        let lines = entry.split(omittingEmptySubsequences: false, whereSeparator: \.isNewline)
        let normalizedEntry = "\n\n" + lines.joined(separator: "\n") + "\n\n"
        try edit(name, limit: Self.coachNoteLimit) { old in
            let bytes = old ?? Data("# \(Self.coachNotePrefix)\(coachID)\n".utf8)
            guard let existing = String(data: bytes, encoding: .utf8) else { throw WorkspaceError.unsafeFile }
            let normalizedExisting = "\n\n" + existing.split(omittingEmptySubsequences: false, whereSeparator: \.isNewline)
                .joined(separator: "\n") + "\n\n"
            guard normalizedExisting.range(of: normalizedEntry, options: .literal) == nil else { return nil }
            let newline = existing.first(where: \.isNewline).map(String.init) ?? "\n"
            var separator = ""
            if !existing.isEmpty, !existing.hasSuffix(newline + newline) {
                separator = existing.hasSuffix(newline) ? newline : newline + newline
            }
            return bytes + Data((separator + lines.joined(separator: newline) + newline).utf8)
        }
    }

    private func edit(_ name: String, limit: Int, _ transform: (Data?) throws -> Data?) throws {
        try withRoot { directory in
            var result: Result<Void, Error>?
            var error: NSError?
            let url = root.appendingPathComponent(name)
            NSFileCoordinator().coordinate(writingItemAt: url, options: .forReplacing, error: &error) { _ in
                result = Result {
                    try access.check()
                    let old = try Self.read(name, in: directory, limit: limit)
                    guard let bytes = try transform(old) else { return }
                    guard bytes.count <= limit else { throw WorkspaceError.unsafeFile }
                    let temp = ".sakina-" + UUID().uuidString
                    let fd = openat(directory, temp, O_CREAT | O_EXCL | O_WRONLY | O_CLOEXEC, 0o600)
                    guard fd >= 0 else { throw WorkspaceError.unsafeFile }
                    defer { close(fd); unlinkat(directory, temp, 0) }
                    if old != nil {
                        // Keep Finder tags, permissions and ACLs when replacing the note.
                        let source = openat(directory, name, O_RDWR | O_NOFOLLOW | O_NONBLOCK | O_CLOEXEC)
                        guard source >= 0 else { throw WorkspaceError.conflict }
                        defer { close(source) }
                        guard fcopyfile(source, fd, nil, copyfile_flags_t(COPYFILE_METADATA)) == 0
                        else { throw WorkspaceError.unsafeFile }
                    }
                    try FileHandle(fileDescriptor: fd, closeOnDealloc: false).write(contentsOf: bytes)
                    guard try Self.read(name, in: directory, limit: limit) == old else { throw WorkspaceError.conflict }
                    let flags = old == nil ? UInt32(RENAME_EXCL) : 0
                    try access.whileActive {
                        guard renameatx_np(directory, temp, directory, name, flags) == 0 else { throw WorkspaceError.conflict }
                    }
                }
            }
            if let error { throw error }
            guard let result else { throw WorkspaceError.conflict }
            try result.get()
        }
    }

    private func visitMarkdown(skipping additional: Set<String> = [],
                               _ inspect: (Int32, String, URL, stat) -> Bool) throws {
        let skipped = Self.skippedDirectories.union(additional)
        var remainingEntries = 8192
        func visit(_ directory: Int32, at url: URL, depth: Int) throws -> Bool {
            let duplicate = dup(directory)
            guard duplicate >= 0 else { throw WorkspaceError.unsafeFile }
            guard let stream = fdopendir(duplicate) else {
                close(duplicate)
                throw WorkspaceError.unsafeFile
            }
            defer { closedir(stream) }
            var names: [String] = []
            while remainingEntries > 0, let entry = readdir(stream) {
                try access.check()
                remainingEntries -= 1
                let name = withUnsafePointer(to: &entry.pointee.d_name) {
                    $0.withMemoryRebound(to: CChar.self, capacity: Int(MAXPATHLEN)) { String(validatingCString: $0) }
                }
                if let name, !name.hasPrefix(".") { names.append(name) }
            }
            for name in names.sorted() {
                try access.check()
                let child = url.appendingPathComponent(name)
                var info = stat()
                guard fstatat(directory, name, &info, AT_SYMLINK_NOFOLLOW) == 0, info.st_flags & UInt32(UF_HIDDEN) == 0 else { continue }
                if info.st_mode & S_IFMT == S_IFDIR {
                    guard depth < 16, remainingEntries > 0, !skipped.contains(name.lowercased()),
                          !["app", "bundle", "photoslibrary"].contains(child.pathExtension.lowercased())
                    else { continue }
                    let fd = openat(directory, name, Self.directoryFlags)
                    guard fd >= 0 else { continue }
                    defer { close(fd) }
                    if try !visit(fd, at: child, depth: depth + 1) { return false }
                } else if info.st_mode & S_IFMT == S_IFREG, info.st_nlink == 1, child.pathExtension.lowercased() == "md",
                          !name.lowercased().hasPrefix(Self.coachNotePrefix.lowercased()),
                          !inspect(directory, name, child, info) {
                    return false
                }
            }
            return true
        }
        _ = try withRoot { try visit($0, at: root, depth: 0) }
    }

    private func relativePath(to url: URL) -> [String]? {
        let base = root.standardizedFileURL.pathComponents
        let parts = url.standardizedFileURL.pathComponents
        guard url.isFileURL, parts.starts(with: base), parts.count > base.count else { return nil }
        return Array(parts.dropFirst(base.count))
    }

    private func withNote<T>(_ parts: [String], _ body: (Int32, String, stat) throws -> T) throws -> T? {
        guard !parts.isEmpty, parts.count <= 17,
              parts.allSatisfy({ !$0.isEmpty && !$0.hasPrefix(".") && !$0.contains("/") && !$0.contains("\0") }),
              let name = parts.last, name.lowercased().hasSuffix(".md") else { return nil }
        func openNote(in directory: Int32, parents: ArraySlice<String>) throws -> T? {
            try access.check()
            let component = parents.first ?? name
            var info = stat()
            guard fstatat(directory, component, &info, AT_SYMLINK_NOFOLLOW) == 0,
                  info.st_flags & UInt32(UF_HIDDEN) == 0 else { return nil }
            if parents.isEmpty {
                guard info.st_mode & S_IFMT == S_IFREG, info.st_nlink == 1 else { return nil }
                return try body(directory, name, info)
            }
            let fd = openat(directory, component, Self.directoryFlags)
            guard fd >= 0 else { return nil }
            defer { close(fd) }
            return try openNote(in: fd, parents: parents.dropFirst())
        }
        return try withRoot { try openNote(in: $0, parents: parts.dropLast()) }
    }

    func isOpenableNote(_ url: URL) throws -> Bool {
        guard let parts = relativePath(to: url) else { return false }
        return try withNote(parts) { _, _, _ in true } ?? false
    }

    func readNote(_ url: URL) throws -> String {
        guard let parts = relativePath(to: url),
              let bytes = try withNote(parts, { directory, name, _ in
                  try Self.read(name, in: directory, limit: Self.noteLimit)
              }) ?? nil, let text = String(data: bytes, encoding: .utf8) else {
            throw WorkspaceError.unsafeFile
        }
        return text
    }

    func createNote(title: String, body: String) throws {
        let name = try VaultSetupFiles.folderName(title) + ".md"
        let reserved = name.lowercased()
        guard !reserved.hasPrefix("sakina coach - "), reserved != Self.note.lowercased(),
              name.utf8.count <= NAME_MAX else { throw WorkspaceError.unsafeFile }
        let bytes = Data(("# " + String(name.dropLast(3)) + "\n\n" + body + "\n").utf8)
        try edit(name, limit: Self.noteLimit) { old in
            guard old == nil else { throw CocoaError(.fileWriteFileExists) }
            return bytes
        }
    }

    func recentNotes() throws -> [RecentVaultNote] {
        var notes: [RecentVaultNote] = []
        try visitMarkdown(skipping: Self.auxiliaryDirectories) { _, name, url, info in
            if name != Self.note, name != "Welcome to Sakina.md" {
                let modified = Date(timeIntervalSince1970: Double(info.st_mtimespec.tv_sec) + Double(info.st_mtimespec.tv_nsec) / 1_000_000_000)
                notes.append(RecentVaultNote(url: url, modified: modified))
            }
            return true
        }
        return Array(notes.sorted {
            $0.modified == $1.modified ? $0.url.path < $1.url.path : $0.modified > $1.modified
        }.prefix(4))
    }

    func quoteCollection(selection: VaultQuotePointer?) throws -> [VaultQuote] {
        func quotes(in parts: [String]) throws -> [VaultQuote] {
            guard let name = parts.last, VaultQuoteNote.names.contains(name.lowercased()),
                  parts.dropLast().allSatisfy({ !Self.skippedDirectories.contains($0.lowercased()) && !Self.auxiliaryDirectories.contains($0.lowercased()) })
            else { return [] }
            let parsed = try withNote(parts) { directory, name, _ -> [VaultQuote] in
                guard let data = try? Self.read(name, in: directory, limit: VaultQuoteNote.byteLimit),
                      let content = String(data: data, encoding: .utf8) else { return [] }
                let source = parts.reduce(root) { $0.appendingPathComponent($1) }
                return VaultQuoteNote.quotes(in: content, source: source, relativePath: parts)
            }
            return parsed ?? []
        }

        if let selection {
            let pinned = try quotes(in: selection.source)
            if pinned.contains(where: { $0.pointer == selection }) { return pinned }
        }

        var sources: [(rank: Int, url: URL)] = []
        try visitMarkdown(skipping: Self.auxiliaryDirectories) { _, name, url, info in
            if info.st_size <= VaultQuoteNote.byteLimit, let rank = VaultQuoteNote.names.firstIndex(of: name.lowercased()) {
                sources.append((rank, url))
            }
            return true
        }
        for candidate in sources.sorted(by: {
            if $0.rank != $1.rank { return $0.rank < $1.rank }
            if $0.url.pathComponents.count != $1.url.pathComponents.count {
                return $0.url.pathComponents.count < $1.url.pathComponents.count
            }
            return $0.url.path < $1.url.path
        }).prefix(12) {
            guard let relative = relativePath(to: candidate.url) else { continue }
            let candidates = try quotes(in: relative)
            if !candidates.isEmpty { return candidates }
        }
        return []
    }

    func dailyQuote(day: Int, selection: VaultQuotePointer? = nil) throws -> VaultQuote? {
        let collection = try quoteCollection(selection: selection)
        guard case .collection(let quote) = DailyQuote.select(day: day, presetCount: 0, collection: collection,
                                                               selection: selection.map(DailyQuote.Pointer.collection))
        else { return nil }
        return quote
    }

    func prepPassages(for eventTitle: String) throws -> [Passage] {
        try access.check()
        guard eventTitle.utf8.count <= 1024 else { return [] }
        let words = SearchTerms(eventTitle).words.filter { $0.count > 1 && $0.contains(where: \.isLetter) }
        let routine = Set("daily weekly monthly quarterly annual recurring monday tuesday wednesday thursday friday saturday sunday".split(separator: " ").map(String.init))
        let context = Set("meeting meetings project team sync catch up check in standup one on ones review progress status planning session discussion call coffee lunch chat workshop agenda update checkin".split(separator: " ").map(String.init))
        let topics = words.subtracting(routine).subtracting(context)
        guard !topics.isEmpty else { return [] }
        // A lone name or a routine event title is insufficient evidence to surface a private note.
        let required = topics.count >= 2 ? topics : words.subtracting(routine)
        guard required.count >= 2 else { return [] }
        return try search(required.sorted().joined(separator: " "), prepWords: required)
    }

    func search(_ rawQuery: String, prepWords: Set<String>? = nil) throws -> [Passage] {
        try access.check()
        let query = rawQuery.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !query.isEmpty, query.utf8.count <= 1024 else { return [] }
        var remainingBytes = 16 * 1024 * 1024
        let terms = SearchTerms(query)
        guard !terms.words.isEmpty else { return [] }
        var hits: [(score: SearchScore, passage: Passage, modified: Int)] = []
        func inspect(_ directory: Int32, _ name: String, _ url: URL, _ info: stat) {
            guard let data = try? Self.read(name, in: directory, limit: min(512 * 1024, remainingBytes)) else { return }
            remainingBytes -= data.count
            if let content = String(data: data, encoding: .utf8),
               let hit = Self.passage(in: content, url: url, query: query, terms: terms, prepWords: prepWords) {
                hits.append((hit.score, hit.passage, info.st_mtimespec.tv_sec))
            }
        }
        // Read strong title matches before other files can exhaust the vault's byte budget.
        var otherNotes: [URL] = []
        try visitMarkdown(skipping: prepWords == nil ? [] : Self.auxiliaryDirectories) { directory, name, url, info in
            guard info.st_size <= 512 * 1024 else { return true }
            if prepWords != nil, name == Self.note || name == "Welcome to Sakina.md" || VaultQuoteNote.names.contains(name.lowercased()) {
                return true
            }
            if terms.matches(name.dropLast(3)).count >= terms.minimumCoverage {
                inspect(directory, name, url, info)
            } else { otherNotes.append(url) }
            return remainingBytes > 0
        }
        for url in otherNotes {
            guard remainingBytes > 0 else { break }
            if let path = relativePath(to: url) {
                _ = try withNote(path) { directory, name, info in inspect(directory, name, url, info) }
            }
        }
        return hits.sorted {
            if $0.score != $1.score { return $0.score > $1.score }
            if prepWords != nil, $0.modified != $1.modified { return $0.modified > $1.modified }
            return $0.passage.url.path < $1.passage.url.path
        }.prefix(prepWords == nil ? 10 : 2).map(\.passage)
    }

    private typealias SearchScore = (coverage: Int, exactWords: Int, titleMatches: Int, exact: Int)

    private static func searchWords(_ text: some StringProtocol) -> [String] {
        text.folding(options: [.caseInsensitive, .diacriticInsensitive], locale: nil)
            .split { !$0.isLetter && !$0.isNumber }.map(String.init)
    }

    private struct SearchTerms {
        let words: Set<String>
        let prefixes: Set<String>
        let minimumCoverage: Int

        init(_ query: String) {
            let framing = Set("a about an and are at be by can could did do does for from has have how i in is it me my of on or please say should some tell that the their there these this those to was were what when where which who why will with would you".split(separator: " ").map(String.init))
            let expanded = query.replacingOccurrences(of: #"(?i)(?<=[a-z])['’](?:s|d|ll|m|re|ve)\b"#,
                                                     with: "", options: .regularExpression)
            let terms = searchWords(expanded).filter { !framing.contains($0) }
            let aboutNotes = ["article", "articles", "note", "notes", "recommend", "recommends"]
            let topics = terms.filter { !aboutNotes.contains($0) }
            let tokens = topics.isEmpty ? terms : topics
            let subjects = tokens.filter { !["cool", "interesting", "useful"].contains($0) }
            words = Set((subjects.count >= 2 ? subjects : tokens).prefix(12))
            minimumCoverage = (2 * words.count + 2) / 3  // Two subject words must both match.
            prefixes = Set(words.map { Self.allowsTypo($0) ? String($0.prefix(3)) : $0 })
        }

        private static func allowsTypo(_ word: String) -> Bool {
            (6...32).contains(word.utf8.count) && word.utf8.allSatisfy { (97...122).contains($0) }
        }

        func matches(_ text: Substring) -> Set<String> {
            var matched: Set<String> = []
            for word in searchWords(text) {
                if words.contains(word) { matched.insert(word); continue }
                guard Self.allowsTypo(word), prefixes.contains(String(word.prefix(3))) else { continue }
                for term in words where Self.allowsTypo(term) && word.prefix(3) == term.prefix(3) {
                    // After the shared prefix, permit one missing, extra, changed or transposed letter.
                    let shared = zip(word, term).prefix(while: ==).count
                    let left = word.dropFirst(shared), right = term.dropFirst(shared)
                    if left.dropFirst() == right || left == right.dropFirst() || left.dropFirst() == right.dropFirst()
                        || (left.first == right.dropFirst().first && right.first == left.dropFirst().first
                            && left.dropFirst(2) == right.dropFirst(2)) { matched.insert(term) }
                }
            }
            return matched
        }
    }

    private static func passage(in content: String, url: URL, query: String, terms: SearchTerms, prepWords: Set<String>?)
        -> (score: SearchScore, passage: Passage)? {
        let title = url.deletingPathExtension().lastPathComponent
        let options: String.CompareOptions = [.caseInsensitive, .diacriticInsensitive]
        var titleTerms = terms.matches(title[...])
        guard !titleTerms.isEmpty || terms.prefixes.contains(where: { content.range(of: $0, options: options) != nil })
        else { return nil }
        // Break excerpts at comments so every returned passage stays contiguous in the original note.
        var visible = content.contains("<!--")
            ? content.replacingOccurrences(of: #"(?s)<!--.*?(?:-->|\z)"#, with: "\n\n", options: .regularExpression)
            : content
        if prepWords != nil {
            visible = visible.replacingOccurrences(of: #"(?ms)%%.*?(?:%%|\z)|^ {0,3}(`{3,}|~{3,})[^\n]*\n.*?(?:^ {0,3}\1[ \t]*(?:\n|\z)|\z)"#,
                                                   with: "\n\n", options: .regularExpression)
        }
        let markdown = visible.first == "\u{feff}" ? visible.dropFirst() : visible[...]
        var lines = markdown.split(omittingEmptySubsequences: false, whereSeparator: \.isNewline)[...]
        if lines.first?.trimmingCharacters(in: .whitespaces) == "---",
           let end = lines.dropFirst().firstIndex(where: {
               let line = $0.trimmingCharacters(in: .whitespaces)
               return line == "---" || line == "..."
           }) {
            for field in lines[..<end] {
                let parts = field.split(separator: ":", maxSplits: 1)
                if parts.count == 2, ["title", "fulltitle", "alias", "aliases"].contains(parts[0].lowercased()) {
                    titleTerms.formUnion(terms.matches(parts[1]))
                }
            }
            lines = lines[(end + 1)...]
        }

        var best: Substring?
        let exactTitle = Set(searchWords(title))
        var bestRank = (0, 0, 0, 0)
        var headingTerms: Set<String> = []
        func consider(_ excerpt: Substring) {
            let matched = terms.matches(excerpt)
            let coverage = titleTerms.union(headingTerms).union(matched).count
            guard coverage >= terms.minimumCoverage else { return }
            let exact = excerpt.range(of: query, options: options) == nil ? 0 : 1
            var prepPriority = 0
            if let prepWords {
                let body = Set(searchWords(excerpt))
                guard body.count >= 4, !body.subtracting(prepWords).isEmpty,
                      prepWords.isSubset(of: exactTitle) || prepWords.isSubset(of: body) else { return }
                if excerpt.contains("?") || excerpt.range(of: #"(?i)\b(?:agreed|decided|follow[- ]up|open question|next time)\b"#,
                                                          options: .regularExpression) != nil { prepPriority = 1 }
            }
            let rank = (coverage, prepPriority, matched.count, exact)
            if rank > bestRank {
                bestRank = rank
                best = excerpt
            }
        }

        var previous: Substring?
        for index in lines.indices {
            let prior = previous
            previous = nil
            let raw = lines[index]
            guard let end = raw.lastIndex(where: { !$0.isWhitespace }) else { continue }
            let trimmed = raw[...end]
            var line = trimmed.drop { $0.isWhitespace || $0 == ">" }
            if let link = line.range(of: " ([View Highlight](", options: .caseInsensitive) {
                line = line[..<link.lowerBound]
            }
            guard line.contains(where: { $0.isLetter || $0.isNumber }), !line.hasPrefix("[^") else { continue }
            if line.first == "[" || line.first == "!" || line.first == "<",
               line.range(of: #"^(?:(?:!?\[\[[^\]]+\]\]|!?\[[^\]]*\]\([^)]*\)|\[\^[^\]]+\]|<img\b[^>]*>)\s*)+$"#,
                          options: [.caseInsensitive, .regularExpression]) != nil { continue }
            let next = lines.index(after: index)
            let underline = next < lines.endIndex ? lines[next].trimmingCharacters(in: .whitespaces) : ""
            if line.hasPrefix("#") || (!underline.isEmpty && (underline.allSatisfy { $0 == "=" } || underline.allSatisfy { $0 == "-" })) {
                headingTerms = terms.matches(line)
                previous = line
                continue
            }
            // Overlap long lines so a match near a window boundary stays readable.
            var window = line
            while !window.isEmpty {
                let excerpt = window.prefix(400)
                consider(excerpt)
                if excerpt.endIndex == line.endIndex { break }
                window = window.dropFirst(300)
            }
            if let prior {
                let pair = visible[prior.startIndex..<line.endIndex]
                if pair.prefix(401).count <= 400 { consider(pair) }
            }
            if line.endIndex == trimmed.endIndex { previous = line }
        }
        guard let best else { return nil }
        let exact = title.range(of: query, options: options) == nil ? bestRank.3 : 1
        let exactWords = terms.words.intersection(searchWords(title) + searchWords(best)).count
        return ((bestRank.0, exactWords, titleTerms.count, exact), Passage(url: url, title: title, text: String(best)))
    }
}

private struct TaskNote {
    let text: String
    var rows: [(task: VaultTask, checkbox: Range<String.Index>)] = []
    var openFence = false

    private static let task = try! NSRegularExpression(
        pattern: #"^ {0,3}[-*+] +\[([ xX])\][ \t]+(.+?)[ \t]+<!-- sakina-task:([0-9a-fA-F-]{36}) -->[ \t]*$"#)

    init(_ data: Data?) throws {
        let bytes = data ?? Data()
        let text = String(decoding: bytes, as: UTF8.self)
        guard text.utf8.elementsEqual(bytes) else { throw WorkspaceError.unsafeFile }
        self.text = text
        var ids: Set<UUID> = []
        var fence: Substring?
        for var line in text.split(whereSeparator: \.isNewline) {
            if line.startIndex == text.startIndex, line.first == "\u{feff}" { line = line.dropFirst() }
            let body = line.drop(while: { $0 == " " })
            guard !line.hasPrefix("    "), body.first != "\t" else { continue }
            if let char = body.first, char == "`" || char == "~" {
                let marker = body.prefix(while: { $0 == char })
                if let current = fence {
                    if char == current.first, marker.count >= current.count,
                       body.dropFirst(marker.count).allSatisfy(\.isWhitespace) { fence = nil }
                } else if marker.count >= 3, char != "`" || !body.dropFirst(marker.count).contains("`") {
                    fence = marker
                }
                continue
            }
            guard fence == nil, line.contains("<!-- sakina-task:") else { continue }
            let source = String(line)
            let range = NSRange(location: 0, length: source.utf16.count)
            guard let match = Self.task.firstMatch(in: source, range: range),
                  let state = Range(match.range(at: 1), in: source),
                  let title = Range(match.range(at: 2), in: source),
                  let identifier = Range(match.range(at: 3), in: source),
                  !source[title].contains("<!-- sakina-task:"),
                  let id = UUID(uuidString: String(source[identifier])), ids.insert(id).inserted
            else { throw WorkspaceError.conflict }
            let box = line.index(line.startIndex, offsetBy: match.range(at: 1).location)
            rows.append((VaultTask(id: id, title: String(source[title]), completed: source[state] != " "),
                         box..<line.index(after: box)))
        }
        openFence = fence != nil
    }
}
