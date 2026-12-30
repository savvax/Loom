public struct Expr: Hashable {
    public var code: [Instr]
    public init(code: [Instr]) { self.code = code }
}
