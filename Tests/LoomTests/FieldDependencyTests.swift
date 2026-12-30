import XCTest
@testable import LoomCompiler
@testable import LoomCore

final class FieldDependencyTests: XCTestCase {
    private func element(_ rt: LoomRustSession, _ id: String) -> Element? { rt.root.descendant(id: id) }

    func testAValueTooLongToHandOverLeavesTheOtherExpressionsAlone() throws {
        let rt = try loomRuntime("""
        state title = "old"
        state note = ""
        VStack { Text(title + "!").id("title") }
        """, trust: .app)
        rt.set("note", .string(String(repeating: "a", count: 1 << 20 + 1)))
        rt.set("title", .string("new"))
        _ = rt.flush()
        XCTAssertEqual(element(rt, "title")?.style.text, "new!")
    }

    private func selectorRuntime() throws -> LoomRustSession {
        return try loomRuntime("""
        state selected = ""
        state rows = []
        List {
            for row in rows key row.id {
                Rect().hidden(selected == row.group)
            }
        }
        """, trust: .app)
    }

    private func selectorRow(_ id: Int, group: Value) -> Value {
        .record(["id": .int(id), "group": group])
    }

    func testRemovingLastRowReleasesSelectorKey() throws {
        let rt = try selectorRuntime()
        let list = try XCTUnwrap(rt.lazyForEaches.first)
        weak var released: LoomParsedSpans?
        do {
            let group = LoomParsedSpans(plain: "retired")
            released = group
            rt.set("rows", .list([selectorRow(1, group: .spans(group))]))
            _ = rt.flush()
            _ = try XCTUnwrap(rt.realize(list, row: 0)?.children.first)
        }
        rt.unrealize(list, row: 0)
        rt.set("rows", .list([]))
        _ = rt.flush()
        withExtendedLifetime(rt) { XCTAssertNil(released) }
    }

    func testRebindingRowReleasesPreviousSelectorKey() throws {
        let rt = try selectorRuntime()
        let list = try XCTUnwrap(rt.lazyForEaches.first)
        weak var released: LoomParsedSpans?
        do {
            let group = LoomParsedSpans(plain: "previous")
            released = group
            rt.set("rows", .list([selectorRow(1, group: .spans(group))]))
            _ = rt.flush()
        }
        let rect = try XCTUnwrap(rt.realize(list, row: 0)?.children.first)
        rt.set("rows", .list([selectorRow(1, group: .string("current"))]))
        _ = rt.flush()
        XCTAssertTrue(rt.realize(list, row: 0)?.children.first === rect)
        XCTAssertNil(released)
        XCTAssertFalse(rect.style.hidden)
        rt.set("selected", .string("current"))
        _ = rt.flush()
        XCTAssertTrue(rect.style.hidden)
    }

    func testNaNSelectorDoesNotRetainRetiredRowOrPreventRebinding() throws {
        let rt = try selectorRuntime()
        let list = try XCTUnwrap(rt.lazyForEaches.first)
        rt.set("rows", .list([selectorRow(1, group: .double(.nan))]))
        _ = rt.flush()
        weak var retired = try XCTUnwrap(rt.realize(list, row: 0)?.children.first)
        rt.unrealize(list, row: 0)
        _ = rt.flush()
        XCTAssertNil(retired?.parent?.parent)
        let rect = try XCTUnwrap(rt.realize(list, row: 0)?.children.first)
        XCTAssertFalse(rect.style.hidden)
        rt.set("rows", .list([selectorRow(1, group: .double(7))]))
        _ = rt.flush()
        rt.set("selected", .double(7))
        _ = rt.flush()
        XCTAssertTrue(rect.style.hidden)
    }

    func testTogglingRepeatedDetailsAddsAndDropsTheirDependencies() throws {
        let rt = try loomRuntime("""
        state expanded = false
        state unit = "kg"
        VStack {
            for i in range(80) {
                if expanded { Text(str(i) + unit) }
            }
        }
        """, encoded: true)
        _ = rt.flush()
        let list = try XCTUnwrap(rt.root.children.first)
        XCTAssertEqual(list.children.count, 80)
        XCTAssertTrue(texts(list).isEmpty)
        rt.set("expanded", .bool(true))
        _ = rt.flush()
        rt.set("unit", .string("g"))
        _ = rt.flush()
        let labels = list.children.compactMap { $0.children.first?.children.first?.style.text }
        XCTAssertEqual(labels, (0..<80).map { "\($0)g" })
        rt.set("expanded", .bool(false))
        _ = rt.flush()
        XCTAssertTrue(texts(list).isEmpty)
    }

    func testMembershipSelectorOnBindUpdatesOnlyChangedRowsAndKeepsParkedPool() throws {
        let doc = try LoomCompiler.compile("""
        component Tile(it, selected = false) {
            ZStack {
                Text(it.name)
                if selected { Rect().id("sel") }
            }
        }
        state picked = []
        state items = []
        ScrollView {
            LazyGrid(columns: 4, spacing: 2) {
                for it in items key it.id {
                    Tile(it: it, selected: contains(picked, it.id))
                }
            }
        }
        """)
        let items = (0..<60).map { Value.record(["id": .int($0), "name": .string("n\($0)")]) }
        let rt = LoomRustSession(document: doc, initialState: ["items": .list(items)], trust: .app)
        let list = try XCTUnwrap(rt.lazyForEaches.first)
        for i in 0..<40 { _ = rt.realize(list, row: i) }
        _ = rt.flush()
        for i in 0..<10 { rt.unrealize(list, row: i) }
        _ = rt.flush()
        let before = rt.stats.evaluations
        rt.set("picked", .list([.int(15)]))
        _ = rt.flush()
        XCTAssertLessThan(rt.stats.evaluations - before, 15)
        XCTAssertNotNil(element(rt, "sel"))
        let reused = try XCTUnwrap(rt.realize(list, row: 45))
        _ = rt.flush()
        XCTAssertEqual(reused.key, .int(45))
        rt.set("picked", .list([.int(15), .int(45)]))
        _ = rt.flush()
        XCTAssertEqual(list.children.filter { row in
            func hasSel(_ e: Element) -> Bool { e.style.id == "sel" || e.children.contains(where: hasSel) }
            return hasSel(row)
        }.count, 2)
        rt.set("picked", .string("15"))
        _ = rt.flush()
        rt.set("picked", .list([]))
        _ = rt.flush()
        XCTAssertNil(element(rt, "sel"))
    }

    func testAParkedRowSeesASelectionThatChangedMeanwhileInsideItsInnerList() throws {
        let doc = try LoomCompiler.compile("""
        state picked = []
        state pressed = nil
        state items = []
        ScrollView {
            List {
                for it in items key it.id {
                    VStack {
                        for tag in it.tags {
                            let on = contains(picked, tag)
                            Text(on ? "on" : "off").opacity(pressed == tag ? 0.5 : 1)
                        }
                    }
                }
            }
        }
        """)
        let tags = Value.list([.string("a"), .string("b")])
        let items = (0..<4).map { Value.record(["id": .int($0), "tags": tags]) }
        let rt = LoomRustSession(document: doc, initialState: ["items": .list(items)], trust: .app)
        let list = try XCTUnwrap(rt.lazyForEaches.first)
        func texts(_ e: Element) -> [String] { (e.kind == .text ? ["\(e.style.text) \(e.style.opacity)"] : []) + e.children.flatMap(texts) }
        XCTAssertEqual(texts(try XCTUnwrap(rt.realize(list, row: 0))), ["off 1.0", "off 1.0"])
        _ = rt.flush()
        rt.unrealize(list, row: 0)
        _ = rt.flush()
        rt.set("picked", .list([.string("b")]))
        rt.set("pressed", .string("a"))
        _ = rt.flush()
        let reused = try XCTUnwrap(rt.realize(list, row: 1))
        _ = rt.flush()
        XCTAssertEqual(texts(reused), ["off 0.5", "on 1.0"])
        rt.set("picked", .list([.string("a")]))
        _ = rt.flush()
        XCTAssertEqual(texts(reused), ["on 0.5", "off 1.0"])
    }
}
