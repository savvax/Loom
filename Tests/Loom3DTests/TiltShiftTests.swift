import AppKit
import Metal
import XCTest
@_spi(Benchmark) @testable import Loom3D
import LoomCompiler
import LoomCore
import LoomUI

final class TiltShiftTests: Loom3DTestCase {
    func testTheArgumentCompilesParsesAndClamps() throws {
        XCTAssertNoThrow(try LoomCompiler.compile("Scene3D(background: \"#000\", tiltShift: [0.55, 0.12, 6]) { Mesh(.box) }.frame(height: 100)"))
        XCTAssertNoThrow(try LoomCompiler.compile("state on = true\nstate k = 0.5\nScene3D(background: \"#000\", tiltShift: on ? [k, 0.1, k * 8] : nil) { Mesh(.box) }.frame(height: 100)"))
        for bad in ["[0.5, 0.1]", "[1.5, 0.1, 6]", "[0.5, 0.6, 6]", "[0.5, 0.1, 30]", "6", "\"on\""] {
            XCTAssertThrowsError(try LoomCompiler.compile("Scene3D(background: \"#000\", tiltShift: \(bad)) { Mesh(.box) }.frame(height: 100)"), bad)
        }

        func list(_ values: Double...) -> Value { .list(values.map(Value.double)) }
        XCTAssertEqual(TiltShiftPass.focus(list(0.55, 0.12, 6)), [0.55, 0.12, 6])
        XCTAssertEqual(TiltShiftPass.focus(.list([.double(.nan), .double(.infinity), .int(5)])), [0.5, 0.1, 5])
        XCTAssertNil(TiltShiftPass.focus(nil))
        XCTAssertNil(TiltShiftPass.focus(.null))
        XCTAssertNil(TiltShiftPass.focus(.double(6)))
        XCTAssertNil(TiltShiftPass.focus(list(0.5, 0.1)))
        XCTAssertNil(TiltShiftPass.focus(list(0.5, 0.1, 0)), "no blur is off")
    }

    private static let source = """
    state shift = nil
    Scene3D(camera: .ortho(size: 6, position: [0, 8, 6], target: [0, 0, 0]), background: "#000", shadows: false, tiltShift: shift) {
        Light(.ambient, intensity: 1)
        Mesh(.plane).size([40, 1, 40]).material(.glyphs("#ffffff", alphabet: "#", scale: 1.2, ink: 3))
    }
    """

    private struct ShiftScene {
        let window: NSWindow
        let view: LoomView
        let plugin: LoomScenePlugin
        let renderer: SceneRenderer
        let target: MTLTexture

        func frame(_ shift: Value) -> [UInt8] {
            view.runtime.set("shift", shift)
            view.updateNow()
            plugin.render(dt: 0, snapshot: target)
            return plugin.snapshotPixels(from: target)
        }
    }

    private func scene(_ modifiers: String = "", width: Int = 240, height: Int = 180) throws -> ShiftScene {
        let (view, window, plugin) = try hosted(Self.source + modifiers + ".frame(width: \(width), height: \(height))", size: CGSize(width: width, height: height))
        guard let renderer = plugin.renderer else { throw XCTSkip("Metal unavailable") }
        _ = renderer.metal.glyphResources(wait: true)
        return ShiftScene(window: window, view: view, plugin: plugin, renderer: renderer, target: try XCTUnwrap(plugin.snapshotTarget(width: width * 2, height: height * 2)))
    }

    private static func detail(_ p: [UInt8], width: Int, rows: Range<Int>) -> Double {
        var sum = 0
        for y in rows.dropLast() {
            for x in 0 ..< width - 1 {
                let i = (y * width + x) * 4 + 1
                sum += abs(Int(p[i]) - Int(p[i + 4])) + abs(Int(p[i]) - Int(p[i + width * 4]))
            }
        }
        return Double(sum) / Double(max(1, (rows.count - 1) * (width - 1)))
    }

    private static func mean(_ p: [UInt8], width: Int, rows: Range<Int>) -> Double {
        var sum = 0
        for y in rows { for x in 0 ..< width { sum += Int(p[(y * width + x) * 4 + 1]) } }
        return Double(sum) / Double(rows.count * width)
    }

    private static func rows(_ p: [UInt8], width: Int, _ rows: Range<Int>) -> ArraySlice<UInt8> {
        p[rows.lowerBound * width * 4 ..< rows.upperBound * width * 4]
    }

    func testTheBandStaysSharpTheEdgesBlurAndOffCostsNothing() throws {
        let s = try scene()
        let w = s.target.width, h = s.target.height
        let off = s.frame(.null)
        let baselineCalls = s.plugin.stats.drawCalls
        XCTAssertTrue(s.renderer.layer.framebufferOnly, "off keeps drawables framebuffer-only")
        XCTAssertTrue(s.renderer.tiltShiftPass.levels.isEmpty, "off allocates nothing")
        XCTAssertEqual(s.renderer.gpuBytes().first { $0.0 == "tiltShift" }?.1, 0)

        let on = s.frame(.list([.double(0.5), .double(0.2), .double(6)]))
        XCTAssertFalse(s.renderer.layer.framebufferOnly, "the pass reads the drawable")
        XCTAssertEqual(s.renderer.tiltShiftPass.levels.count, 4, "6 pt at 2x is 12 px, between the third and fourth levels")
        XCTAssertEqual(s.renderer.tiltShiftPass.levels.first?.width, w / 2)
        XCTAssertGreaterThan(s.plugin.stats.drawCalls, baselineCalls)
        XCTAssertGreaterThan(s.renderer.tiltShiftPass.textureBytes, 0)
        XCTAssertFalse(s.renderer.resourcesPending, "snapshots wait for the pipelines")

        let sharp = (h * 3 / 10 + 2) ..< (h * 7 / 10 - 2)
        XCTAssertEqual(Self.rows(on, width: w, sharp), Self.rows(off, width: w, sharp), "the band is untouched")
        let top = 0 ..< h / 8, bottom = h - h / 8 ..< h
        let offDetail = Self.detail(off, width: w, rows: top)
        XCTAssertGreaterThan(offDetail, 8, "the glyph field has detail to blur")
        XCTAssertLessThan(Self.detail(on, width: w, rows: top), offDetail * 0.25, "the top edge is blurred")
        XCTAssertLessThan(Self.detail(on, width: w, rows: bottom), Self.detail(off, width: w, rows: bottom) * 0.25, "the bottom edge is blurred")
        let near = (h * 3 / 10 - h / 16) ..< (h * 3 / 10)
        let nearDetail = Self.detail(on, width: w, rows: near)
        XCTAssertGreaterThan(nearDetail, Self.detail(on, width: w, rows: top) * 1.5, "blur grows away from the band")
        XCTAssertLessThan(nearDetail, Self.detail(off, width: w, rows: near), "and starts right outside it")
        XCTAssertEqual(Self.mean(on, width: w, rows: top), Self.mean(off, width: w, rows: top), accuracy: Self.mean(off, width: w, rows: top) * 0.04, "blur keeps the brightness: no glow, no darkening")
        XCTAssertLessThanOrEqual(Self.rows(on, width: w, top).max() ?? 0, Self.rows(off, width: w, top).max() ?? 0)

        let offAgain = s.frame(.null)
        XCTAssertEqual(offAgain, off, "turning it off restores the frame exactly")
        XCTAssertEqual(s.plugin.stats.drawCalls, baselineCalls)
        XCTAssertTrue(s.renderer.layer.framebufferOnly)
        XCTAssertTrue(s.renderer.tiltShiftPass.levels.isEmpty, "turning it off frees the levels")
    }

    func testHiddenScenesReleaseTheLevelsAndAsciiFramesBlurAfterTheGlyphPass() throws {
        let s = try scene()
        _ = s.frame(.list([.double(0.5), .double(0.2), .double(4)]))
        XCTAssertFalse(s.renderer.tiltShiftPass.levels.isEmpty)
        s.renderer.releaseOffscreenMemory()
        XCTAssertTrue(s.renderer.tiltShiftPass.levels.isEmpty, "hidden scenes give the levels back with the drawables")
        _ = s.frame(.list([.double(0.5), .double(0.2), .double(4)]))
        XCTAssertFalse(s.renderer.tiltShiftPass.levels.isEmpty, "the next frame brings them back")

        let ascii = try scene(".ascii(cell: [6, 10])")
        let w = ascii.target.width, h = ascii.target.height
        let off = ascii.frame(.null)
        let on = ascii.frame(.list([.double(0.5), .double(0.2), .double(6)]))
        XCTAssertNotNil(ascii.renderer.ascii)
        let sharp = (h * 3 / 10 + 2) ..< (h * 7 / 10 - 2)
        XCTAssertEqual(Self.rows(on, width: w, sharp), Self.rows(off, width: w, sharp), "glyph cells in the band stay crisp")
        XCTAssertLessThan(Self.detail(on, width: w, rows: 0 ..< h / 8), Self.detail(off, width: w, rows: 0 ..< h / 8) * 0.3, "glyph cells at the edge are out of focus")
        if let directory = ProcessInfo.processInfo.environment["LOOM_TILTSHIFT_SHOTS"] {
            Ascii3DTests.writePNG(off, width: w, height: h, to: URL(fileURLWithPath: directory).appendingPathComponent("ascii-off.png"))
            Ascii3DTests.writePNG(on, width: w, height: h, to: URL(fileURLWithPath: directory).appendingPathComponent("ascii-tiltshift.png"))
        }
    }

    func testPassCostAt1100x700() throws {
        guard ProcessInfo.processInfo.environment["LOOM_TILTSHIFT_BENCH"] != nil else { throw XCTSkip("set LOOM_TILTSHIFT_BENCH=1 to measure") }
        let s = try scene(width: 1100, height: 700)
        _ = s.frame(.null)
        guard let sampler = s.renderer.metal.linearSampler else { throw XCTSkip("no sampler") }
        for shift in [Value.null, .list([.double(0.55), .double(0.12), .double(6)]), .null, .list([.double(0.55), .double(0.12), .double(6)])] {
            _ = s.frame(shift)
            let run = s.plugin.gpuThroughput(frames: 120)
            let gpu = run.gpuMs.dropFirst(20).sorted()
            print(String(format: "tiltshift whole frame %@ at %.0fx%.0f: gpu median %.3f ms", shift == .null ? "off" : "on ", s.renderer.layer.drawableSize.width, s.renderer.layer.drawableSize.height, gpu[gpu.count / 2]))
        }
        let compileStart = DispatchTime.now().uptimeNanoseconds
        XCTAssertNotNil(TiltShiftPipelines(device: s.renderer.metal.device))
        XCTAssertNotNil(TiltShiftPipelines.shared(s.renderer.metal.device, wait: false), "built once, shared after")
        print(String(format: "tiltshift pipelines compile %.1f ms", Double(DispatchTime.now().uptimeNanoseconds - compileStart) / 1e6))
        for (focus, band, blur) in [(0.55, 0.12, 3.0), (0.55, 0.12, 6.0), (0.55, 0.12, 12.0), (0.5, 0.0, 24.0)] {
            let pass = TiltShiftPass()
            var buffers: [MTLCommandBuffer] = []
            for _ in 0 ..< 120 {
                guard let commands = s.renderer.metal.queue.makeCommandBuffer() else { continue }
                _ = pass.encode(commands, target: s.target, focus: F4(Float(focus), Float(band), Float(blur), 2), device: s.renderer.metal.device, sampler: sampler, wait: true)
                commands.commit()
                buffers.append(commands)
            }
            buffers.last?.waitUntilCompleted()
            let measured = Array(buffers.dropFirst(20))
            let sorted = measured.map { ($0.gpuEndTime - $0.gpuStartTime) * 1000 }.sorted()
            let throughput = ((measured.last?.gpuEndTime ?? 0) - (measured.first?.gpuStartTime ?? 0)) * 1000 / Double(max(1, measured.count))
            print(String(format: "tiltshift 2200x1400 focus %.2f band %.2f blur %.0f pt: levels %d, %.2f MB, back to back %.3f ms a pass, buffer span median %.3f ms", focus, band, blur, pass.levels.count, Double(pass.textureBytes) / 1_048_576, throughput, sorted[sorted.count / 2]))
        }
    }
}
