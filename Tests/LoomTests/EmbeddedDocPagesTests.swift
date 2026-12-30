#if canImport(AppKit)
import XCTest
import LoomCore
@testable import LoomCompiler

final class EmbeddedDocPagesTests: XCTestCase {
    static let docs = URL(fileURLWithPath: #filePath).deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent().appendingPathComponent("Sources/LoomCompiler/Docs")

    func markdownFiles() throws -> [URL] {
        try FileManager.default.contentsOfDirectory(at: Self.docs, includingPropertiesForKeys: nil).filter { $0.pathExtension == "md" }.sorted { $0.path < $1.path }
    }

    func testEveryPageTopicPrintsText() {
        XCTAssertEqual(Array(LoomDocs.topics.prefix(5)), ["start", "state", "language", "layout", "lists"])
        for topic in LoomDocs.pages {
            XCTAssertFalse(LoomDocs.text(topic)?.isEmpty ?? true, topic)
        }
        XCTAssertNotNil(LoomDocs.text("reference"))
        XCTAssertNotNil(LoomDocs.text("libraries"))
        XCTAssertNil(LoomDocs.text("../Package"))
        XCTAssertEqual(Set(LoomDocs.pages), Set(try markdownFiles().map { $0.deletingPathExtension().lastPathComponent }))
    }

    func testPagesStayWithinSizeAndLineBudgets() throws {
        for file in try markdownFiles() {
            let text = try String(contentsOf: file, encoding: .utf8)
            XCTAssertLessThanOrEqual(text.utf8.count, 30_000, file.lastPathComponent)
            for (i, line) in text.components(separatedBy: "\n").enumerated() where line.count > 400 {
                XCTFail("\(file.lastPathComponent):\(i + 1) is \(line.count) characters")
            }
            XCTAssertFalse(text.contains("github.com/macosswift"), file.lastPathComponent)
            XCTAssertFalse(text.contains("github.com/TelegramMessenger"), file.lastPathComponent)
            XCTAssertTrue(text.hasPrefix("# "), file.lastPathComponent)
        }
    }

    func testNewTopicsAnswerTheQuestionsTheyOwn() throws {
        for (query, expected) in [("search Toggle(value:", "Toggle(value:"), ("search assignment targets", "state ›"), ("overlays Drop-down", "zIndex(1)"),
                                  ("search lazy viewports", "4 viewports"), ("on key", "on key(name, modifiers)"), ("keyframes", "### keyframes"), ("motion.reduced", "### motion.reduced")] {
            let text = try XCTUnwrap(LoomDocs.lookup(query), query)
            XCTAssertTrue(text.contains(expected), "\(query): \(text.prefix(300))")
        }
    }

    func testLookupFindsEntriesSectionsAndSearchResults() throws {
        let toggle = try XCTUnwrap(LoomDocs.lookup("Toggle"))
        XCTAssertTrue(toggle.contains("### Toggle"))
        let reveal = try XCTUnwrap(LoomDocs.lookup(".reveal"))
        XCTAssertTrue(reveal.hasPrefix("lists topic"))
        let sticky = try XCTUnwrap(LoomDocs.lookup("lists sticky"))
        XCTAssertTrue(sticky.contains("### sticky"))
        let morph = try XCTUnwrap(LoomDocs.lookup("search morph"))
        XCTAssertTrue(morph.contains("animation ›"))
        XCTAssertTrue(try XCTUnwrap(LoomDocs.lookup("formatCurrency")).contains("formatCurrency("))
        for text in [toggle, reveal, sticky] { XCTAssertLessThan(text.utf8.count, 4_100) }
        XCTAssertLessThan(morph.utf8.count, 6_200)
        XCTAssertNil(LoomDocs.lookup("NoSuchSymbol"))
        XCTAssertEqual(LoomDocs.lookup("start"), LoomDocs.text("start"))
    }

    func testGrepMatchesEveryWordInAnyOrderAndSaysWhenNothingMatches() throws {
        let both = try XCTUnwrap(LoomDocs.lookup("grep bottom anchor"))
        XCTAssertTrue(both.contains("anchor: .bottom"), both)
        for line in both.components(separatedBy: "\n") where !line.hasPrefix("…") {
            XCTAssertTrue(line.lowercased().contains("bottom") && line.lowercased().contains("anchor"), line)
        }
        let none = try XCTUnwrap(LoomDocs.lookup("grep zzqx anchor"))
        XCTAssertTrue(none.hasPrefix("No line or section of the docs mentions all of zzqx, anchor."), none)
        XCTAssertTrue(none.contains("- zzqx: no lines"), none)
        XCTAssertNotNil(LoomDocs.lookup("search formatCurrency"))
    }

    func testMissingGrepTermsUseOneHostPageSnapshot() throws {
        let previous = LoomHostProfile.current
        defer { LoomHostProfile.current = previous }
        var reads = 0
        var page = "## Sample\nZzfixture zzfixture\nZZFIXTURE"
        LoomHostProfile.current = LoomHostProfile(name: "Sample", prelude: { nil }, docs: [
            "example": {
                reads += 1
                return page
            }
        ], libraries: { LoomLibraries.standard })

        let result = try XCTUnwrap(LoomDocs.lookup("grep ZZfixture zzmissing zzfixture"))
        XCTAssertEqual(reads, 1)
        let counts = result.components(separatedBy: "\n").filter { $0.hasPrefix("- ") }
        XCTAssertEqual(counts, [
            "- zzfixture: 2 lines; `loomc docs search zzfixture`",
            "- zzmissing: no lines",
            "- zzfixture: 2 lines; `loomc docs search zzfixture`",
        ])

        page = "## Sample\nzzfixture zzmissing"
        XCTAssertTrue(try XCTUnwrap(LoomDocs.lookup("grep zzfixture zzmissing")).contains("example › Sample: zzfixture zzmissing"))
        XCTAssertEqual(reads, 2)

        _ = LoomDocs.noMatches("zzabsent")
        XCTAssertEqual(reads, 2)
        XCTAssertNil(LoomDocs.search("zzfixture zzabsent"))
        XCTAssertEqual(reads, 3)
    }

    func testMarkdownIndexKeepsParagraphLinksAndHeadingsAcrossLineEndings() {
        XCTAssertEqual(Array(LoomDocText.markdownLines("")), [""])
        XCTAssertEqual(Array(LoomDocText.markdownLines("\r\nA\r\r\n\nB\rC\n")), ["", "A\r", "", "B\rC", ""])
        let lines = ["# Guide", "## Toggle", "", "Choose the default value.", "", "A second paragraph.", "",
                     "### Detail", "", "```loom", "## Not a heading", "```", ""]
        let lf = lines.joined(separator: "\n")
        func index(_ source: String) -> [LoomDocSection] {
            LoomDocs.markdownSections(source, id: "guide", topic: "guide", kind: "topic", maxBytes: 40)
        }
        let expected = index(lf)
        let headings = LoomDocs.sections("guide", markdown: lf)
        XCTAssertTrue(expected.contains { $0.id == "guide/toggle#2" })
        XCTAssertEqual(headings.first?.names, ["Toggle"])
        XCTAssertEqual(LoomDocs.sections("guide", markdown: "## Label\r\nBody\r").first?.lines, ["Body\r"])
        let repeated = index("## Detail\r\nKeep\r\r\nNext")
        XCTAssertTrue(repeated.first?.text.contains("Keep\r\n") == true)
        XCTAssertEqual(LoomDocText.excerpt(repeated.first?.text ?? "", matching: ["keep"]), "Keep")
        for text in [lines.joined(separator: "\r\n"), lf.replacingOccurrences(of: "\n\n", with: "\r\n\n")] {
            XCTAssertEqual(index(text), expected)
            XCTAssertEqual(LoomDocs.sections("guide", markdown: text), headings)
        }
    }

    func testHostGrepUsesTheHeadingWithoutItsCRLFEnding() {
        let previous = LoomHostProfile.current
        defer { LoomHostProfile.current = previous }
        let article = "## Sample\r\n\r\nFind zzlineprobe\r\n"
        LoomHostProfile.current = LoomHostProfile(name: "Sample", prelude: { nil }, docs: ["example": { article }],
                                                  libraries: { LoomLibraries.standard })
        XCTAssertEqual(LoomDocs.lookup("grep zzlineprobe"), "example › Sample: Find zzlineprobe")
        let miss = LoomDocs.lookup("grep zzlineprobe\r zzabsent")
        XCTAssertTrue(miss?.contains("- zzlineprobe\r: no lines") == true)
        XCTAssertEqual(LoomDocs.hostPage("example"), article)
    }

    func testRankedSearchFindsSectionsByMeaningAndReadsThemInBoundedParts() throws {
        let cases: [(String, String)] = [
            ("how to animate a list row", "animation"), ("keep scroll position at the bottom of a chat", "ScrollView"),
            ("Toggle", "view/Toggle"), ("formatCurrency", "function/formatCurrency"), ("paddng", "padding"),
            ("two way binding of a text field", "state"), ("keyboard shortcut", "input")
        ]
        for (query, expected) in cases {
            let hits = LoomDocs.searchIndex.rank(query, limit: 3).map(\.section.id)
            XCTAssertTrue(hits.contains { $0.hasPrefix(expected) || $0.contains(expected) }, "\(query): \(hits)")
        }
        let text = try XCTUnwrap(LoomDocs.lookup("search animate a list row"))
        XCTAssertLessThanOrEqual(text.utf8.count, 6_200, text)
        let id = try XCTUnwrap(LoomDocs.searchIndex.rank("animate a list row", limit: 1).first?.section.id)
        XCTAssertTrue(text.contains(id))
        let read = try XCTUnwrap(LoomDocs.lookup(id))
        XCTAssertLessThanOrEqual(read.utf8.count, 8_000)
        for section in LoomDocs.searchIndex.sections {
            XCTAssertLessThanOrEqual(section.text.utf8.count, 8_200, section.id)
        }
        let metrics = try XCTUnwrap(LoomDocs.text("metrics"))
        let first = LoomDocs.bounded("metrics", metrics)
        XCTAssertLessThanOrEqual(first.utf8.count, LoomDocs.topicLimit + 200)
        XCTAssertTrue(first.contains("Contents:") && first.contains("`loom docs metrics 2`"), String(first.prefix(400)))
        let second = try XCTUnwrap(LoomDocs.lookup("metrics 2"))
        XCTAssertTrue(second.contains("part 2 of"), String(second.prefix(200)))
    }

    func testSwiftUINamesLoomLacksPrintWhatToDoInstead() throws {
        for (name, row) in [("task", "Appear and disappear"), ("sheet", "Sheets"), ("NSPasteboard", "Clipboard")] {
            let text = try XCTUnwrap(LoomDocs.lookup(name), name)
            XCTAssertTrue(text.hasPrefix("start topic, What a document cannot see or do"), name)
            XCTAssertTrue(text.contains(row), name)
            XCTAssertEqual(text.components(separatedBy: "\n").filter { $0.hasPrefix("| ") }.count, 2, name)
        }
        for (name, row) in [("onScrollGeometryChange", "ScrollView(offset: $y)"), ("GeometryReader", ".geometry($size)"), ("ScrollViewReader", "scroll.to("), ("scrollTo", "scroll.to("),
                            ("TextEditor", ".lineLimit(5)"), ("contextMenu", "rootX"), ("onKeyPress", "on key(name, modifiers)")] {
            let text = try XCTUnwrap(LoomDocs.lookup(name), name)
            XCTAssertTrue(text.hasPrefix("start topic, SwiftUI names with a Loom form"), name)
            XCTAssertTrue(text.contains(row), name)
            XCTAssertEqual(text.components(separatedBy: "\n").filter { $0.hasPrefix("| ") }.count, 2, name)
        }
        XCTAssertTrue(try XCTUnwrap(LoomDocs.lookup("onMenu")).contains("### onMenu"))
        XCTAssertTrue(try XCTUnwrap(LoomDocs.lookup("onScroll")).contains("### onScroll"))
    }

    func testHoverDocsAndLocationsComeFromThePages() {
        let toggle = LoomDocCatalog.viewEntries.first { $0.name == "Toggle" }
        XCTAssertEqual(toggle?.sourceLocation, .languageDoc(topic: "controls", section: "Toggle"))
        XCTAssertTrue(toggle?.detail.contains("44x24") ?? false)
        let reveal = LoomDocCatalog.modifierEntries.first { $0.name == "reveal" }
        XCTAssertEqual(reveal?.sourceLocation, .languageDoc(topic: "lists", section: "reveal"))
        XCTAssertFalse(reveal?.detail.isEmpty ?? true)
    }
}
#endif
