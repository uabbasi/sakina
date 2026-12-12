import Foundation

public enum ReviewedExcerpt {
    public static func isValid(_ candidate: String, within original: String) -> Bool {
        guard !candidate.isEmpty, candidate.utf8.count <= original.utf8.count,
              !candidate.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty else { return false }
        // Swift string matching treats different Unicode normalizations as equal.
        return Data(original.utf8).range(of: Data(candidate.utf8)) != nil
    }

    public static func shorter(_ suggestion: String, within excerpt: String) -> String? {
        let candidate = suggestion.trimmingCharacters(in: .whitespacesAndNewlines)
        guard candidate.utf8.count < excerpt.utf8.count, isValid(candidate, within: excerpt) else { return nil }
        return candidate
    }
}
