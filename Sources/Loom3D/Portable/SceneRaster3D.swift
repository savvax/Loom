import CLoomBridge
import LoomBridge
import Foundation
import LoomCore
import LoomSIMD

struct SceneView3D {
    var viewProj = M3D.identity
    var eye = F3(0, 0, 0)
    var right = F3(1, 0, 0)
    var up = F3(0, 1, 0)
    var lighting = SceneLighting3D([])
    var linear = false
    var shadows = SceneShadows3D()
    var shadow: SceneShadows3D.Projection?
    var fog: (near: Float, far: Float)?
    var fogColor = F3(0, 0, 0)
    var background: UInt32 = 0
    var vignette: Float = 0
    var triangles = Int.max
    var phases = ScenePhases3D()
    var atmosphere = SceneAtmosphere3D()
    var ascii = false
    var frost: Float = 0, wetness: Float = 0
}

final class SceneRaster3D {
    private var renderer: LoomBridgeObject?
    private var packet = RasterPacket3D()
    private var movingGrass = false
    private static let pixelsPerLane = 32_768
    static let maxLanes = 6
    static let maxSide = 16_384

    private let vignette = SceneVignette3D.Gains()
    private var frame = RasterMaterialFrame3D()
    private var lanes: [RasterShaderBand3D] = []
    private(set) var materials = RasterMaterials3D()
    private(set) var pixels: [UInt8] = []
    private var untouched: [UInt8] = []
    private var rest: Rest?
    var isRough: Bool { rest != nil }
    private(set) var asciiDepth: [Float] = []
    private(set) var asciiInfo: [SIMD4<UInt8>] = []
    private(set) var asciiSets: [F4] = []
    private(set) var asciiTints: [F4] = []

    var glyphProvider: SceneDriver3D.GlyphProvider? {
        didSet {
            packet.resetMasks()
        }
    }
    var glyphMask: SceneGlyph3D? {
        get { glyphProvider.map { mask in { mask($0, $1, $2, .ascii(bold: $3)) } } }
        set {
            glyphProvider = newValue.map { mask in
                { text, width, height, style in
                    switch style {
                    case let .ascii(bold): return mask(text, width, height, bold)
                    case let .surface(weight): return mask(text, width, height, weight > 0)
                    }
                }
            }
        }
    }
    private struct Rest {
        let detail: [RasterDetail3D]
        let bandsPerDraw: Int
        let time: Double
        var bands: Range<Int>
    }

    var animatesGrass: Bool { movingGrass }
    private(set) var animatesClouds = false
    var width: Int { frame.width }
    var height: Int { frame.height }
    var bytes: Int {
        let ascii = (asciiDepth.capacity + asciiInfo.capacity) * 4 + (asciiSets.capacity + asciiTints.capacity) * 16
        let rust = (renderer.map { loom_raster_bytes($0.id) } ?? 0) + packet.bytes
        return rust + ascii + vignette.bytes + pixels.capacity + untouched.capacity + lanes.reduce(0) { $0 + $1.bytes } + materials.bytes
            + frame.vertices.capacity * MemoryLayout<RasterVertex3D>.stride + frame.locals.capacity * MemoryLayout<RasterLocal3D>.stride
            + frame.triangles.capacity * MemoryLayout<RasterTriangle3D>.stride + frame.triangleIDs.capacity * 4
            + frame.bands.reduce(0) { $0 + $1.capacity * 4 }
    }

    func release() {
        renderer = nil
        packet = RasterPacket3D()
        movingGrass = false
        (frame, lanes, pixels, materials) = (RasterMaterialFrame3D(), [], [], RasterMaterials3D())
        animatesClouds = false
        (untouched, rest) = ([], nil)
        vignette.clear()
        releaseAscii()
    }

    private func releaseAscii() {
        (asciiDepth, asciiInfo, asciiSets, asciiTints) = ([], [], [], [])
    }

    @discardableResult
    func draw(_ scene: Scene3DModel, _ view: SceneView3D, width: Int, height: Int, panels: [PanelQuad3D] = [], sprites: [String: SceneSprite3D] = [:], points: SIMD2<Float>? = nil, sharpens: Bool = false) -> Bool {
        var view = view
        guard valid(width, height, view.ascii) else { return false }
        (frame.width, frame.height) = (width, height)
        let strength = view.vignette
        if !scene.spriteNodes.isEmpty { view.vignette = 0 }
        packet.begin(view, width: width, height: height, scene: scene)
        defer {
            packet.assets.removeAll(keepingCapacity: true)
            packet.custom.removeAll(keepingCapacity: true)
        }
        do {
            try packet.add(scene, view, panels: panels, sprites: sprites, provider: glyphProvider, materials: materials)
            if packet.custom.isEmpty {
                if !lanes.isEmpty {
                    frame = RasterMaterialFrame3D()
                    (frame.width, frame.height) = (width, height)
                    lanes = []
                }
                rest = nil
                untouched = []
                materials.dropInputs()
                try render()
                if scene.spriteNodes.isEmpty { vignette.clear(); return true }
            } else {
                try shade(scene, view, sharpens: sharpens)
            }
        } catch {
            renderer = nil
            return false
        }
        view.vignette = strength
        untouched = isRough && (view.vignette > 0 || !scene.spriteNodes.isEmpty) ? pixels : []
        if !view.ascii, !scene.spriteNodes.isEmpty, !drawSprites(scene, points: points ?? SIMD2(Float(width), Float(height))) {
            rest = nil
            untouched = []
            return false
        }
        if !view.ascii && view.vignette > 0 {
            SceneVignette3D.apply(view.vignette, width: width, height: height, pixels: &pixels, gains: vignette)
        } else if vignette.bytes > 0 {
            vignette.clear()
        }
        return true
    }

    private func drawSprites(_ scene: Scene3DModel, points: SIMD2<Float>) -> Bool {
        let width = frame.width, height = frame.height, time = Float(scene.time.truncatingRemainder(dividingBy: 3600))
        guard pixels.count == width * height * 4 else { return false }
        for front in [false, true] {
            let jobs = scene.spriteNodes.compactMap { node -> LoomPlacedSprites.Job? in
                guard node.shown, let sprites = node.sprites, sprites.front == front, sprites.count > 0,
                      let fragment = materials.machine(sprites.name, kind: .instance, in: scene),
                      let placer = materials.machine(sprites.place, kind: .place, in: scene) else { return nil }
                return (fragment, placer, sprites.count, sprites.shown)
            }
            guard jobs.isEmpty || LoomPlacedSprites.draw(jobs, size: points, width: width, height: height, time: time,
                                                          front: front, bgra: false, into: &pixels) else { return false }
        }
        return true
    }

    private func valid(_ width: Int, _ height: Int, _ ascii: Bool) -> Bool {
        (1...Self.maxSide).contains(width) && (1...Self.maxSide).contains(height) && width * height <= (256 << 20) / (ascii ? 12 : 4)
    }

    func begin(_ view: SceneView3D, width: Int, height: Int) -> Bool {
        guard valid(width, height, view.ascii) else { return false }
        var direct = view
        direct.vignette = 0
        packet.begin(direct, width: width, height: height)
        (frame.width, frame.height) = (width, height)
        return true
    }

    private func render() throws {
        defer { packet.assets.removeAll(keepingCapacity: true) }
        if renderer == nil { renderer = try LoomBridgeObject(loom_raster_renderer()) }
        guard let renderer else { throw LoomBridgeError.failed }
        let size = width * height
        if pixels.count != size * 4 { pixels = Array(repeating: 0, count: size * 4) }
        if packet.sets != nil {
            packet.sets?.pad()
            asciiSets = packet.sets?.sets ?? []
            asciiTints = packet.sets?.tints ?? []
            if asciiDepth.count != size {
                asciiDepth = Array(repeating: 1, count: size)
                asciiInfo = Array(repeating: SIMD4(255, 0, 0, 128), count: size)
            }
        } else { releaseAscii() }
        try packet.seal()
        let result = withExtendedLifetime(renderer) {
            loom_raster_draw(renderer.id, packet.words, packet.words.count, &pixels, pixels.count,
                             &asciiDepth, &asciiInfo, asciiDepth.count)
        }
        let status = UInt32(truncatingIfNeeded: result)
        guard status == LOOM_BRIDGE_DONE else { throw status == LOOM_BRIDGE_REFUSED ? LoomBridgeError.refused : LoomBridgeError.failed }
        movingGrass = (result >> 32) & 1 != 0
        animatesClouds = (result >> 33) & 1 != 0
    }

    func add(_ data: MeshData, _ instance: M4, color: UInt32, _ surface: RasterSurface3D, _ view: SceneView3D) {
        guard packet.fits(), let mesh = try? RasterAsset3D.mesh(data) else { return }
        _ = packet.instance(mesh, instance, color, surface)
    }

    private func roughRest() -> Rest? {
        guard let detail = RasterMaterials3D.sharpened(frame.materials) else { return nil }
        let work = zip(frame.materials, detail).reduce(0) { $0 + $1.0.work(detail: $1.1) }
        var low = Int32.max, high = Int32.min
        for material in frame.materials {
            for t in frame.triangles[material.triangles] { (low, high) = (min(low, t.minY), max(high, t.maxY)) }
        }
        guard low <= high else { return nil }
        let bands = Int(low) / RasterShaderBand3D.bandHeight..<Int(high) / RasterShaderBand3D.bandHeight + 1
        return Rest(detail: detail, bandsPerDraw: max(1, Int(Double(bands.count) * min(1, RasterMaterials3D.work / work))), time: frame.time, bands: bands)
    }

    func finish(_ drawn: Range<Int>? = nil) {
        if let drawn {
            let band = RasterShaderBand3D.bandHeight
            guard !drawn.isEmpty, drawn.lowerBound >= 0, drawn.upperBound <= (height + band - 1) / band else { return }
            packet.count(2)
            packet.count(drawn.lowerBound)
            packet.count(drawn.upperBound)
        } else { packet.count(0) }
        do { try render() } catch { renderer = nil; pixels = []; releaseAscii() }
    }

    private func shade(_ scene: Scene3DModel, _ view: SceneView3D, sharpens: Bool) throws {
        let still = sharpens ? rest : nil
        frame.begin(width: width, height: height)
        frame.time = still?.time ?? scene.time
        for (node, data, shader, index, at) in packet.custom {
            packet.words[at + 1] = frame.sourceCount
            frame.addShaded(data, node, shader, index, materials.machines[index], view, scene)
            packet.words[at + 2] = frame.sourceCount
        }
        frame.settle(materials, still?.detail)
        for index in frame.materials.indices {
            let at = packet.custom[index].4
            let surface = frame.surfaces[index]
            if surface.shader == -1 {
                packet.words[at] |= 2 << 24
            } else {
                packet.words[at - 1] &= 0xF7FF_FF00
                packet.words[at] |= 1 << 24
            }
        }
        releaseAscii()
        if renderer == nil { renderer = try LoomBridgeObject(loom_raster_renderer()) }
        guard let renderer else { throw LoomBridgeError.failed }
        try packet.seal()
        let painted = !frame.triangles.isEmpty && frame.triangles.allSatisfy(\.isEven) && packet.words.count + frame.triangles.count * 2 <= 64 << 20
        let flat = painted ? frame.triangles.map(RasterShaderBand3D.constant) : []
        let answer = withExtendedLifetime(renderer) {
            loom_raster_materials(renderer.id, packet.words, packet.words.count, frame.triangleIDs, frame.triangleIDs.count, flat, flat.count)
        }
        let prepared = try LoomBridgeObject(answer)
        movingGrass = answer.length & 1 != 0
        animatesClouds = answer.length & 2 != 0
        let drawn = still.map { $0.bands.prefix($0.bandsPerDraw) } ?? 0..<frame.bands.count
        let bands = drawn.count, cores = ProcessInfo.processInfo.activeProcessorCount
        let work = frame.materials.reduce(0) { $0 + $1.work(detail: $1.detail) } / RasterMaterials3D.laneWork
        let count = max(1, min(bands, cores, Self.maxLanes, max(width * height / Self.pixelsPerLane, Int(min(work, Double(Self.maxLanes)).rounded(.up)))))
        while lanes.count < count { lanes.append(RasterShaderBand3D()) }
        if lanes.count > count { lanes.removeLast(lanes.count - count) }
        let frames = materials.lanes(count, width: width, isCoarse: frame.materials.contains { $0.step > 1 }).prefix(count).map { shading in
            var frame = frame
            frame.shading = shading
            return frame
        }
        if still != nil, !untouched.isEmpty { pixels = untouched }
        let size = width * height * 4
        if pixels.count != size { pixels = Array(repeating: 0, count: size) }
        let lanes = lanes
        let strideBytes = width * RasterShaderBand3D.bandHeight * 4
        for first in stride(from: drawn.lowerBound, to: drawn.upperBound, by: count) {
            let active = min(count, drawn.upperBound - first)
            DispatchQueue.concurrentPerform(iterations: active) { lane in
                lanes[lane].draw(frames[lane], prepared, lane, first + lane, painted)
            }
            for lane in 0..<active {
                guard lanes[lane].done else { throw LoomBridgeError.failed }
                let offset = (first + lane) * strideBytes
                let range = offset..<min(size, offset + strideBytes)
                pixels.replaceSubrange(range, with: lanes[lane].pixels.prefix(range.count))
            }
        }
        if var still {
            still.bands = drawn.upperBound..<still.bands.upperBound
            rest = still.bands.isEmpty ? nil : still
        } else {
            rest = roughRest()
        }
    }
}

extension RasterMaterialFrame3D {
    mutating func begin(width: Int, height: Int) {
        (self.width, self.height) = (width, height)
        half = SIMD2(Float(width), Float(height)) / 2
        vertices.removeAll(keepingCapacity: true)
        triangles.removeAll(keepingCapacity: true)
        triangleIDs.removeAll(keepingCapacity: true)
        sourceCount = 0
        surfaces.removeAll(keepingCapacity: true)
        materials.removeAll(keepingCapacity: true)
        locals.removeAll(keepingCapacity: true)
        let count = (height + RasterShaderBand3D.bandHeight - 1) / RasterShaderBand3D.bandHeight
        if bands.count != count { bands = Array(repeating: [], count: count) }
        for band in bands.indices { bands[band].removeAll(keepingCapacity: true) }
    }

    mutating func addShaded(_ data: MeshData, _ node: Node3D, _ shader: SceneMaterialShader, _ slot: Int, _ machine: LoomShaderMachine, _ view: SceneView3D, _ scene: Scene3DModel) {
        let instance = node.instance, base = vertices.count, whole = view.viewProj * instance, tint = Self.unpacked(node.color), turn = Self.normals(instance)
        let (c0, c1, c2, c3) = whole.columns, (m0, m1, m2, m3) = instance.columns
        for v in data.vertices {
            let clip: F4 = c0 * v.x + c1 * v.y + c2 * v.z + c3
            let world: F4 = m0 * v.x + m1 * v.y + m2 * v.z + m3
            let packed = MeshEntry.unpackedNormal(v.normal)
            var color = Self.unpacked(v.color)
            color = F4(color.x * tint.x, color.y * tint.y, color.z * tint.z, color.w)
            var vertex = RasterVertex3D(clip: clip, world: F3(world.x, world.y, world.z), normal: turn.0 * packed.x + turn.1 * packed.y + turn.2 * packed.z,
                                        color: color, half: half)
            vertex.glyph = locals.count
            locals.append(.init(point: F3(v.x, v.y, v.z), normal: packed))
            vertices.append(vertex)
        }
        let model = (F3(m0.x, m0.y, m0.z), F3(m1.x, m1.y, m1.z), F3(m2.x, m2.y, m2.z)), back = RasterMaterials3D.inverse(model)
        let offset = view.eye - F3(m3.x, m3.y, m3.z), start = triangles.count
        var plain = RasterSurface3D(material: node.material, roughness: node.roughness, metalness: node.metalness), surface = plain
        (plain.casts, plain.receives) = (node.castShadow, node.receiveShadow)
        (surface.kind, surface.casts, surface.receives, surface.shader) = (RasterSurface3D.unlit, node.castShadow, false, materials.count)
        add(data.indices[...], base: base, surface)
        let (blocks, shared) = blocks(start..<triangles.count, flat: RasterMaterials3D.isFlat(machine))
        materials.append(RasterMaterial3D(node: ObjectIdentifier(node), slot: slot, arguments: RasterMaterials3D.arguments(shader.args),
                                          inputs: node.materialInputs as? RasterMaterialInputs3D, model: model, eye: view.eye,
                                          localEye: back.0 * offset.x + back.1 * offset.y + back.2 * offset.z, light: F4(-view.lighting.direction, view.shadows.active(view.lighting, linear: view.linear) ? 1 : 0),
                                          viewport: half * 2, time: Float(time.truncatingRemainder(dividingBy: 3600)), scale: scene.scale,
                                          cost: machine.cost + RasterMaterials3D.perRun, plain: plain, triangles: start..<triangles.count, vertices: base..<vertices.count,
                                          blocks: blocks, shared: shared))
    }

    private func blocks(_ range: Range<Int>, flat: Bool) -> (count: SIMD8<Double>, shared: Int) {
        var sum = SIMD8<Double>.zero, flats = 0.0, shared = 8, low = SIMD2(repeating: Int32.max), high = SIMD2(repeating: Int32.min)
        for t in triangles[range] {
            if flat, isFlat(t) {
                flats += 1
                continue
            }
            (low, high) = (pointwiseMin(low, SIMD2(t.minX, t.minY)), pointwiseMax(high, SIMD2(t.maxX, t.maxY)))
            let a = vertices[Int(t.a)].screen, b = vertices[Int(t.b)].screen, c = vertices[Int(t.c)].screen
            let right = SIMD2<Double>(Double(b.x - a.x), Double(b.y - a.y)), left = SIMD2<Double>(Double(c.x - a.x), Double(c.y - a.y))
            let area: Double = abs(right.x * left.y - right.y * left.x) / 2
            for i in 0..<5 {
                let columns = Double(t.maxX >> i - t.minX >> i + 1), rows = Double(t.maxY >> i - t.minY >> i + 1)
                sum[i] += min(columns * rows, area / Double(1 << (2 * i)) + 2 * (columns + rows))
            }
        }
        for i in 1..<5 where low.x <= high.x {
            let columns: Int32 = (high.x >> i) - (low.x >> i) + 1, rows: Int32 = (high.y >> i) - (low.y >> i) + 1
            let all = Double(columns) * Double(rows)
            guard shared < i || sum[i] > 2 * all else { continue }
            sum[i] = min(sum[i], all)
            shared = min(shared, i)
        }
        return (sum + flats, shared)
    }

    private func isFlat(_ t: RasterTriangle3D) -> Bool {
        let a = vertices[Int(t.a)], b = vertices[Int(t.b)], c = vertices[Int(t.c)], normal = locals[a.glyph].normal
        return a.normal == b.normal && a.normal == c.normal && a.color == b.color && a.color == c.color
            && normal == locals[b.glyph].normal && normal == locals[c.glyph].normal
    }

    private func color(at v: RasterVertex3D, _ material: RasterMaterial3D, _ machine: LoomShaderMachine) -> F4 {
        let local = locals[v.glyph], w: Float = v.clip.w != 0 ? v.clip.w : 1
        let screen = SIMD2<Float>(v.clip.x, -v.clip.y) / w * 0.5 + 0.5
        let made = material.color(machine, world: v.world, normal: v.normal, base: v.color, screen: screen, local: local.point, localNormal: local.normal)
        return F4(made.x.isFinite ? made.x : 0, made.y.isFinite ? made.y : 0, made.z.isFinite ? made.z : 0, 1)
    }

    mutating func settle(_ shaders: RasterMaterials3D, _ still: [RasterDetail3D]? = nil) {
        if let still, still.count == materials.count {
            shaders.dropInputs()
            for (i, detail) in still.enumerated() { materials[i].detail = detail }
        } else {
            shaders.settle(&materials)
        }
        var left = RasterMaterials3D.work
        for material in materials where !material.triangles.isEmpty {
            let machine = shaders.machines[material.slot]
            if material.isPlain {
                let surface = Int(triangles[material.triangles.lowerBound].surface), work = material.cost * Double(material.vertices.count)
                if work <= left {
                    left -= work
                    material.bind(machine)
                    for i in material.vertices { vertices[i].color = color(at: vertices[i], material, machine) }
                    surfaces[surface].shader = RasterSurface3D.shadedAtVertices
                } else {
                    surfaces[surface] = material.plain
                }
            } else if RasterMaterials3D.isFlat(machine) {
                material.bind(machine)
                for i in material.triangles where isFlat(triangles[i]) {
                    let v = vertices[Int(triangles[i].a)], local = locals[v.glyph]
                    triangles[i].isEven = true
                    triangles[i].even = material.color(machine, world: v.world, normal: v.normal, base: v.color, screen: .zero, local: local.point, localNormal: local.normal)
                }
            }
        }
    }

    static func unpacked(_ color: UInt32) -> F4 {
        F4(Float(color & 255), Float((color >> 8) & 255), Float((color >> 16) & 255), Float(color >> 24)) / 255
    }

    static func normals(_ m: M4) -> (F3, F3, F3) {
        let x = F3(m.columns.0.x, m.columns.0.y, m.columns.0.z), y = F3(m.columns.1.x, m.columns.1.y, m.columns.1.z), z = F3(m.columns.2.x, m.columns.2.y, m.columns.2.z)
        return (x / max((x * x).sum(), 1e-8), y / max((y * y).sum(), 1e-8), z / max((z * z).sum(), 1e-8))
    }

    mutating func add(_ indices: ArraySlice<UInt32>, base: Int, _ surface: RasterSurface3D) {
        let count = vertices.count, index = surfaces.count
        surfaces.append(surface)
        var i = indices.startIndex
        while i + 2 < indices.endIndex {
            let a = base + Int(indices[i]), b = base + Int(indices[i + 1]), c = base + Int(indices[i + 2])
            i += 3
            let key = sourceCount * 8 + 1
            sourceCount += 1
            guard a < count, b < count, c < count else { continue }
            submit(a, b, c, surface, index, key)
        }
    }

    private mutating func submit(_ a: Int, _ b: Int, _ c: Int, _ surface: RasterSurface3D, _ index: Int, _ key: UInt32) {
        let codes = (vertices[a].code, vertices[b].code, vertices[c].code)
        let any = codes.0 | codes.1 | codes.2
        if any & RasterVertex3D.invalid != 0 || codes.0 & codes.1 & codes.2 & RasterVertex3D.outside != 0 { return }
        if any & (RasterVertex3D.near | RasterVertex3D.wide) == 0 {
            add(a, b, c, surface, index, key)
        } else {
            clip(a, b, c, surface, index, key)
        }
    }

    private static func reach(_ v: F4, _ plane: Int) -> Float {
        switch plane {
        case 0: return v.z
        case 1: return v.w * RasterVertex3D.guardBand - v.x
        case 2: return v.w * RasterVertex3D.guardBand + v.x
        case 3: return v.w * RasterVertex3D.guardBand - v.y
        default: return v.w * RasterVertex3D.guardBand + v.y
        }
    }

    private mutating func mixed(_ a: RasterVertex3D, _ b: RasterVertex3D, _ t: Float, _ surface: RasterSurface3D) -> RasterVertex3D {
        var v = a.mixed(b, t)
        if surface.shader >= 0 {
            v.glyph = locals.count
            locals.append(locals[a.glyph].mixed(locals[b.glyph], t))
        }
        return v
    }

    private mutating func clip(_ a: Int, _ b: Int, _ c: Int, _ surface: RasterSurface3D, _ index: Int, _ key: UInt32) {
        polygon.removeAll(keepingCapacity: true)
        for i in [a, b, c] { polygon.append(vertices[i]) }
        for plane in 0..<5 {
            clipped.removeAll(keepingCapacity: true)
            for i in polygon.indices {
                let v = polygon[i], next = polygon[i + 1 < polygon.count ? i + 1 : 0]
                let here = Self.reach(v.clip, plane), there = Self.reach(next.clip, plane)
                if here >= 0 { clipped.append(v) }
                if here >= 0, there < 0 { clipped.append(mixed(v, next, here / (here - there), surface)) }
                if here < 0, there >= 0 { clipped.append(mixed(next, v, there / (there - here), surface)) }
            }
            swap(&polygon, &clipped)
            guard polygon.count >= 3 else { return }
        }
        let first = vertices.count
        for var v in polygon {
            v.code = 0
            v.project(half)
            guard v.code == 0 else {
                vertices.removeLast(vertices.count - first)
                return
            }
            vertices.append(v)
        }
        for i in 1..<polygon.count - 1 { add(first, first + i, first + i + 1, surface, index, key + UInt32(i - 1)) }
    }

    private mutating func add(_ first: Int, _ second: Int, _ third: Int, _ surface: RasterSurface3D, _ index: Int, _ key: UInt32) {
        let a = vertices[first].screen, p = SIMD2(Double(a.x), Double(a.y))
        var (last, other) = (second, third)
        func corner(_ i: Int) -> SIMD2<Double> { SIMD2(Double(vertices[i].screen.x), Double(vertices[i].screen.y)) }
        var q = corner(last), r = corner(other)
        var area = (q.x - p.x) * (r.y - p.y) - (q.y - p.y) * (r.x - p.x)
        let front = area < 0
        guard area.isFinite, area != 0, front || !surface.culls, surface.side == .both || front == (surface.side == .front) else { return }
        if front {
            swap(&last, &other)
            swap(&q, &r)
            area = -area
        }
        let lastX = Double(width - 1), lastY = Double(height - 1)
        let lowX = min(p.x, min(q.x, r.x)) - 0.875, highX = max(p.x, max(q.x, r.x)) - 0.125
        let lowY = min(p.y, min(q.y, r.y)) - 0.875, highY = max(p.y, max(q.y, r.y)) - 0.125
        guard lowX <= lastX, highX >= 0, lowY <= lastY, highY >= 0 else { return }
        let left = RasterEdge3D.whole(max(0, lowX)), right = Int(min(lastX, highX))
        let top = RasterEdge3D.whole(max(0, lowY)), bottom = Int(min(lastY, highY))
        guard left <= right, top <= bottom else { return }
        let minX = Double(left), minY = Double(top)
        let b = vertices[last].screen, c = vertices[other].screen
        let across = SIMD3(q.y - r.y, r.y - p.y, p.y - q.y) / area, down = SIMD3(r.x - q.x, p.x - r.x, q.x - p.x) / area
        let offset = SIMD3(q.x * r.y - r.x * q.y, r.x * p.y - p.x * r.y, p.x * q.y - q.x * p.y) / area
        let start = across * minX + down * minY + offset
        let z = SIMD3(Double(a.z), Double(b.z), Double(c.z)), inverse = SIMD3(Double(a.w), Double(b.w), Double(c.w))
        let turned = surface.flipsBack && !front
        let id = UInt32(triangles.count)
        triangleIDs.append(key)
        triangles.append(RasterTriangle3D(
            a: Int32(first), b: Int32(last), c: Int32(other), surface: Int32(index), turned: turned, isEven: false, even: .zero,
            minX: Int32(left), maxX: Int32(right), minY: Int32(top), maxY: Int32(bottom),
            edges: (RasterEdge3D(q, r), RasterEdge3D(r, p), RasterEdge3D(p, q)),
            depth: SIMD3<Float>(Float((start * z).sum()), Float((across * z).sum()), Float((down * z).sum())),
            weight: F3((start + (across + down) * 0.5) * inverse), weightX: F3(across * inverse), weightY: F3(down * inverse)))
        for band in top / RasterShaderBand3D.bandHeight...bottom / RasterShaderBand3D.bandHeight { bands[band].append(id) }
    }
}
