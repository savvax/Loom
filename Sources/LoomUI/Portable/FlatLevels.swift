import LoomGeometry

enum FlatLevels {
    static func overlaps(_ a: CGRect, _ b: CGRect) -> Bool {
        LoomTextFillTracker.intersects(LoomRect(a), LoomRect(b))
    }
}
