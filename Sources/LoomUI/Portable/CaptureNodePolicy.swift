import LoomCore

enum LoomCaptureNodePolicy {
    static func classify(
        isSkippedLayer: Bool,
        isShapeLayer: Bool,
        isGradientLayer: Bool
    ) -> LoomCaptureNodeKind? {
        if isSkippedLayer { return nil }
        if isShapeLayer { return .shape }
        if isGradientLayer { return .gradient }
        return .plain
    }

    static func resolveContents<Contents>(
        _ contents: Contents?,
        canReuse: (Contents) -> Bool,
        draw: () -> Contents?
    ) -> Contents? {
        guard let contents else { return nil }
        return canReuse(contents) ? contents : draw()
    }
}
