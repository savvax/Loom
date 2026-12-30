import AppKit
import XCTest
@testable import LoomCompiler
@testable import LoomCore
@_spi(LoomTools) @testable import LoomUI

final class WindowFollowingBackdropTests: LoomUITestCase {
    private func makeView(_ modifier: String, material: String = "light") throws -> (view: LoomView, window: NSWindow) {
        let source = "VStack { ZStack {}.frame(width: 100, height: 40).backdrop(material: \"\(material)\"\(modifier)).id(\"m\") }"
        let view = try loomView(source, width: 200, height: 100)
        view.trust = .app
        let window = keepWindow(view, frame: NSRect(x: 0, y: 0, width: 200, height: 100), style: [.titled], deferred: true)
        view.updateNow()
        return (view, window)
    }

    private func material(_ view: LoomView) throws -> LoomMaterial {
        let layer = try XCTUnwrap(view.element(id: "m")?.renderObject as? LoomLayer)
        return try XCTUnwrap(layer.surface?.material)
    }

    func testTheInactiveTemplateIsCapturedSeparatelyFromTheActiveOne() throws {
        for raw in [LoomMaterialTemplates.lightRaw, LoomMaterialTemplates.darkRaw, LoomMaterialTemplates.appearanceBasedRaw] {
            let active = LoomMaterialKey(material: raw, dark: false, reduced: false)
            let inactive = LoomMaterialKey(material: raw, dark: false, reduced: false, inactive: true)
            XCTAssertNotEqual(active, inactive)
            XCTAssertNotNil(LoomMaterialTemplates.data(active), "active \(raw)")
            XCTAssertNotNil(LoomMaterialTemplates.data(inactive), "inactive \(raw)")
            XCTAssertNotNil(LoomMaterialTemplates.cache[active])
            XCTAssertNotNil(LoomMaterialTemplates.cache[inactive])
        }
    }

    func testAMaterialWithoutTheFieldIgnoresTheWindowState() throws {
        let (view, _) = try makeView("")
        let m = try material(view)
        XCTAssertFalse(m.followsWindow)
        XCTAssertEqual(m.key?.inactive, false)
        view.renderer.setWindowInactive(true)
        XCTAssertEqual(m.key?.inactive, false)
        view.updateNow()
        XCTAssertEqual(try material(view).key?.inactive, false)
    }

    func testAFollowingMaterialSwitchesTemplatesWhenTheWindowStateChanges() throws {
        let (view, window) = try makeView(", followsWindow: true")
        XCTAssertFalse(window.isKeyWindow)
        let m = try material(view)
        XCTAssertTrue(m.followsWindow)
        XCTAssertEqual(m.key?.inactive, true)
        let inactive = try XCTUnwrap(m.backdrop)
        XCTAssertNotNil(inactive.superlayer)
        view.renderer.setWindowInactive(false)
        XCTAssertEqual(m.key?.inactive, false)
        let active = try XCTUnwrap(m.backdrop)
        XCTAssertFalse(active === inactive)
        XCTAssertNil(inactive.superlayer)
        XCTAssertNotNil(active.superlayer)
        view.renderer.setWindowInactive(false)
        XCTAssertTrue(m.backdrop === active)
        view.renderer.setWindowInactive(true)
        XCTAssertEqual(m.key?.inactive, true)
        XCTAssertFalse(m.backdrop === active)
    }

    func testTheInactiveCloneIsDrawnAndSizedWithTheElement() throws {
        let (view, _) = try makeView(", followsWindow: true")
        let m = try material(view)
        XCTAssertEqual(m.key?.inactive, true)
        let drawn = try XCTUnwrap(m.backdrop)
        XCTAssertNotNil(drawn.superlayer)
        XCTAssertEqual(drawn.bounds.size, CGSize(width: 100, height: 40))
        XCTAssertFalse((drawn.sublayers ?? []).isEmpty)
    }

    func testAnUncapturableInactiveTemplateFallsBackToTheActiveOne() throws {
        let inactiveKey = LoomMaterialKey(material: LoomMaterialTemplates.lightRaw, dark: false, reduced: false, inactive: true)
        let saved = LoomMaterialTemplates.cache[inactiveKey]
        LoomMaterialTemplates.cache[inactiveKey] = nil
        LoomMaterialTemplates.missing.insert(inactiveKey)
        defer {
            LoomMaterialTemplates.missing.remove(inactiveKey)
            LoomMaterialTemplates.cache[inactiveKey] = saved
        }
        let (view, _) = try makeView(", followsWindow: true")
        let m = try material(view)
        XCTAssertEqual(m.key?.inactive, true)
        let drawn = try XCTUnwrap(m.backdrop)
        XCTAssertNotNil(drawn.superlayer)
        XCTAssertEqual(drawn.bounds.size, CGSize(width: 100, height: 40))
    }

    func testWindowStyleMaterialsDropTheDefaultTintWhileInactive() throws {
        let (view, _) = try makeView(", followsWindow: true", material: "window")
        let m = try material(view)
        XCTAssertEqual(m.key?.inactive, true)
        XCTAssertEqual(m.tint.backgroundColor?.alpha, 0)
        view.renderer.setWindowInactive(false)
        XCTAssertEqual(try XCTUnwrap(m.tint.backgroundColor).alpha, 0.2, accuracy: 0.001)
        view.renderer.setWindowInactive(true)
        XCTAssertEqual(m.tint.backgroundColor?.alpha, 0)
    }

    func testAMaterialCreatedWhileTheWindowIsInactiveStartsInactive() throws {
        let view = try loomView("""
        state on = false
        VStack { if on { ZStack {}.frame(width: 100, height: 40).backdrop(material: "light", followsWindow: true).id("m") } }
        """, width: 200, height: 100)
        view.trust = .app
        view.updateNow()
        view.renderer.setWindowInactive(true)
        view.runtime.set("on", .bool(true))
        view.updateNow()
        XCTAssertEqual(try material(view).key?.inactive, true)
        view.renderer.setWindowInactive(false)
        XCTAssertEqual(try material(view).key?.inactive, false)
    }

    func testTheViewDerivesTheStateFromItsWindow() throws {
        let (view, window) = try makeView(", followsWindow: true")
        XCTAssertFalse(window.isKeyWindow)
        XCTAssertTrue(view.renderer.windowInactive)
        keepWindow(view, frame: NSRect(x: 0, y: 0, width: 200, height: 100), deferred: true)
        view.syncWindowMaterials()
        XCTAssertFalse(view.renderer.windowInactive)
        XCTAssertEqual(try material(view).key?.inactive, false)
    }

    func testMainAndApplicationNotificationsResyncTheState() throws {
        let (view, window) = try makeView(", followsWindow: true")
        XCTAssertTrue(view.renderer.windowInactive)
        for (name, object) in [(NSWindow.didBecomeMainNotification, window as AnyObject?), (NSWindow.didResignMainNotification, window as AnyObject?), (NSApplication.didBecomeActiveNotification, nil), (NSApplication.didResignActiveNotification, nil)] {
            view.renderer.setWindowInactive(false)
            NotificationCenter.default.post(name: name, object: object)
            XCTAssertTrue(view.renderer.windowInactive, name.rawValue)
            XCTAssertEqual(try material(view).key?.inactive, true)
        }
    }

    func testGlassFollowsTheCurrentWindowAndStopsWatchingThePreviousOne() throws {
        let (view, window) = try makeView("")
        let group = LoomMetalGlassGroup(spacing: -1), glass = LoomMetalGlass(layer: LoomLayer())
        group.add(glass)
        let owner = CALayer()
        let renderer = view.renderer
        renderer.metalGlass.register(group, owner: owner)
        renderer.scheduleMetalGlass()
        defer { renderer.metalGlass.drop(owner: owner) }

        let center = NotificationCenter.default
        for change in [NSWindow.didBecomeKeyNotification, NSWindow.didResignKeyNotification,
                       NSWindow.didBecomeMainNotification, NSWindow.didResignMainNotification] {
            glass.look.keyWindow = true
            group.dirty = false
            center.post(name: change, object: window)
            XCTAssertFalse(glass.look.keyWindow)
            XCTAssertTrue(group.dirty)
        }

        window.contentView = nil
        XCTAssertTrue(glass.look.keyWindow)
        group.dirty = false
        center.post(name: NSWindow.didBecomeKeyNotification, object: window)
        XCTAssertFalse(group.dirty)

        let next = keepWindow(view, style: [.titled], deferred: true)
        XCTAssertFalse(glass.look.keyWindow)
        glass.look.keyWindow = true
        center.post(name: NSWindow.didResignMainNotification, object: window)
        XCTAssertTrue(glass.look.keyWindow)
        center.post(name: NSWindow.didResignMainNotification, object: next)
        XCTAssertFalse(glass.look.keyWindow)
    }

    func testGlassKeepsTheSnapshotKeyWhenTheHostDetaches() throws {
        let (view, window) = try makeView("")
        let group = LoomMetalGlassGroup(spacing: -1), glass = LoomMetalGlass(layer: LoomLayer())
        group.add(glass)
        let owner = CALayer()
        view.renderer.metalGlass.register(group, owner: owner)
        defer { view.renderer.metalGlass.drop(owner: owner) }
        hold(LoomMetalGlass.stillKey, false) { LoomMetalGlass.stillKey = $0 }
        glass.look.keyWindow = false
        group.dirty = false
        LoomView.withSoftwareSnapshot {
            window.contentView = nil
            XCTAssertFalse(glass.look.keyWindow)
            XCTAssertFalse(group.dirty)
        }
    }

    func testViewsOfAWindowShareTheWindowObserversAndLeaveThemWhenRemoved() throws {
        let (view, window) = try makeView(", followsWindow: true")
        let second = try loomView("VStack { ZStack {}.frame(width: 100, height: 40).backdrop(material: \"light\", followsWindow: true).id(\"m\") }", width: 200, height: 50)
        second.trust = .app
        view.addSubview(second)
        second.updateNow()
        XCTAssertEqual(LoomWindowActivity.shared.attachedViewCount(in: window), 2)
        view.renderer.setWindowInactive(false)
        second.renderer.setWindowInactive(false)
        NotificationCenter.default.post(name: NSWindow.didResignKeyNotification, object: window)
        XCTAssertTrue(view.renderer.windowInactive)
        XCTAssertTrue(second.renderer.windowInactive)
        let other = keepWindow(frame: NSRect(x: 0, y: 0, width: 200, height: 100), style: [.titled], deferred: true)
        view.renderer.setWindowInactive(false)
        NotificationCenter.default.post(name: NSWindow.didResignKeyNotification, object: other)
        XCTAssertFalse(view.renderer.windowInactive)
        second.removeFromSuperview()
        XCTAssertEqual(LoomWindowActivity.shared.attachedViewCount(in: window), 1)
        second.renderer.setWindowInactive(false)
        NotificationCenter.default.post(name: NSWindow.didResignKeyNotification, object: window)
        XCTAssertFalse(second.renderer.windowInactive)
        XCTAssertTrue(view.renderer.windowInactive)
    }

    func testARecycledMaterialStopsFollowing() throws {
        let (view, _) = try makeView(", followsWindow: true")
        let m = try material(view)
        XCTAssertEqual(view.renderer.followingMaterials.count, 1)
        view.renderer.recycleMaterial(m)
        XCTAssertEqual(view.renderer.followingMaterials.count, 0)
        XCTAssertFalse(m.followsWindow)
    }

    func testTheKeyIsUnchangedForEveryOtherCaller() {
        let key = LoomMaterialKey(material: LoomMaterialTemplates.appearanceBasedRaw, dark: false, reduced: true)
        XCTAssertFalse(key.inactive)
        XCTAssertEqual(key, LoomMaterialKey(material: LoomMaterialTemplates.appearanceBasedRaw, dark: false, reduced: true, inactive: false))
    }
}
