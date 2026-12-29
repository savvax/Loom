import LoomCore
import XCTest

final class MenuKeyboardTests: XCTestCase {
    private let copy = LoomMenuEntry(title: "Copy")
    private let paste = LoomMenuEntry(title: "Paste", enabled: false)

    func testTypingExtendsTheSearchUntilItEnds() {
        let entries = [LoomMenuEntry(title: "New Window"), LoomMenuEntry(title: "New Folder"), LoomMenuEntry(title: "Folder")]
        var keyboard = LoomMenuKeyboard(submenus: false)
        func type(_ text: String) -> LoomMenuKeyboard.Action {
            keyboard.press(LoomMenuKeyPress(key: nil, characters: text, command: false, isRepeat: false, returnKey: nil, shortcut: nil), entries: entries, selected: nil)
        }
        XCTAssertEqual(type("n"), .search(0))
        XCTAssertEqual(type("f"), .search(nil))
        keyboard.endSearch()
        XCTAssertEqual(type("f"), .search(2))
    }

    func testAHostThatOnlyNamesItsKeysMovesAndPicks() {
        var keyboard = LoomMenuKeyboard(submenus: true)
        XCTAssertEqual(keyboard.press(LoomMenuKeyPress(key: "down"), entries: [paste, copy], selected: nil), .select(1))
        XCTAssertEqual(keyboard.press(LoomMenuKeyPress(key: "return"), entries: [paste, copy], selected: 1), .activate(1))
        XCTAssertEqual(keyboard.press(LoomMenuKeyPress(key: "escape"), entries: [paste, copy], selected: 1), .close)
        XCTAssertEqual(keyboard.press(LoomMenuKeyPress(key: nil), entries: [paste, copy], selected: 1), .pass)
    }

    func testHostsWithoutNativeEventsPressShortcutsAndReturn() {
        let entries = [LoomMenuEntry(title: "Copy", key: "⌘C"), LoomMenuEntry(title: "Send", key: "⌘↩"), LoomMenuEntry(title: "Open", key: "↩")]
        var keyboard = LoomMenuKeyboard(submenus: true)
        func command(_ letter: String) -> LoomMenuKeyPress {
            LoomMenuKeyPress(key: nil, characters: letter, command: true, isRepeat: false, returnKey: nil, shortcut: LoomMenuNavigation.commandKey(characters: letter, fallback: nil))
        }
        XCTAssertEqual(keyboard.press(command("c"), entries: entries, selected: nil), .shortcut("⌘C"))
        XCTAssertEqual(keyboard.press(command("z"), entries: entries, selected: nil), .pass)
        XCTAssertEqual(keyboard.press(LoomMenuKeyPress(key: "return", modifiers: .command), entries: entries, selected: 0), .activate(1))
        XCTAssertEqual(keyboard.press(LoomMenuKeyPress(key: "return"), entries: entries, selected: 0), .activate(2))
        XCTAssertEqual(keyboard.press(LoomMenuKeyPress(key: "return", modifiers: .shift), entries: entries, selected: 0), .consume)
        XCTAssertEqual(keyboard.press(LoomMenuKeyPress(key: "return", isRepeat: true), entries: entries, selected: 0), .consume)
    }
}
