import LoomCore
import XCTest

final class MenuNavigationTests: XCTestCase {
    private let separator = LoomMenuEntry(title: "", separator: true)

    func testPurifyCleansTheSeparatorsOfSubmenus() {
        let copy = LoomMenuEntry(title: "Copy")
        let inner = LoomMenuEntry(title: "Inner", submenu: [copy, separator])
        let outer = LoomMenuEntry(title: "More", submenu: [separator, inner, separator, separator, copy, separator])
        let submenu = LoomMenuEntry.purify([outer])[0].submenu
        XCTAssertEqual(submenu.map(\.title), ["Inner", "", "Copy"])
        XCTAssertEqual(submenu.first?.submenu.map(\.title), ["Copy"])
    }

    func testSubmenuTracksItsSourceAndUsesTitlesOnlyForSourcelessRows() {
        final class Source {}
        let source = Source()
        let child = LoomMenuEntry(title: "Work")
        let menu = LoomMenuEntry(title: "Folders", submenu: [child], source: source)
        XCTAssertTrue(menu.opensSubmenu(titled: "Renamed", from: source))
        XCTAssertFalse(menu.opensSubmenu(titled: "Folders", from: Source()))
        let lazy = LoomMenuEntry(title: "Folders", loadSubmenu: { _ in })
        XCTAssertTrue(lazy.opensSubmenu(titled: "Folders", from: nil))
        XCTAssertFalse(lazy.opensSubmenu(titled: "Renamed", from: nil))
        XCTAssertFalse(child.opensSubmenu(titled: "Work", from: nil))
    }

    func testArrowNavigationSkipsInertRowsAndWrapsOnlyThroughEnabledItems() {
        var heading = LoomMenuEntry(title: "Group")
        heading.inert = true
        XCTAssertEqual(LoomMenuNavigation.next([heading, LoomMenuEntry(title: "Copy")], from: nil), 1)
        XCTAssertNil(LoomMenuNavigation.step([heading, LoomMenuEntry(title: "Paste", enabled: false), separator], from: nil, forward: true, wrap: true))
    }

    func testTypeAheadIgnoresLeadingEmojiAndMatchesTheFirstEligiblePrefix() {
        let entries = [LoomMenuEntry(title: "📁 Folder", enabled: false), LoomMenuEntry(title: "📂 Folder settings")]
        let query = LoomMenuNavigation.typed(" (FoL) ")
        XCTAssertEqual(query, "FoL")
        XCTAssertEqual(LoomMenuNavigation.search(entries, query: query), 0)
        XCTAssertEqual(LoomMenuNavigation.search(entries, query: query, enabledOnly: true), 1)
        XCTAssertNil(LoomMenuNavigation.search(entries, query: "settings"))
    }

    func testTypeAheadIgnoresEveryFormOfLeadingEmojiButKeepsDigits() {
        let rows: [(title: String, keys: String)] = [
            ("1 hour", "1"),
            ("❤\u{FE0F} Favorites", "fav"),
            ("❤ Loved", "lov"),
            ("⭐\u{FE0F} Starred", "sta"),
            ("🗂 Work", "wor"),
            ("👨\u{200D}👩\u{200D}👧 Family", "fam"),
            ("👍🏽 Liked", "lik"),
            ("🇳🇱 Dutch", "dut"),
            ("🏴\u{E0067}\u{E0062}\u{E0065}\u{E006E}\u{E0067}\u{E007F} English", "eng"),
            ("1\u{FE0F}\u{20E3} Unread", "unr"),
            ("Ⓜ\u{FE0F} Metro", "met")
        ]
        let entries = rows.map { LoomMenuEntry(title: $0.title) }
        for (index, row) in rows.enumerated() {
            var query = ""
            var selected: Int?
            for key in row.keys {
                query += LoomMenuNavigation.typed(String(key))
                selected = LoomMenuNavigation.search(entries, query: query) ?? selected
            }
            XCTAssertEqual(selected, index, row.title)
        }
    }

    func testCommandKeysPreferPrintableInputAndTheLastMatchingRow() {
        XCTAssertEqual(LoomMenuNavigation.commandKey(characters: "r", fallback: "⌘S"), "⌘R")
        XCTAssertNil(LoomMenuNavigation.commandKey(characters: ".", fallback: "⌘C"))
        XCTAssertEqual(LoomMenuNavigation.commandKey(characters: "с", fallback: "⌘C"), "⌘C")
        let entries = [LoomMenuEntry(title: "Copy", key: "⌘C"), LoomMenuEntry(title: "Copy link", key: "⌘C")]
        XCTAssertEqual(LoomMenuNavigation.keyEquivalent(entries, key: "⌘C"), 1)
    }

    func testReturnMatchesTheFirstEnabledLeaf() {
        let key = LoomMenuNavigation.ReturnKey(control: true, option: true, shift: true, command: true)
        XCTAssertEqual(key.label(for: "\r"), "⌃⌥⇧⌘↩")
        XCTAssertEqual(key.label(for: "\u{3}"), "⌃⌥⇧⌘⌤")
        XCTAssertNil(key.label(for: "r"))
        let entries = [
            LoomMenuEntry(title: "Unavailable", enabled: false, key: "⌃⌥⇧⌘↩"),
            LoomMenuEntry(title: "More", key: "⌃⌥⇧⌘↩", loadSubmenu: { _ in }),
            LoomMenuEntry(title: "First", key: "⌃⌥⇧⌘⌤"),
            LoomMenuEntry(title: "Second", key: "⌃⌥⇧⌘↩")
        ]
        XCTAssertEqual(key.selection(in: entries, selected: 3, isRepeat: false), 2)
        XCTAssertNil(key.selection(in: [LoomMenuEntry(title: "Other")], selected: 0, isRepeat: false))
    }

}
