import Foundation
import LoomCompiler
@testable import LoomCore
import XCTest

final class AccessibilityRulesTests: XCTestCase {
    func testWithheldAndNestedChildrenRoles() {
        XCTAssertTrue(LoomAccessibilityRole.isWithheld("none", readsSensitive: true))
        XCTAssertTrue(LoomAccessibilityRole.isWithheld("sensitive", readsSensitive: false))
        XCTAssertFalse(LoomAccessibilityRole.isWithheld("sensitive", readsSensitive: true))
        XCTAssertFalse(LoomAccessibilityRole.isWithheld("button", readsSensitive: false))
        XCTAssertFalse(LoomAccessibilityRole.isWithheld(nil, readsSensitive: false))

        XCTAssertTrue(LoomAccessibilityRole.exposesNestedChildren(named: "groupWithChildren"))
        XCTAssertTrue(LoomAccessibilityRole.exposesNestedChildren(named: "buttonWithChildren"))
        XCTAssertTrue(LoomAccessibilityRole.exposesNestedChildren(named: "tabGroup"))
        XCTAssertFalse(LoomAccessibilityRole.exposesNestedChildren(named: "group"))
        XCTAssertFalse(LoomAccessibilityRole.exposesNestedChildren(named: "button"))
    }

    func testSpokenViewLabelAndNumericRangeRules() throws {
        XCTAssertEqual(LoomSpokenView.inheritedLabel("", isButton: false, from: "Parent"), "Parent")
        XCTAssertEqual(LoomSpokenView.inheritedLabel("", isButton: true, from: "Parent"), "")
        XCTAssertEqual(LoomSpokenView.inheritedLabel("Own", isButton: false, from: "Parent"), "Own")

        XCTAssertEqual(LoomSpokenView.prefixed("Open", with: "Files", isContent: true), "Files, Open")
        XCTAssertEqual(LoomSpokenView.prefixed("Open", with: "Files", isContent: false), "Open")
        XCTAssertEqual(LoomSpokenView.prefixed("Open", with: "", isContent: true), "Open")

        let same = LoomSpokenView(label: "Hello", value: "Hello", help: "")
        XCTAssertEqual(same.foldedTextLabel, "Hello")
        let combined = LoomSpokenView(label: "Title", value: "Detail", help: "")
        XCTAssertEqual(combined.foldedTextLabel, "Title, Detail")

        let slider = try root("state v = 25\nSlider(value: $v, min: 10, max: 50)")
        let sliderView = LoomSpokenView(label: "", number: 25, help: "")
        let sliderRange = sliderView.numericRange(for: slider, step: 0)
        XCTAssertEqual(sliderRange?.value, 25)
        XCTAssertEqual(sliderRange?.low, 10)
        XCTAssertEqual(sliderRange?.high, 50)

        let progress = try root("Progress(0.4)")
        let progressView = LoomSpokenView(label: "", number: 0.4, help: "")
        let progressRange = progressView.numericRange(for: progress, step: 0)
        XCTAssertEqual(progressRange?.value, 0.4)
        XCTAssertEqual(progressRange?.low, 0)
        XCTAssertEqual(progressRange?.high, 1)

        let stepSlider = try root(#"StepSlider(value: 2, steps: ["A", "B", "C", "D"])"#)
        let stepView = LoomSpokenView(label: "", help: "")
        let stepRange = stepView.numericRange(for: stepSlider, step: 2)
        XCTAssertEqual(stepRange?.value, 2)
        XCTAssertEqual(stepRange?.low, 0)
        XCTAssertEqual(stepRange?.high, 3)
    }

    func testSegmentAccessibilityModel() throws {
        let labeled = try root(#"Segments(titles: ["Chats", "Contacts", "Calls"], selected: 1).accessibility("Sections")"#)
        let model = LoomSegmentAccessibility(of: labeled)
        XCTAssertEqual(model.groupLabel, "Sections")
        XCTAssertEqual(model.groupValue, "Contacts")
        XCTAssertEqual(model.items.map(\.title), ["Chats", "Contacts", "Calls"])
        XCTAssertEqual(model.items.map(\.isSelected), [false, true, false])

        let unlabeled = try root(#"Segments(titles: ["Chats", "Contacts"], selected: 0)"#)
        XCTAssertNil(LoomSegmentAccessibility(of: unlabeled).groupLabel)
    }
}
