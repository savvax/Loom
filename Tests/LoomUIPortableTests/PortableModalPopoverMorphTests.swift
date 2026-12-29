#if LOOM_PORTABLE
import Foundation
import LoomCompiler
import LoomCore
import LoomCoreAnimation
@testable import LoomNavigation
@testable import LoomUI
import XCTest

final class PortableModalPopoverMorphTests: HeldMotionTestCase {
    private typealias SourceView = TestMorphSourceView
    private typealias LiveLandingSource = TestLiveLandingSource
    private typealias TrackedPage = TestTrackedPage
    override var motionSteps: Int { 20 }

    private let window = LoomPresentedWindow(size: CGSize(width: 320, height: 240))
    private var root: LoomHostView { window.root }
    private var savedReduceMotion = LoomModalView.reduceMotion
    private var savedMorphReduceMotion = LoomModalMorph.reduceMotion

    override func setUp() {
        super.setUp()
        savedReduceMotion = LoomModalView.reduceMotion
        savedMorphReduceMotion = LoomModalMorph.reduceMotion
        LoomModalView.reduceMotion = { false }
        LoomModalMorph.reduceMotion = { false }
        LoomModalView.stack = ModalStack()
        LoomModalMorphContext.clear()
        LoomPortableInput.shared.isActive = true
        window.isKeyWindow = true
    }

    override func tearDown() {
        for view in root.subviews { view.removeFromSuperview() }
        LoomModalView.stack = ModalStack()
        LoomModalView.reduceMotion = savedReduceMotion
        LoomModalMorph.reduceMotion = savedMorphReduceMotion
        LoomModalMorphContext.clear()
        pass(2)
        super.tearDown()
    }

    private func page(_ source: String = "Rect().fill(.background)", frame: CGRect = CGRect(x: 0, y: 0, width: 320, height: 240)) throws -> LoomView {
        LoomView(document: try LoomCompiler.compile(source), frame: frame, trust: .app)
    }

    private func host(_ view: LoomView) {
        view.autoresizingMask = [.width, .height]
        view.frame = root.bounds
        root.addSubview(view)
        view.updateNow()
    }

    private func bubble(in modal: LoomModalView) -> LoomNativeContainerView? {
        modal.subviews.compactMap { $0 as? LoomNativeContainerView }.first
    }

    private func pictureLayer(in modal: LoomModalView) -> SimpleLayer? {
        bubble(in: modal)?.subviews.compactMap { ($0 as? LoomLayerView)?.hosted }.first { $0.contents != nil }
    }

    func testPopoverLocationFollowsItsElementAndEndsWithItOrItsWindow() throws {
        let source = try page("""
        state shown = true
        state y = 200
        ZStack(alignment: .topLeading) {
            if shown { Rect().fill(.accent).frame(width: 20, height: 20).offset(x: 10, y: y).id("target") }
        }.background(.accent).fillWidth().fillHeight()
        """)
        host(source)
        XCTAssertNil(source.popoverLocation("missing"))
        let held = try XCTUnwrap(source.popoverLocation("target"))
        XCTAssertEqual(held(), CGRect(x: 10, y: 200, width: 20, height: 20))
        source.runtime.set("y", .int(10))
        source.updateNow()
        XCTAssertEqual(held(), CGRect(x: 10, y: 10, width: 20, height: 20))
        source.isHidden = true
        XCTAssertNil(held())
        source.isHidden = false
        XCTAssertNotNil(held())
        source.runtime.set("shown", .bool(false))
        source.updateNow()
        XCTAssertNil(held())
        source.runtime.set("shown", .bool(true))
        source.updateNow()
        XCTAssertNil(held())
        let again = try XCTUnwrap(source.popoverLocation("target"))
        XCTAssertNotNil(again())
        source.removeFromSuperview()
        root.addSubview(source)
        XCTAssertNil(again())
    }

    func testPopoverLocationIsOnlyTheVisiblePartOfAScrolledAnchor() throws {
        let source = try page("""
        ZStack(alignment: .topLeading) {
            ScrollView {
                VStack(spacing: 0) {
                    Rect().frame(width: 20, height: 20).id("target")
                    Rect().frame(width: 20, height: 240)
                }
            }.frame(width: 100, height: 80).offset(x: 60, y: 80).id("list")
        }.fillWidth().fillHeight()
        """)
        host(source)
        let list = try XCTUnwrap(source.element(id: "list"))
        let held = try XCTUnwrap(source.popoverLocation("target"))
        let top = source.rect(of: list).minY
        XCTAssertEqual(held()?.midY, top + 10)
        source.scroll(list, by: 10)
        XCTAssertEqual(held()?.midY, top + 5)
        source.scroll(list, by: 20)
        XCTAssertNil(held())
        XCTAssertNil(source.popoverLocation("target"))
        source.scroll(list, by: -30)
        XCTAssertNotNil(source.popoverLocation("target"))
    }

    func testPopoverLocationFollowsSingleStepWindowResizes() throws {
        for width in [160, 600] as [CGFloat] {
            let source = try page("""
            HStack { Spacer(); Rect().frame(width: 40, height: 20).id("target") }.fillWidth()
            """)
            window.setFrame(CGRect(x: 0, y: 0, width: 320, height: 240), display: true)
            host(source)
            let held = try XCTUnwrap(source.popoverLocation("target"))
            window.setFrame(CGRect(x: 0, y: 0, width: width, height: 240), display: true)
            RunLoop.current.run(until: Date().addingTimeInterval(0.05))
            XCTAssertEqual(held()?.maxX, width)
            source.removeFromSuperview()
        }
    }

    func testAModalWithoutADimStillBlocksTheWindowBehindIt() throws {
        let source = try page()
        host(source)
        var backgroundPresses = 0
        source.onHostPrimaryPointer = { event, _ in
            if event.eventKind == .primaryDown { backgroundPresses += 1 }
            return true
        }
        let modal = LoomModalView.present(try page(), size: CGSize(width: 112, height: 80), in: root, style: .init(dim: nil), appear: .alpha, animated: false)
        let outside = CGPoint(x: 300, y: 220)
        XCTAssertTrue(window.send(HostEvent(.scroll, in: window, at: outside)))
        XCTAssertTrue(window.send(HostEvent(.primaryDown, in: window, at: outside)))
        XCTAssertTrue(window.send(HostEvent(.primaryUp, in: window, at: outside)))
        XCTAssertEqual(backgroundPresses, 0)
        XCTAssertTrue(modal.isClosing)
        pass(0.5)
    }

    func testModalMorphsFromSourceRetargetsOnResizeAndReturnsToMovedSource() throws {
        window.setFrame(CGRect(x: 0, y: 0, width: 800, height: 600), display: true)
        let source = SourceView(frame: CGRect(x: 40, y: 500, width: 80, height: 30))
        source.backgroundColor = .black
        source.morphCornerRadius = 8
        source.morphCorners = [.layerMinXMinYCorner]
        root.addSubview(source)
        let page = TrackedPage(frame: CGRect(x: 0, y: 0, width: 300, height: 200))
        let style = LoomModalView.Style(background: .white, border: .black, cornerRadius: 12)
        let modal = LoomModalView.present(page, size: CGSize(width: 300, height: 200), in: root, style: style, morphFrom: { [weak source] in source })
        XCTAssertEqual(source.alphaValue, 0)
        XCTAssertEqual(source.holds, [true])
        XCTAssertTrue(modal.containerView.isHidden)
        let openingBubble = try XCTUnwrap(bubble(in: modal))
        XCTAssertEqual(openingBubble.frame, source.frame)
        XCTAssertEqual(openingBubble.cornerRadius, 8)
        XCTAssertNotNil(pictureLayer(in: modal))
        window.makeFirstResponder(page)
        pass(0.08, steps: 4)
        modal.resize(CGSize(width: 360, height: 240), animated: true)
        pass(1.5)
        XCTAssertFalse(modal.containerView.isHidden)
        XCTAssertNil(bubble(in: modal))
        XCTAssertEqual(modal.containerFrame, CGRect(x: 219, y: 179, width: 362, height: 242))
        XCTAssertEqual(page.windowMoves, 1)
        XCTAssertTrue(window.firstResponder === page)
        XCTAssertEqual(source.alphaValue, 0)

        source.setFrameOrigin(CGPoint(x: 500, y: 80))
        var closed = false
        modal.close { closed = true }
        XCTAssertTrue(modal.containerView.isHidden)
        let closingBubble = try XCTUnwrap(bubble(in: modal))
        pass(1.5)
        XCTAssertEqual(closingBubble.frame, CGRect(x: 500, y: 80, width: 80, height: 30))
        pass(0.5)
        XCTAssertTrue(closed)
        XCTAssertNil(modal.superview)
        XCTAssertEqual(source.alphaValue, 1)
        XCTAssertEqual(source.holds, [true, false])
    }

    func testModalMorphContextSourceOwnerSnapshotAndReducedMotion() throws {
        window.setFrame(CGRect(x: 0, y: 0, width: 600, height: 400), display: true)
        let source = SourceView(frame: CGRect(x: 20, y: 30, width: 60, height: 24))
        source.backgroundColor = .black
        root.addSubview(source)

        let fromSource = LoomModalMorphContext.withSource({ source }) {
            LoomModalView.present(LoomHostView(frame: .zero), size: CGSize(width: 200, height: 120), in: root, style: .init(background: .white))
        }
        XCTAssertNotNil(bubble(in: fromSource))
        XCTAssertEqual(source.alphaValue, 0)
        fromSource.close(.noMorph)
        pass(0.5)
        XCTAssertEqual(source.alphaValue, 1)
        XCTAssertNil(fromSource.superview)
        XCTAssertFalse(LoomHostMotion.isRunning)

        let owner = LoomPresentationHost(frame: CGRect(x: 30, y: 40, width: 70, height: 28))
        owner.backgroundColor = .black
        root.addSubview(owner)
        LoomModalMorphContext.registerOwner(owner)
        let fromOwner = LoomModalView.present(LoomHostView(frame: .zero), size: CGSize(width: 200, height: 120), in: root, style: .init(background: .white))
        XCTAssertNotNil(bubble(in: fromOwner))
        XCTAssertEqual(owner.alphaValue, 0)
        fromOwner.close(.noneDelayed(0))
        XCTAssertEqual(owner.alphaValue, 1)
        XCTAssertFalse(LoomHostMotion.isRunning)

        let shot = try XCTUnwrap(LoomPixelImage.bgra(width: 4, height: 4, bytesPerRow: 16, pixels: [UInt8](repeating: 255, count: 64), space: LoomRasterSpace.sRGB))
        LoomModalMorphContext.register(image: shot, screenRect: CGRect(x: 10, y: 15, width: 40, height: 20))
        let alphaModal = LoomModalView.present(LoomHostView(frame: .zero), size: CGSize(width: 200, height: 120), in: root, style: .init(background: .white), appear: .alpha)
        XCTAssertNil(bubble(in: alphaModal))
        XCTAssertTrue(LoomModalMorphContext.hasSnapshot)
        alphaModal.close(.noneDelayed(0))

        let fromSnapshot = LoomModalView.present(LoomHostView(frame: .zero), size: CGSize(width: 200, height: 120), in: root, style: .init(background: .white), appear: .bottomToCenter)
        XCTAssertEqual(bubble(in: fromSnapshot)?.frame, CGRect(x: 10, y: 15, width: 40, height: 20))
        XCTAssertFalse(LoomModalMorphContext.hasSnapshot)
        fromSnapshot.close(.noneDelayed(0))

        LoomModalMorph.reduceMotion = { true }
        let reduced = LoomModalView.present(LoomHostView(frame: .zero), size: CGSize(width: 200, height: 120), in: root, style: .init(background: .white), morphFrom: { source })
        XCTAssertNil(bubble(in: reduced))
        XCTAssertFalse(reduced.containerView.isHidden)
        XCTAssertEqual(source.alphaValue, 1)
        reduced.close(.noneDelayed(0))
    }

    func testModalMorphLandsOnLiveSourceLayerAndReleasesMemory() throws {
        window.setFrame(CGRect(x: 0, y: 0, width: 600, height: 400), display: true)
        let live = LiveLandingSource(frame: CGRect(x: 20, y: 30, width: 50, height: 50))
        let landingLayer = try XCTUnwrap(live.morphLandingLayer)
        landingLayer.position = CGPoint(x: 25, y: 25)
        root.addSubview(live)
        weak var weakModal: LoomModalView?
        var closed = false
        do {
            let modal = LoomModalView.present(LoomHostView(frame: .zero), size: CGSize(width: 240, height: 160), in: root, style: .init(background: .white), morphFrom: { live })
            weakModal = modal
            pass(1.5)
            XCTAssertFalse(modal.containerView.isHidden)
            landingLayer.isHidden = true
            modal.close { closed = true }
            XCTAssertFalse(landingLayer.isHidden)
            pass(0.05, steps: 2)
            XCTAssertNotEqual(landingLayer.position, CGPoint(x: 25, y: 25))
            XCTAssertLessThan(modal.backgroundColor.alpha, 0.6)
            pass(1.5)
        }
        XCTAssertTrue(closed)
        XCTAssertEqual(landingLayer.position, CGPoint(x: 25, y: 25))
        XCTAssertEqual(live.alphaValue, 1)
        XCTAssertNil(weakModal)
    }
}
#endif
