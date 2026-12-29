import AppKit
import XCTest
@testable import LoomCompiler
@testable import LoomCore
@testable import LoomUI

private final class ProjectedRow: LoomHostedControl, LoomSceneProjectedControl {
    let projectedView: LoomView

    init(_ document: Document) {
        projectedView = LoomView(document: document, frame: NSRect(x: 0, y: 0, width: 40, height: 40))
        super.init(projectedView)
    }

    override func update(_ element: Element, theme: LoomTheme, animated: Bool) {
        if projectedView.frame.size != element.frame.size { projectedView.setFrameSize(element.frame.size) }
        projectedView.updateNow()
    }
}

final class SceneProjectionTests: LoomUITestCase {
    private func makeView(follow: Bool) throws -> (LoomView, [ProjectedRow]) {
        let inner = try Document(data: LoomCompiler.compile(##"Rect().fill("#ff0000").frame(width: 40, height: 40)"##).encoded())
        let view = try loomView(#"""
        state rows = []
        ScrollView {
            List(spacing: 0) {
                for r in rows key r { HStack { Media("row:\(r)").frame(width: 40, height: 40).id("m\(r)") }.frame(height: 50).fillWidth() }
            }
        }
        """#, width: 300, height: 400, encoded: true)
        view.mediaFollowsScroll = follow
        view.hostedViewsFollowScroll = follow
        var made: [ProjectedRow] = []
        view.media = { _, _ in
            let row = ProjectedRow(inner)
            made.append(row)
            return row
        }
        keepWindow(view, frame: NSRect(x: 0, y: 0, width: 300, height: 400), deferred: true)
        view.runtime.set("rows", .list((1...20).map { .int($0) }))
        view.updateNow()
        CATransaction.flush()
        return (view, made)
    }

    func testFollowedLoomControlsDrawInsideTheScrollContent() throws {
        let (view, rows) = try makeView(follow: true)
        XCTAssertFalse(rows.isEmpty)
        let content = try XCTUnwrap((view.firstScroll()?.renderObject as? ScrollLayer)?.content)
        for row in rows {
            let plane = try XCTUnwrap(view.sceneProjection(of: row.projectedView))
            XCTAssertTrue(plane.superlayer === content)
            XCTAssertTrue(row.projectedView.content.superlayer === plane)
            XCTAssertEqual(plane.frame, row.view.frame)
        }
        let first = try XCTUnwrap(rows.first)
        let before = try XCTUnwrap(view.sceneProjection(of: first.projectedView)).frame
        view.scroll(try XCTUnwrap(view.firstScroll()), by: 30)
        view.updateNow()
        CATransaction.flush()
        if let plane = view.sceneProjection(of: first.projectedView) {
            XCTAssertEqual(plane.frame, before)
            XCTAssertTrue(plane.superlayer === content)
        }

        let screen = try XCTUnwrap(view.layer)
        let red = rows.compactMap { row -> CGRect? in
            guard let plane = view.sceneProjection(of: row.projectedView) else { return nil }
            let rect = plane.convert(plane.bounds, to: screen)
            return rect.intersects(screen.bounds) && !plane.isHidden ? rect : nil
        }
        let shown = rows.compactMap { row -> CGRect? in
            let rect = row.view.convert(row.view.bounds, to: view)
            return rect.intersects(view.bounds) && !row.view.isHidden ? rect : nil
        }
        XCTAssertFalse(red.isEmpty)
        XCTAssertEqual(Set(red.map { $0.origin.y.rounded() }), Set(shown.map { $0.origin.y.rounded() }))

        view.runtime.set("rows", .list([]))
        view.updateNow()
        CATransaction.flush()
        for row in rows {
            XCTAssertNil(view.sceneProjection(of: row.projectedView))
            XCTAssertTrue(row.projectedView.content.superlayer === row.projectedView.layer)
        }
    }

    func testAProjectedControlKeepsTheRoundedClipOfItsTile() throws {
        let inner = try Document(data: LoomCompiler.compile(##"Rect().fill("#ff0000").frame(width: 40, height: 40)"##).encoded())
        let view = try loomView("""
        state radius = 10
        ScrollView { VStack { ZStack { Media("tile").frame(width: 40, height: 40) }.frame(width: 40, height: 40).cornerRadius(radius).clip() } }
        """, width: 100, height: 100, encoded: true)
        view.mediaFollowsScroll = true
        view.hostedViewsFollowScroll = true
        let row = ProjectedRow(inner)
        view.media = { _, _ in row }
        keepWindow(view, deferred: true)
        view.updateNow()
        let plane = try XCTUnwrap(view.sceneProjection(of: row.projectedView))
        XCTAssertTrue(plane.masksToBounds && plane.cornerRadius == 10 && plane.mask == nil)
        XCTAssertNil(row.view.layer?.mask)
        view.runtime.set("radius", .int(6))
        view.updateNow()
        XCTAssertEqual(plane.cornerRadius, 6)
    }

    func testControlsOutsideAFollowedScrollKeepTheirOwnLayers() throws {
        let (view, rows) = try makeView(follow: false)
        XCTAssertFalse(rows.isEmpty)
        for row in rows {
            XCTAssertNil(view.sceneProjection(of: row.projectedView))
            XCTAssertTrue(row.projectedView.content.superlayer === row.projectedView.layer)
        }
    }
}
