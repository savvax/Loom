@testable import LoomDesktop
@testable import LoomRenderer
import LoomCompiler
import LoomCore
import XCTest

final class ElasticEdgeTests: ScreenTestCase {
    private let point = CGPoint(x: 100, y: 50)
    private var now = 0.0

    override func setUp() { hold(Screen.endsScrollAtRest, false) { Screen.endsScrollAtRest = $0 } }

    private func open(_ source: String, rightToLeft: Bool = false) throws -> Screen {
        let screen = try make(source, rightToLeft: rightToLeft)
        now = 0
        screen.clock.uptime = { [unowned self] in self.now }
        frame(screen, after: 0)
        return screen
    }

    private func frame(_ screen: Screen, after seconds: Double) {
        now += seconds
        screen.frame(size, scale: 1, time: now)
    }

    private func pull(_ screen: Screen, _ dy: Double, dx: Double = 0, precise: Bool = true) {
        now += 0.01
        screen.scroll(point, dx: dx, dy: dy, precise: precise)
        frame(screen, after: 0.01)
    }

    private func list(_ screen: Screen) throws -> Element { try XCTUnwrap(find(screen, "list")) }

    private func offset(_ screen: Screen) throws -> CGFloat { try screen.shownOffset(of: list(screen)).y }

    private func stretch(_ drag: Double, in height: Double = 200) -> CGFloat { CGFloat((1 - 1 / (drag * 0.075 / height + 1)) * height).rounded(.down) }

    private func page(_ height: Int, _ modifiers: String = "") -> String {
        "ScrollView { Rect().frame(width: 200, height: \(height)) }\(modifiers).id(\"list\").frame(width: 200, height: 200)"
    }

    func testAPullToRefreshReadsTheOffset() throws {
        let screen = try open("""
        state y = 0
        state refreshed = 0
        VStack(spacing: 0) {
            Text("\\(refreshed)").id("count").frame(height: 20)
            ScrollView(offset: $y) { Rect().frame(width: 200, height: 1000) }.elastic("top").id("list").grow()
        }.onChange(of: y < -30) { if y < -30 { refreshed += 1 } }
        """)
        for _ in 0..<15 { pull(screen, 40) }
        frame(screen, after: 0.1)
        XCTAssertLessThan(try offset(screen), -30)
        XCTAssertEqual(find(screen, "count")?.style.text, "1")
        XCTAssertTrue(screen.lift())
        for _ in 0..<15 { frame(screen, after: 0.1) }
        XCTAssertEqual(try offset(screen), 0)
        XCTAssertEqual(find(screen, "count")?.style.text, "1")
    }

    func testAFastLiftAndAStillLiftReturnFromTheEdgeDifferently() throws {
        func release(_ velocity: CGFloat) throws -> CGFloat {
            let screen = try open(page(1000)), window = HostWindow(id: 42)
            window.screen = screen
            for _ in 0..<6 { pull(screen, 50) }
            XCTAssertTrue(window.lift(velocity: CGPoint(x: 0, y: velocity)))
            frame(screen, after: 0.04)
            let position = try offset(screen)
            for _ in 0..<15 { frame(screen, after: 0.1) }
            XCTAssertEqual(try offset(screen), 0)
            return position
        }
        XCTAssertLessThan(try release(-2500), try release(0))
    }

    func testAnEmbeddedScreenStretchesItsOwnList() throws {
        let window = try open("Media(\"screen:child\").fillWidth().fillHeight()"), child = try open(page(1000))
        window.embedded = { _ in child }
        frame(window, after: 0.1)
        pull(window, 100)
        XCTAssertEqual(try offset(child), -stretch(100), accuracy: 0.01)
        XCTAssertTrue(window.lift())
        for _ in 0..<15 { frame(window, after: 0.1) }
        XCTAssertEqual(try offset(child), 0)
    }
}
