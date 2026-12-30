import AppKit
import XCTest
@testable import LoomCompiler
@testable import LoomCore
@_spi(LoomTools) @testable import LoomUI

final class ScrollMediaOrderTests: LoomUITestCase {
    private var media: [String: EmptyControl] = [:]

    override func tearDown() {
        media = [:]
        super.tearDown()
    }

    private static func rows(_ content: String, modifier: String = "", state: String = "", alignment: String = "bottomTrailing") -> String {
        #"""
        state rows = [1, 2, 3]
        \#(state)
        ScrollView(anchor: .bottom) {
            List(spacing: 0) {
                for r in rows key r {
                    ZStack(alignment: .\#(alignment)) {
                        Media("photo:\(r)").frame(width: 200, height: 120).id("m\(r)")
                        \#(content)
                    }\#(modifier).frame(height: 130).fillWidth().id("row\(r)")
                }
            }
        }
        """#
    }

    private static let pill = ##"Rect().frame(width: 40, height: 18).background("#ff0000").margin(6).id("pill\(r)")"##
    private static func box(_ id: String, x: Int, y: Int) -> String {
        ##"Rect().frame(width: 40, height: 18).background("#ff0000").offset(x: \##(x), y: \##(y)).id("\##(id)\(r)")"##
    }

    private func makeView(_ source: String, follow: Bool = true, native: Bool = false, lifts: Bool = true, inScrolls: Bool = false, hosts: Bool = true, rows: [Int]? = nil) throws -> LoomView {
        let frame = NSRect(x: 0, y: 0, width: 300, height: 400)
        let view = LoomView(document: try Document(data: LoomCompiler.compile(source).encoded()), frame: frame)
        view.aboveNativesInScrolls = inScrolls
        view.hostedViewsFollowScroll = native
        view.mediaFollowsScroll = follow
        view.liftsContentOverMedia = lifts
        if hosts {
            view.media = { [weak self] e, _ in
                let control = EmptyControl()
                control.view.wantsLayer = true
                control.view.layer?.backgroundColor = CGColor(red: 0, green: 0, blue: 1, alpha: 1)
                self?.media[e.style.image] = control
                return control
            }
        }
        keepWindow(view, frame: frame, deferred: true)
        if let rows { view.runtime.set("rows", .list(rows.map { .int($0) })) }
        update(view)
        return view
    }

    private func update(_ view: LoomView) {
        view.updateNow()
        CATransaction.flush()
    }

    private func set(_ view: LoomView, _ name: String, _ value: Value) {
        view.runtime.set(name, value)
        update(view)
    }

    private func hit(_ view: LoomView, _ p: CGPoint) -> NSView? { view.hitTest(view.convert(p, to: view.superview)) }

    private func isOver(_ view: LoomView, _ id: String, file: StaticString = #filePath, line: UInt = #line) throws -> Bool {
        let rect = view.rect(of: try XCTUnwrap(view.element(id: id), id, file: file, line: line)), p = CGPoint(x: rect.midX, y: rect.midY)
        let pixels = try picture(of: XCTUnwrap(view.layer), view.bounds, scale: 1, bytesPerRow: 1200), at = Int(p.y) * 1200 + Int(p.x) * 4
        let isRed = pixels[at] > 200 && pixels[at + 2] < 80
        XCTAssertNotEqual(isRed, pixels[at + 2] > 200, "\(id) shows either its own color or the media's: \(Array(pixels[at..<(at + 4)]))", file: file, line: line)
        XCTAssertEqual(hit(view, p) === view, isRed, "\(id) takes the click where it is on top", file: file, line: line)
        return isRed
    }

    private func assertNoPlane(_ view: LoomView, _ message: String = "", file: StaticString = #filePath, line: UInt = #line) {
        XCTAssertTrue(view.rustPage?.isLive == true, message, file: file, line: line)
        XCTAssertFalse(view.rustPage?.hasUpperPlane == true, message, file: file, line: line)
        XCTAssertNil(view.raisedView, message, file: file, line: line)
    }

    func testContentDeclaredAfterMediaDrawsAboveItInsideAScroll() throws {
        for native in [false, true] {
            let view = try makeView(Self.rows(Self.pill), native: native)
            for r in 1...3 { XCTAssertTrue(try isOver(view, "pill\(r)")) }
        }
    }

    func testContentWrappedInAConditionalIsLiftedByItsOwnViews() throws {
        for native in [false, true] {
            let view = try makeView(Self.rows("if r != 2 { \(Self.pill) }"), native: native)
            for r in [1, 3] { XCTAssertTrue(try isOver(view, "pill\(r)")) }
            XCTAssertNil(view.element(id: "pill2"))
            set(view, "rows", .list([.int(1)]))
            XCTAssertTrue(try isOver(view, "pill1"))
        }
    }

    func testTheLiftedPillKeepsItsLayoutRect() throws {
        let view = try makeView(Self.rows(Self.pill))
        for r in 1...3 {
            let pill = try XCTUnwrap(view.element(id: "pill\(r)"))
            let photo = try XCTUnwrap(view.element(id: "m\(r)"))
            XCTAssertEqual(view.rect(of: pill), view.frameInRoot(pill))
            XCTAssertTrue(view.rect(of: photo).intersects(view.rect(of: pill)))
        }
    }

    func testContentThatDoesNotOverlapMediaStaysInTheScrollContent() throws {
        assertNoPlane(try makeView(#"""
        state rows = [1, 2, 3]
        ScrollView {
            List(spacing: 0) {
                for r in rows key r {
                    VStack(spacing: 0) {
                        Rect().frame(height: 10).fillWidth().background(.accent)
                        Media("photo:\(r)").frame(width: 200, height: 120)
                        Rect().frame(height: 20).fillWidth().background(.accent)
                    }
                }
            }
        }
        """#))
    }

    func testRowsOfOneMediaAndPagesWithoutHostedMediaGetNoPlane() throws {
        let view = try makeView(#"""
        ScrollView(anchor: .bottom) {
            List(spacing: 0) {
                for r in range(8) key r { Media("row:\(r)").frame(height: 50).fillWidth() }
            }
        }
        """#)
        view.scroll(try XCTUnwrap(view.firstScroll()), by: -20)
        CATransaction.flush()
        assertNoPlane(view)
        assertNoPlane(try makeView(Self.rows(Self.pill), hosts: false))
    }

    func testLiftedContentMovesWithTheScroll() throws {
        let view = try makeView(Self.rows(Self.pill), rows: Array(1...6))
        let before = view.rect(of: try XCTUnwrap(view.element(id: "pill5")))
        view.scroll(try XCTUnwrap(view.firstScroll()), by: -10)
        CATransaction.flush()
        XCTAssertEqual(abs(view.rect(of: try XCTUnwrap(view.element(id: "pill5"))).minY - before.minY), 10)
        XCTAssertTrue(try isOver(view, "pill5"))
    }

    func testExplicitAboveNativesInsideAScrollTakesTheOptInRoute() throws {
        let source = Self.rows(Self.pill + ".aboveNatives()")
        XCTAssertFalse(try isOver(try makeView(source, lifts: false), "pill3"))
        XCTAssertTrue(try isOver(try makeView(source, lifts: false, inScrolls: true), "pill3"))
    }

    func testDocumentOrderAndExplicitAboveNativesShareTheRow() throws {
        let view = try makeView(Self.rows(Self.box("pill", x: 20, y: 20) + "\n" + Self.box("chip", x: 100, y: 20) + ".aboveNatives()", alignment: "topLeading"), inScrolls: true)
        for _ in 0..<2 {
            for r in 1...3 { XCTAssertTrue(try isOver(view, "pill\(r)") && isOver(view, "chip\(r)")) }
            update(view)
        }
    }

    func testLiftingNeedsTheScreenToOptIn() throws {
        for native in [false, true] {
            let view = try makeView(Self.rows(Self.pill), native: native, lifts: false)
            for r in 1...3 { XCTAssertFalse(try isOver(view, "pill\(r)")) }
            assertNoPlane(view)
        }
    }

    func testOptingInLaterLiftsTheContent() throws {
        let view = try makeView(Self.rows(Self.pill), lifts: false)
        for lifts in [false, true, false] {
            view.liftsContentOverMedia = lifts
            update(view)
            for r in 1...3 { XCTAssertEqual(try isOver(view, "pill\(r)"), lifts) }
        }
    }

    func testLiftingNeedsMediaThatFollowsTheScroll() throws {
        let view = try makeView(Self.rows(Self.pill), follow: false)
        XCTAssertFalse(try isOver(view, "pill1"))
        assertNoPlane(view)
    }

    func testASiblingHoldingMediaIsNeverLiftedAndContentAfterItIs() throws {
        let box = ##"ZStack { Media("thumb:\(r)").frame(width: 30, height: 30); Rect().frame(width: 10, height: 10).background("#ff0000").id("dot\(r)") }.background("#00ff00").offset(x: 60)"##
        let view = try makeView(Self.rows(box + "\n" + Self.box("pill", x: 120, y: 90), alignment: "topLeading"))
        for r in 1...3 {
            XCTAssertTrue(try isOver(view, "pill\(r)"), "content after every media of the level draws above them")
            XCTAssertTrue(try isOver(view, "dot\(r)"), "content after the media inside the sibling draws above it")
            let thumb = view.rect(of: try XCTUnwrap(view.element(id: "dot\(r)"))).insetBy(dx: -8, dy: -8)
            XCTAssertFalse(hit(view, thumb.origin) === view, "a sibling holding media is never lifted")
        }
    }

    func testContentBetweenTwoMediaIsNotLiftedOverTheLaterOne() throws {
        let thumb = #"Media("thumb:\(r)").frame(width: 60, height: 60).offset(x: 90, y: 50)"#
        let view = try makeView(Self.rows([Self.box("mid", x: 100, y: 60), thumb, Self.box("pill", x: 100, y: 90)].joined(separator: "\n"), alignment: "topLeading"))
        for r in 1...3 {
            XCTAssertFalse(try isOver(view, "mid\(r)"))
            XCTAssertTrue(try isOver(view, "pill\(r)"))
        }
    }

    func testLiftedContentDropsWhenALaterMediaOrABlockerAppears() throws {
        let late = #"if late { Media("late:\(r)").frame(width: 20, height: 20).offset(x: 260, y: 100) }"#
        let view = try makeView(Self.rows(Self.box("pill", x: 100, y: 60) + "\n" + late, modifier: ".pressScale(pressed ? 0.95 : 1)",
                                          state: "state late = false\nstate pressed = false", alignment: "topLeading"))
        XCTAssertTrue(try isOver(view, "pill2"))
        for flag in ["late", "pressed"] {
            for value in [true, false] {
                set(view, flag, .bool(value))
                XCTAssertEqual(try isOver(view, "pill2"), !value, flag)
            }
        }
    }

    func testContentUnderATransformedAncestorIsNotLifted() throws {
        for modifier in [".pressScale(0.95)", ".opacity(0.99)", ".scale(0.9)"] {
            let view = try makeView(Self.rows(Self.pill, modifier: modifier))
            for r in 1...3 { XCTAssertFalse(try isOver(view, "pill\(r)"), modifier) }
            assertNoPlane(view, modifier)
        }
    }

    func testRowsScrolledAwayDropTheirContentAndComeBack() throws {
        let view = try makeView(Self.rows(Self.pill), rows: Array(1...40))
        let scroll = try XCTUnwrap(view.firstScroll())
        for (offset, row) in [(scroll.maxScrollOffset, 40), (0, 1), (scroll.maxScrollOffset, 40)] {
            view.scroll(scroll, toOffset: offset, animated: false)
            update(view)
            let pill = try XCTUnwrap(view.element(id: "pill\(row)"))
            XCTAssertTrue(try isOver(view, "pill\(row)"))
            XCTAssertEqual(view.rect(of: pill), view.frameInRoot(pill))
        }
    }

    func testRecycledRowsLeaveNothingOverTheMedia() throws {
        let view = try makeView(Self.rows(Self.pill), rows: Array(1...40)), scroll = try XCTUnwrap(view.firstScroll())
        func pixels() throws -> [UInt8] { Array(try picture(of: XCTUnwrap(view.layer), view.bounds, scale: 1, bytesPerRow: 1200)) }
        func leaves(_ layer: CALayer) -> Int { layer.sublayers.map { $0.reduce(0) { $0 + leaves($1) } } ?? 1 }
        let before = try pixels()
        for offset in stride(from: scroll.maxScrollOffset, through: 0, by: -250) + [scroll.maxScrollOffset] {
            view.scroll(scroll, toOffset: offset, animated: false)
            update(view)
            let mounted = (1...40).filter { view.element(id: "pill\($0)") != nil }.count
            XCTAssertLessThanOrEqual(leaves(try XCTUnwrap(view.rustPage?.snapshotPlanes?.upper)), mounted, "\(offset)")
        }
        XCTAssertTrue(try pixels() == before)
        set(view, "rows", .list([]))
        assertNoPlane(view)
    }

    func testLiftedContentIsAboveMediaDeclaredAfterTheScroll() throws {
        let view = try makeView(##"""
        ZStack(alignment: .topLeading) {
            ScrollView {
                ZStack {
                    Media("photo").frame(width: 200, height: 120)
                    Rect().frame(width: 40, height: 18).background("#ff0000").id("pill")
                }
            }
            Media("cover").frame(width: 300, height: 400)
        }
        """##)
        XCTAssertNotNil(media["cover"])
        XCTAssertTrue(try isOver(view, "pill"))
    }

    func testLiftedContentOutsideItsScrollIsCutAndLeavesClicksToTheViewThere() throws {
        let view = try makeView(##"""
        VStack(spacing: 0) {
            Media("top").frame(width: 300, height: 100)
            ScrollView {
                VStack(alignment: .leading, spacing: 0) {
                    ZStack(alignment: .topLeading) {
                        Media("photo").frame(width: 200, height: 120)
                        Rect().frame(width: 40, height: 18).background("#ff0000").id("pill")
                    }
                    Spacer().frame(width: 300, height: 600)
                }
            }.frame(width: 300, height: 300)
        }
        """##)
        let scroll = try XCTUnwrap(view.firstScroll()), top = try XCTUnwrap(media["top"]?.view)
        XCTAssertTrue(try isOver(view, "pill"))
        for (offset, y) in [(9.0, 95), (60, 49)] {
            view.scroll(scroll, toOffset: offset, animated: false)
            update(view)
            let pixels = try picture(of: XCTUnwrap(view.layer), view.bounds, scale: 1, bytesPerRow: 1200), at = y * 1200 + 20 * 4
            XCTAssertEqual(view.rect(of: try XCTUnwrap(view.element(id: "pill"))), CGRect(x: 0, y: 100 - offset, width: 40, height: 18))
            XCTAssertGreaterThan(pixels[at + 2], 200)
            XCTAssertTrue(hit(view, CGPoint(x: 20, y: y)) === top, "\(offset)")
            if offset == 9 { XCTAssertTrue(hit(view, CGPoint(x: 20, y: 104)) === view) }
        }
    }

    func testLiftedContentFollowsRowShifts() throws {
        let view = try makeView(Self.rows(Self.pill).replacingOccurrences(of: "(anchor: .bottom)", with: ""), rows: [1, 2])
        let before = view.rect(of: try XCTUnwrap(view.element(id: "pill1")))
        set(view, "rows", .list([0, 1, 2].map { .int($0) }))
        XCTAssertEqual(view.rect(of: try XCTUnwrap(view.element(id: "pill1"))).minY - before.minY, 130, accuracy: 0.5)
        for r in 0...2 { XCTAssertTrue(try isOver(view, "pill\(r)")) }
    }

    func testClicksOnThePillReachLoomAndTheRestReachesTheMedia() throws {
        let view = try makeView(Self.rows(Self.pill))
        let photo = view.rect(of: try XCTUnwrap(view.element(id: "m3")))
        XCTAssertTrue(try isOver(view, "pill3"))
        XCTAssertTrue(hit(view, CGPoint(x: photo.minX + 10, y: photo.minY + 10)) === media["photo:3"]?.view)
    }

    func testMediaAddedLaterStaysBelowTheLiftedContent() throws {
        let view = try makeView(Self.rows(Self.pill), rows: [1])
        set(view, "rows", .list([.int(1), .int(2), .int(3)]))
        for r in 1...3 { XCTAssertTrue(try isOver(view, "pill\(r)")) }
    }

    func testRemovingTheLiftedContentRemovesItsLayers() throws {
        let view = try makeView(Self.rows(Self.pill))
        XCTAssertTrue(view.rustPage?.hasUpperPlane == true)
        set(view, "rows", .list([]))
        XCTAssertFalse(view.rustPage?.hasUpperPlane == true)
    }

    func testTheSnapshotIncludesLiftedContent() throws {
        let view = try makeView(Self.rows(##"Rect().frame(width: 300, height: 130).background("#ff0000").id("pill\(r)")"##))
        let rep = try XCTUnwrap(NSBitmapImageRep(data: try XCTUnwrap(view.snapshotPNG(scale: 1))))
        let rect = view.rect(of: try XCTUnwrap(view.element(id: "pill3")))
        let c = try XCTUnwrap(rep.colorAt(x: Int(rect.midX), y: Int(rect.midY))?.usingColorSpace(.sRGB))
        XCTAssertGreaterThan(c.redComponent, 0.9)
        XCTAssertLessThan(c.greenComponent, 0.3)
    }
}
