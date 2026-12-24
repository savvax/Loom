import LoomSIMD

struct P3HullShell {
    private struct Side {
        var corners: [Int]
        var normal: SIMD3<Double>
        var offset: Double
        var highest: Double
        var outermost: Int
    }

    private static let steps = 1048576.0
    private let origin: SIMD3<Double>
    private let step: Double
    private let tolerance: Double
    private var least = 0.0
    private var pts: [SIMD3<Int64>]
    private var sides: [Side?] = []
    private var owners: [Int]

    init?(_ points: ContiguousArray<V3>, _ tolerance: Float) {
        let wide = points.map { SIMD3<Double>($0) }
        let low = wide.reduce(wide[0]) { simd_min($0, $1) }, size = wide.reduce(wide[0]) { simd_max($0, $1) } - low, step = size.max() / Self.steps
        pts = wide.map { SIMD3<Int64>((($0 - low) / step).rounded(.toNearestOrAwayFromZero)) }
        origin = low
        self.step = step
        self.tolerance = Double(tolerance) / step
        owners = [Int](repeating: -1, count: pts.count * pts.count)
        let a = farthest { -Double($0.x) }
        let b = farthest { [pts] in Self.length($0 &- pts[a]) }
        let c = farthest { [pts] in Self.length(Self.cross($0 &- pts[a], pts[b] &- pts[a])) }
        let up = Self.cross(pts[b] &- pts[a], pts[c] &- pts[a])
        var d = farthest { [pts] in Double(Self.dot(up, $0 &- pts[a]).magnitude) }
        if Self.dot(up, pts[d] &- pts[a]) == 0 {
            guard let spare = pts.indices.first(where: { $0 != a && $0 != b && $0 != c }), let axis = (0..<3).max(by: { up[$0].magnitude < up[$1].magnitude }), up[axis] != 0 else { return nil }
            d = spare
            pts[d][axis] += 1
        }
        let height = Self.dot(up, pts[d] &- pts[a])
        let thickness = Double(height.magnitude) / Self.length(up)
        least = max(self.tolerance * min(1, 10 * thickness * step / simd_length(size)), 1e-3)
        for corners in height < 0 ? [[a, b, c], [a, d, b], [b, d, c], [c, d, a]] : [[a, c, b], [a, b, d], [b, c, d], [c, a, d]] { add(side(corners)) }
        while grow() {}
        flatten()
    }

    private static func cross(_ a: SIMD3<Int64>, _ b: SIMD3<Int64>) -> SIMD3<Int64> {
        SIMD3(a.y, a.z, a.x) &* SIMD3(b.z, b.x, b.y) &- SIMD3(a.z, a.x, a.y) &* SIMD3(b.y, b.z, b.x)
    }

    private static func dot(_ a: SIMD3<Int64>, _ b: SIMD3<Int64>) -> Int64 { (a &* b).wrappedSum() }

    private static func length(_ a: SIMD3<Int64>) -> Double { simd_length(SIMD3<Double>(a)) }

    private func farthest(_ distance: (SIMD3<Int64>) -> Double) -> Int {
        var best = 0, most = distance(pts[0])
        for i in pts.indices {
            let d = distance(pts[i])
            if d > most { (best, most) = (i, d) }
        }
        return best
    }

    private func side(_ corners: [Int]) -> Side {
        let first = pts[corners[0]]
        var normal = SIMD3<Int64>(), sum = SIMD3<Int64>()
        for i in corners.indices {
            normal &+= Self.cross(pts[corners[i]] &- first, pts[corners[i + 1 == corners.count ? 0 : i + 1]] &- first)
            sum &+= pts[corners[i]]
        }
        let n = simd_normalize(SIMD3<Double>(normal))
        var side = Side(corners: corners, normal: n, offset: simd_dot(n, SIMD3<Double>(sum) / Double(corners.count)), highest: -.infinity, outermost: 0)
        for (m, p) in pts.enumerated() {
            let height = simd_dot(n, SIMD3<Double>(p)) - side.offset
            if height > side.highest { (side.highest, side.outermost) = (height, m) }
        }
        return side
    }

    private func edges(_ index: Int) -> [(from: Int, to: Int, across: Int)] {
        guard let corners = sides[index]?.corners else { return [] }
        return corners.indices.map { i in
            let from = corners[i], to = corners[i + 1 == corners.count ? 0 : i + 1]
            return (from, to, owners[to * pts.count + from])
        }
    }

    private mutating func add(_ side: Side) {
        sides.append(side)
        for edge in edges(sides.count - 1) { owners[edge.from * pts.count + edge.to] = sides.count - 1 }
    }

    private mutating func replace(_ old: [Int], with new: [Side]) {
        for index in old { sides[index] = nil }
        for side in new { add(side) }
    }

    private func rim(_ inner: [Int]) -> [Int]? {
        var next = [Int](repeating: -1, count: pts.count), start = -1, count = 0
        for index in inner {
            for edge in edges(index) where !inner.contains(edge.across) {
                if next[edge.from] >= 0 { return nil }
                next[edge.from] = edge.to
                start = edge.from
                count += 1
            }
        }
        guard count > 2 else { return nil }
        var loop = [start], corner = next[start]
        while corner != start, corner >= 0, loop.count < count {
            loop.append(corner)
            corner = next[corner]
        }
        return corner == start && loop.count == count ? loop : nil
    }

    private mutating func grow() -> Bool {
        var first = -1, corner = -1, highest = least
        for (index, side) in sides.enumerated() {
            if let side, side.highest > highest { (first, corner, highest) = (index, side.outermost, side.highest) }
        }
        if first < 0 { return false }
        var seen = [first], place = 0
        while place < seen.count {
            for edge in edges(seen[place]) where !seen.contains(edge.across) {
                guard let c = sides[edge.across]?.corners else { continue }
                if Self.dot(Self.cross(pts[c[1]] &- pts[c[0]], pts[c[2]] &- pts[c[0]]), pts[corner] &- pts[c[0]]) >= 0 { seen.append(edge.across) }
            }
            place += 1
        }
        guard let loop = rim(seen) else { return false }
        replace(seen, with: loop.indices.map { side([loop[$0], loop[$0 + 1 == loop.count ? 0 : $0 + 1], corner]) })
        return true
    }

    private mutating func flatten() {
        var index = 0
        while index < sides.count {
            for edge in edges(index) {
                guard let whole = joined(index, edge.across) else { continue }
                replace([index, edge.across], with: [whole])
                break
            }
            index += 1
        }
    }

    private func joined(_ a: Int, _ b: Int) -> Side? {
        guard let first = sides[a], let second = sides[b], simd_dot(first.normal, second.normal) > 0.9, let loop = rim([a, b]) else { return nil }
        let whole = side(loop), corners = loop.map { SIMD3<Double>(pts[$0]) }
        if whole.highest > tolerance { return nil }
        for i in corners.indices {
            let p = corners[i], q = corners[(i + 1) % corners.count], r = corners[(i + 2) % corners.count]
            if simd_dot(whole.normal, p) - whole.offset < -tolerance || simd_dot(simd_cross(q - p, r - q), whole.normal) < 0 { return nil }
        }
        return whole
    }

    func build(_ points: ContiguousArray<V3>) -> P3HullBuild {
        var verts: [V3] = [], faces: [P3Face] = [], faceVerts: [Int32] = [], planes: [SIMD4<Float>] = []
        var places = [Int32](repeating: -1, count: pts.count)
        for case let side? in sides {
            faces.append(P3Face(first: Int32(faceVerts.count), count: Int32(side.corners.count)))
            for m in side.corners {
                if places[m] < 0 {
                    places[m] = Int32(verts.count)
                    verts.append(points[m])
                }
                faceVerts.append(places[m])
            }
            planes.append(SIMD4(V3(side.normal), Float(side.offset * step + simd_dot(side.normal, origin))))
        }
        return P3HullBuild(verts: verts, faces: faces, faceVerts: faceVerts, planes: planes, edges: P3HullBuilder.edges(faces, faceVerts, corners: verts.count))
    }
}
