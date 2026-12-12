import Foundation
import SQLite3

/// A host-issued reader grant for one authorized ChatGPT request.
public struct CamelCloudPermit: Sendable {
    private struct Denied: LocalizedError {
        var errorDescription: String? { "Cloud access changed. Review the question and excerpt again before sending." }
    }

    public enum Purpose: Sendable { case passage, moduleHelp }
    public let purpose: Purpose
    private let questionResource: String
    private let excerptResource: String
    private let destination: String
    private let revision: Int

    public init(question: String, excerpt: String, accountID: String, revision: Int, purpose: Purpose = .passage) throws {
        guard !question.isEmpty, !excerpt.isEmpty, !accountID.isEmpty, revision >= 0 else { throw Denied() }
        self.purpose = purpose
        questionResource = "question:" + question
        excerptResource = "excerpt:" + excerpt
        destination = Self.chatGPTAccount(accountID)
        self.revision = revision
    }

    static let responsesURL = URL(string: "https://api.openai.com/v1/responses")!

    private static func chatGPTAccount(_ id: String) -> String { responsesURL.absoluteString + "#" + id }

    // RelationshipStore._can_view_locked, the direct viewer query in camel/authorization.py.
    static let directViewerQuery = """
        SELECT 1 FROM relationships
        WHERE tenant = ? AND object_kind = ? AND object_id = ?
          AND relation = 'viewer' AND subject_kind = 'user'
          AND subject_id = ? AND subject_relation IS NULL
        """

    /// Repeatable only while the same account, resources and host policy revision are authorized.
    public func authorize(question: String, excerpt: String, accountID: String,
                          revision: Int, cloudEnabled: Bool) throws {
        guard cloudEnabled, revision == self.revision else { throw Denied() }

        // These two immutable rows are the complete relationship snapshot for this Send.
        let sql = """
            WITH relationships(tenant, object_kind, object_id, relation, subject_kind, subject_id, subject_relation) AS (
              VALUES ('sakina', 'document', ?1, 'viewer', 'user', ?3, NULL),
                     ('sakina', 'document', ?2, 'viewer', 'user', ?3, NULL)
            )
            """ + "\n" + Self.directViewerQuery
        var database: OpaquePointer?
        defer { sqlite3_close(database) }
        guard sqlite3_open(":memory:", &database) == SQLITE_OK else { throw Denied() }
        var statement: OpaquePointer?
        defer { sqlite3_finalize(statement) }
        guard sqlite3_prepare_v2(database, sql, -1, &statement, nil) == SQLITE_OK else { throw Denied() }

        func bind(_ value: String, at index: Int32) throws {
            // Explicit UTF-8 length preserves embedded NULs and Unicode normalization differences.
            let result = value.withCString {
                sqlite3_bind_text64(statement, index, $0, UInt64(value.utf8.count),
                                    unsafeBitCast(-1, to: sqlite3_destructor_type.self), UInt8(SQLITE_UTF8))
            }
            guard result == SQLITE_OK else { throw Denied() }
        }
        try bind(questionResource, at: 1)
        try bind(excerptResource, at: 2)
        try bind(destination, at: 3)
        try bind("sakina", at: 4)
        try bind("document", at: 5)
        try bind(Self.chatGPTAccount(accountID), at: 7)
        for resource in ["question:" + question, "excerpt:" + excerpt] {
            try bind(resource, at: 6)
            guard sqlite3_step(statement) == SQLITE_ROW, sqlite3_reset(statement) == SQLITE_OK else { throw Denied() }
        }
    }
}
