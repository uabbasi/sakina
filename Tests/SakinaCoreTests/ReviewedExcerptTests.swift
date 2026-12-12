import XCTest
@testable import SakinaCore

final class ReviewedExcerptTests: XCTestCase {
    let original = "Note title: Family plans\nPassage: Café opens at noon. Private detail. Bring tea 🍵."

    func testAcceptsOnlyNonblankContiguousOriginalBytes() {
        XCTAssertTrue(ReviewedExcerpt.isValid(original, within: original))
        XCTAssertTrue(ReviewedExcerpt.isValid("Café opens at noon.", within: original))
        XCTAssertTrue(ReviewedExcerpt.isValid("tea 🍵", within: original))
        for text in ["", " ", "\n", "The café is closed.", "noon. Bring tea", "Cafe\u{0301} opens"] {
            XCTAssertFalse(ReviewedExcerpt.isValid(text, within: original))
        }
    }

    func testLocalSuggestionCanOnlyNarrowTheCurrentSelection() {
        let selected = "Café opens at noon. Private detail."
        XCTAssertEqual(ReviewedExcerpt.shorter("\nCafé opens at noon.\n", within: selected), "Café opens at noon.")
        for text in [selected, original, "Bring tea 🍵.", "The café opens at 12.", " "] {
            XCTAssertNil(ReviewedExcerpt.shorter(text, within: selected))
        }
    }
}
