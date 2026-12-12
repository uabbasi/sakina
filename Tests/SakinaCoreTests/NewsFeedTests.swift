import XCTest
@testable import SakinaCore

final class NewsFeedTests: XCTestCase {
    func testRSSKeepsOriginalLinksAndReadableText() throws {
        let data = Data("""
        <rss version="2.0"><channel>
          <item>
            <title>One &amp; two</title><link>https://example.org/story?a=1&amp;b=2</link>
            <description><![CDATA[<!DOCTYPE html><p>A short <strong>description</strong> &amp; context.</p>]]></description>
          </item>
          <item><title>Unsafe</title><link>file:///not-a-story</link></item>
          <item><title>Wrong link</title><link>https://user:password@example.org/</link></item>
        </channel></rss>
        """.utf8)
        let items = try NewsReader.parse(data)
        XCTAssertEqual(items.map(\.title), ["One & two"])
        XCTAssertEqual(items.first?.url.absoluteString, "https://example.org/story?a=1&b=2")
        XCTAssertEqual(items.first?.description, "A short description & context.")
    }

    func testAggregatedBriefDropsSyndicationWrapperAndDecodesFeedPunctuation() throws {
        let xml = """
        <rss><channel><item><title><![CDATA[Council&amp;rsquo;s vote &#x2014; the result]]></title>
        <link>https://example.org/council</link><description><![CDATA[Daily Paper:
        Council’s vote &mdash; the result &mdash; &ldquo;The motion passed.&rdquo;]]></description></item></channel></rss>
        """
        let items = try NewsReader.parse(Data(xml.utf8))
        XCTAssertEqual(items.first?.title, "Council’s vote — the result")
        XCTAssertEqual(items.first?.description, "Daily Paper: Council’s vote — the result — “The motion passed.”")
        XCTAssertEqual(NewsReader.brief(from: ["techmeme": items]).first?.headline.description, "")
        XCTAssertEqual(NewsReader.brief(from: ["bbc-world": items]).first?.headline.description, items.first?.description)
    }

    func testAtomUsesAlternateArticleLinkAndCapsTheFeed() throws {
        let entries = (1...15).map { index in
            """
            <entry><title>Story \(index)</title>
              <link rel="self" href="https://example.org/feed/\(index)" />
              <link rel="alternate" href="https://example.org/story/\(index)" />
            </entry>
            """
        }.joined()
        let data = Data("<feed xmlns=\"http://www.w3.org/2005/Atom\">\(entries)</feed>".utf8)
        let items = try NewsReader.parse(data)
        XCTAssertEqual(items.count, 8)
        XCTAssertEqual(items.first?.url.absoluteString, "https://example.org/story/1")
    }

    func testRejectsInvalidAndUnsafeXML() {
        for content in ["<html><body>Offline</body></html>", "<rss><channel>",
                        "<!-- <rss> --><!DOCTYPE rss [<!ENTITY file SYSTEM 'file:///private.txt'>]><rss>&file;</rss>"] {
            XCTAssertThrowsError(try NewsReader.parse(Data(content.utf8)))
        }
        XCTAssertThrowsError(try NewsReader.parse(Data(repeating: 32, count: NewsReader.byteLimit + 1)))
    }

    func testMixIncludesEachSelectedTopicAndDeduplicatesPublisherLinks() throws {
        let sources = ["bbc-world", "ars-technica", "hacker-news", "nasa"]
        var entries: [String: [NewsHeadline]] = [:]
        for id in sources {
            entries[id] = try (0..<8).map { index in
                let key = id == "hacker-news" ? "ars-technica" : id
                let xml = "<rss><channel><item><title>\(key) \(index)</title><link>https://example.org/\(key)/\(index)</link></item></channel></rss>"
                return try XCTUnwrap(NewsReader.parse(Data(xml.utf8)).first)
            }
        }
        let brief = NewsReader.brief(from: entries)
        XCTAssertEqual(brief.count, 8)
        XCTAssertEqual(Set(brief.map(\.headline.url)).count, brief.count)
        XCTAssertEqual(Set(brief.prefix(3).map(\.source.topic)), [.world, .technology, .science])
    }
}
