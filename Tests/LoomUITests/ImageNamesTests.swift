import AppKit
import XCTest
@testable import LoomCompiler
@testable import LoomCore
@testable import LoomUI

final class ImageNamesTests: XCTestCase {
    private var published: [String: CGImage] = [:]
    private var watched: [String] = []

    override func tearDown() {
        watched.forEach { LoomImageNames.unwatch($0) }
        watched = []
        published = [:]
        super.tearDown()
    }

    private func image(_ gray: CGFloat) -> CGImage {
        let ctx = CGContext(data: nil, width: 8, height: 8, bitsPerComponent: 8, bytesPerRow: 0, space: CGColorSpace(name: CGColorSpace.sRGB)!, bitmapInfo: CGImageAlphaInfo.premultipliedFirst.rawValue)!
        ctx.setFillColor(CGColor(gray: gray, alpha: 1))
        ctx.fill(CGRect(x: 0, y: 0, width: 8, height: 8))
        return ctx.makeImage()!
    }

    private func watch(_ name: String) {
        LoomImageNames.watch(name)
        watched.append(name)
    }

    private func makeView(_ source: String) throws -> LoomView {
        var theme = LoomTheme.light
        theme.images = { [weak self] in self?.published[$0] }
        return try rendered(source, width: 300, height: 300, theme: theme)
    }

    private func imageLayer(_ view: LoomView, _ id: String) throws -> ImageLayer {
        try XCTUnwrap(view.element(id: id)?.renderObject as? ImageLayer)
    }

    func testDimmedIconCompositesItsBackgroundAndImageTogether() throws {
        let name = "icon.\(UUID().uuidString)"
        published[name] = image(0.8)
        let view = try makeView("""
        ScrollView {
            List {
                for i in [1] key i {
                    HStack {
                        Image("\(name)").frame(width: 40, height: 40).padding(6)
                            .background(.accent).opacity(0.5).id("icon")
                    }
                }
            }
        }
        """)
        let layer = try imageLayer(view, "icon")
        XCTAssertEqual(layer.bounds.size, CGSize(width: 28, height: 28))
        XCTAssertNotNil(layer.backgroundColor)
        XCTAssertNotNil(layer.contents)
        XCTAssertEqual(layer.opacity, 0.5)
    }

    func testSymbolWeightRefreshesLayerFlatImageAndCheckboxPixels() throws {
        guard #available(macOS 11.0, *) else { return }
        let view = try makeView("""
        state heavy = false
        VStack { Image("star.fill").font(size: 18, weight: heavy ? "black" : "thin").frame(width: 28, height: 28).id("star") }
        """)
        let layer = try imageLayer(view, "star")
        func images() throws -> [CGImage] {
            let element = try XCTUnwrap(view.element(id: "star"))
            let checkbox = element.withStyle {
                ImageLayer.checkboxImage("star.fill", $0, element.effectiveFont, element.effectiveForeground, size: layer.bounds.size, theme: view.theme, scale: layer.contentsScale).0
            }
            let flat = ImageLayer.image(for: element, size: layer.bounds.size, theme: view.theme, scale: layer.contentsScale)
            return try [XCTUnwrap(layer.contents as! CGImage?), XCTUnwrap(flat), XCTUnwrap(checkbox)]
        }
        let light = try images()
        view.runtime.set("heavy", .bool(true))
        view.updateNow()
        let heavy = try images()
        XCTAssertTrue(try imageLayer(view, "star") === layer)
        for (a, b) in zip(light, heavy) {
            XCTAssertFalse(a === b)
            let before = try XCTUnwrap(a.dataProvider?.data)
            let after = try XCTUnwrap(b.dataProvider?.data)
            XCTAssertFalse(CFEqual(before, after))
        }
        view.runtime.set("heavy", .bool(false))
        view.updateNow()
        for (a, b) in zip(light, try images()) { XCTAssertTrue(a === b) }
    }

    func testArrivalRepaintsOnlyTheLayersShowingTheName() throws {
        let name = "dyn.\(UUID().uuidString).thumb"
        watch(name)
        let view = try makeView("""
        VStack {
            Image("\(name)").frame(width: 40, height: 40).id("a")
            Image("\(name)").frame(width: 20, height: 20).id("b")
            Rect().frame(width: 10, height: 10).background(.accent).id("c")
        }
        """)
        let a = try imageLayer(view, "a")
        let b = try imageLayer(view, "b")
        XCTAssertNil(a.contents)
        let passes = view.renderPasses
        let arrived = image(0.2)
        published[name] = arrived
        LoomImageNames.invalidate([name])
        XCTAssertTrue((a.contents as AnyObject?) === arrived)
        XCTAssertTrue((b.contents as AnyObject?) === arrived)
        XCTAssertTrue(try imageLayer(view, "a") === a, "the layer is updated in place")
        XCTAssertEqual(view.renderPasses, passes, "no render pass")
    }

    func testArrivalRepaintsASymbolFallbackImage() throws {
        let name = "dyn.\(UUID().uuidString).fallback"
        watch(name)
        let view = try makeView("VStack { Image(\"no.such.symbol\").symbol(fallback: \"\(name)\").frame(width: 40, height: 40).id(\"a\") }")
        let a = try imageLayer(view, "a")
        XCTAssertNil(a.contents)
        published[name] = image(0.2)
        LoomImageNames.invalidate([name])
        XCTAssertNotNil(a.contents)
    }

    func testAFullImageReplacesTheThumbnailWithoutABlankFrame() throws {
        let name = "dyn.\(UUID().uuidString).photo"
        watch(name)
        let thumb = image(0.3)
        published[name] = thumb
        let view = try makeView("VStack { Image(\"\(name)\").frame(width: 40, height: 40).id(\"a\") }")
        let a = try imageLayer(view, "a")
        XCTAssertTrue((a.contents as AnyObject?) === thumb)
        let full = image(0.7)
        published[name] = full
        LoomImageNames.invalidate([name])
        XCTAssertTrue((a.contents as AnyObject?) === full)
        XCTAssertNil(a.animation(forKey: "contents"))
    }

    func testUnwatchedNamesAreNotTracked() throws {
        let name = "dyn.\(UUID().uuidString).plain"
        let view = try makeView("VStack { Image(\"\(name)\").frame(width: 40, height: 40).id(\"a\") }")
        XCTAssertNil(LoomImageNames.layers[name])
        let a = try imageLayer(view, "a")
        let shown = a.contents as AnyObject?
        let arrived = image(0.5)
        published[name] = arrived
        LoomImageNames.invalidate([name])
        XCTAssertTrue((a.contents as AnyObject?) === shown, "only watched names repaint")
        XCTAssertFalse((a.contents as AnyObject?) === arrived)
    }

    func testInvalidatingNamesWithSeparatorsRefreshesOnlyThoseImagesAtEverySize() throws {
        let prefix = "photo.\(UUID().uuidString)"
        let name = prefix + "|large"
        let other = prefix + "|thumb"
        let first = image(0.2)
        let replacement = image(0.6)
        for key in [prefix, name, other] {
            watch(key)
            published[key] = first
        }
        let view = try makeView("""
        VStack {
            Image("\(prefix)").frame(width: 40, height: 40).id("prefix")
            Image("\(name)").frame(width: 40, height: 40).id("a")
            Image("\(name)").frame(width: 20, height: 20).id("b")
            Image("\(other)").frame(width: 40, height: 40).id("other")
        }
        """)
        let a = try imageLayer(view, "a")
        let b = try imageLayer(view, "b")
        let sibling = try imageLayer(view, "other")
        XCTAssertTrue(a.contents as AnyObject? === first)
        XCTAssertTrue(b.contents as AnyObject? === first)
        published[name] = replacement
        published[other] = replacement
        LoomImageNames.invalidate([name])
        XCTAssertTrue(a.contents as AnyObject? === replacement)
        XCTAssertTrue(b.contents as AnyObject? === replacement)
        XCTAssertTrue(sibling.contents as AnyObject? === first)
        LoomImageNames.invalidate([name, other])
        XCTAssertTrue(sibling.contents as AnyObject? === replacement)
        XCTAssertTrue(try imageLayer(view, "prefix").contents as AnyObject? === first)
    }

    func testForgetDropsTheRegistryCacheForTheName() throws {
        let name = "dyn.\(UUID().uuidString).cached"
        watch(name)
        published[name] = image(0.4)
        _ = try makeView("VStack { Image(\"\(name)\").frame(width: 40, height: 40) }")
        XCTAssertTrue(ImageLayer.cache.keys.contains { $0.name == name })
        LoomImageNames.forget([name])
        XCTAssertFalse(ImageLayer.cache.keys.contains { $0.name == name })
    }

    func testWatchCountsAndUnwatchDropsTheLayers() throws {
        let name = "dyn.\(UUID().uuidString).counted"
        LoomImageNames.watch(name)
        LoomImageNames.watch(name)
        _ = try makeView("VStack { Image(\"\(name)\").frame(width: 40, height: 40) }")
        XCTAssertNotNil(LoomImageNames.layers[name])
        LoomImageNames.unwatch(name)
        XCTAssertTrue(LoomImageNames.isWatched(name))
        LoomImageNames.unwatch(name)
        XCTAssertFalse(LoomImageNames.isWatched(name))
        XCTAssertNil(LoomImageNames.layers[name])
    }
}
