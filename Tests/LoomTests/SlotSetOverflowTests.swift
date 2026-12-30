import XCTest
import LoomCompiler
import LoomCore

final class SlotSetOverflowTests: XCTestCase {
    func testRepeatedRowsOnlyUpdateForTheirOwnHighStateSlot() throws {
        let declarations = (0..<254).map { "state unused\($0) = 0" }.joined(separator: "\n")
        let source = declarations + "\n" + #"""
        state archived = 0
        state current = 0
        VStack {
            for i in range(8) key i {
                if i % 2 == 0 { Text("C\(current)") }
                else { Text("A\(archived)") }
            }
        }
        """#
        let document = try Document(data: LoomCompiler.compile(source, trust: .untrusted).encoded())
        let runtime = try XCTUnwrap(LoomHeadlessPage.open(document: document, trust: .untrusted))
        func lines() -> [String] { texts(runtime.root) }
        XCTAssertEqual(lines(), Array(repeating: ["C0", "A0"], count: 4).flatMap { $0 })
        _ = runtime.flush()
        runtime.set("current", .int(3))
        XCTAssertTrue(runtime.flush().needsLayout)
        XCTAssertEqual(lines(), Array(repeating: ["C3", "A0"], count: 4).flatMap { $0 })
        runtime.set("archived", .int(8))
        runtime.set("current", .int(4))
        XCTAssertTrue(runtime.flush().needsLayout)
        XCTAssertEqual(lines(), Array(repeating: ["C4", "A8"], count: 4).flatMap { $0 })
        XCTAssertNil(runtime.exceeded)
    }
}
