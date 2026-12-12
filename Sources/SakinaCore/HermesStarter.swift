import Foundation

extension HermesBriefSnapshot {
    /// The built-in skill asks for exact source lines in priority order.
    public func starterFallback(for reply: String) -> String? {
        func priority(_ line: String) -> Int {
            if line.hasPrefix("Next up is ") { return 0 }
            if line.hasPrefix("Due today:") { return 1 }
            if line.hasPrefix("Due ") || line.hasPrefix("One task to start:") { return 2 }
            if line.hasPrefix("From the meeting note:") { return 3 }
            return 4
        }
        let expected = facts.sorted { priority($0) < priority($1) }.prefix(2).joined(separator: "\n")
        return reply.trimmingCharacters(in: .whitespacesAndNewlines) == expected ? nil : expected
    }
}
