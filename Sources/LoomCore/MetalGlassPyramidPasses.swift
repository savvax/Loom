public extension MetalGlassPyramidPlan {
    var blurredLevel: Int { noBaseMip ? 0 : 1 }

    var blurredSize: (width: Int, height: Int) { (max(1, dst0[0] >> 1), max(1, dst0[1] >> 1)) }

    var copiedLevels: ClosedRange<Int> { 0...min(blurredLevel, mips - 1) }

    var downsampledLevels: Range<Int> { (blurredLevel + 1)..<max(blurredLevel + 1, mips) }

    func levelSize(_ level: Int) -> (width: Int, height: Int) {
        func side(_ k: Int) -> Int { max(1, (noBaseMip ? dst0[k] / 2 : dst0[k]) >> level) }
        return (side(0), side(1))
    }

    func compressesCapture(_ options: MetalGlassOptions) -> Bool { compressesCapture(options, byRule: captureLossyByRule) }

    func compressesLevels(_ options: MetalGlassOptions) -> Bool { compressesLevels(options, byRule: pyramidLossyByRule) }

    func packing(_ options: MetalGlassOptions) -> (stored: [Int], capture: Bool, levels: Bool, skips: Bool) {
        let facts = derived
        return (facts.storedSize.pair, compressesCapture(options, byRule: facts.captureLossyByRule),
                compressesLevels(options, byRule: facts.pyramidLossyByRule), facts.skipsPyramid)
    }

    func captureParameters(rootPixels: [Int], originPixels: [Int]) -> [Float] {
        let origin = capOriginCanvas
        return [Float(origin[0]), Float(origin[1]), Float(capSize[0]), Float(capSize[1]), Float(cpx), downsampleCapture ? 1 : 0,
                Float(rootPixels[0]), Float(rootPixels[1]), yUp ? 1 : 0, Float(originPixels[0]), Float(originPixels[1])]
    }

    func copyParameters(width: Int, height: Int, edgeMode: Int) -> [Int32] {
        copyValues(width, height, edgeMode) { Int32($0) }
    }

    func downsampleParameters(width: Int, height: Int) -> [Float] {
        [Float(width), Float(height), 1 / Float(width), 1 / Float(height), yUp ? 1 : 0]
    }
}

extension MetalGlassPyramidPlan {
    private func compressesCapture(_ options: MetalGlassOptions, byRule: @autoclosure () -> Bool) -> Bool {
        (options.captureLossy || (options.compressionRule && byRule())) && !captureHalf && yUp
    }

    private func compressesLevels(_ options: MetalGlassOptions, byRule: @autoclosure () -> Bool) -> Bool {
        options.pyramidLossy && (!options.compressionRule || byRule())
    }

    func copyValues<T>(_ width: Int, _ height: Int, _ edgeMode: Int, _ value: (Int) -> T) -> [T] {
        let base = texCoordBase
        return [value(base[0]), value(base[1]), value(capSize[0] - 1), value(capSize[1] - 1), value(width), value(height), value(edgeMode),
                value(yUp ? 1 : 0), value(capSize[1])]
    }
}
