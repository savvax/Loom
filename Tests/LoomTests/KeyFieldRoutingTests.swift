import LoomCore
import XCTest

final class KeyFieldRoutingTests: XCTestCase {
    private final class Entry: LoomKeyEntryTarget {
        var fieldHost: LoomHost? { nil }
        var acceptsFocus = true
        var isPassivePreview = false
        var text = "a👍b"
        var selectedText = "👍"
        var selectedRange = NSRange(location: 1, length: 2)
        var fullRange = NSRange(location: 0, length: 4)
        var spokenLabel: String? { nil }
        var spokenValue: String? { nil }
        var isUnlocked = true
        var isFocused = false
        var screenFrame = CGRect.zero

        func becameFocused() -> Bool { true }
        func resignedFocus() {}
        func keyDown(_ event: LoomInputEvent) -> Bool { false }
        func string(in range: NSRange) -> String { "" }
        func insert(_ text: String) {}
        func perform(command: String) {}
        func paste() {}
        func validates(_ command: String?) -> Bool { false }
        func moveFocus(forward: Bool) {}
        func replaceText(with text: String) {}
        func select(_ range: NSRange) {}
        func takeFocus() {}
        func confirm() -> Bool { false }
    }

    func testAPreviewCannotTakeFocus() {
        let entry = Entry()
        XCTAssertTrue(entry.canTakeKeyFocus)
        entry.isPassivePreview = true
        XCTAssertFalse(entry.canTakeKeyFocus)
        entry.isPassivePreview = false
        entry.acceptsFocus = false
        XCTAssertFalse(entry.canTakeKeyFocus)
    }

    func testValueChangeAlsoAnnouncesTheSelectionExactlyOnce() {
        func notices(_ text: Bool, _ selection: Bool) -> [LoomKeyEntryChange] {
            var result: [LoomKeyEntryChange] = []
            LoomKeyEntryChange.post(text: text, selection: selection) { result.append($0) }
            return result
        }
        XCTAssertEqual(notices(false, false), [])
        XCTAssertEqual(notices(false, true), [.selection])
        XCTAssertEqual(notices(true, false), [.value, .selection])
        XCTAssertEqual(notices(true, true), [.value, .selection])
    }
}
