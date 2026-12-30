import Foundation

protocol LoomGlassBoardMember: AnyObject {
    var dirty: Bool { get set }
    var isMounted: Bool { get }
    var isBusy: Bool { get }
    func unmount()
    func follow(keyWindow: Bool) -> Bool
}

final class LoomGlassBoard<Group: LoomGlassBoardMember> {
    private(set) var groups: [ObjectIdentifier: Group] = [:]
    var stopFrames: (() -> Void)?
    private(set) var scheduled = false
    var watch = MetalGlassFrameWatch()
    var idleFrames: Int { watch.idleFrames }
    private(set) var busy = false
    private(set) var passes = 0
    private(set) var lastPassSeconds = 0.0
    private(set) var lastHashSeconds = 0.0

    var isEmpty: Bool { groups.isEmpty }

    func register(_ group: Group, owner: AnyObject) { groups[ObjectIdentifier(owner)] = group }
    func drop(owner: AnyObject) { groups[ObjectIdentifier(owner)] = nil }

    func schedule() -> Bool {
        guard !scheduled else { return false }
        scheduled = true
        return true
    }

    func startScheduled() { scheduled = false }

    func follow(keyWindow: Bool) {
        for group in groups.values where group.follow(keyWindow: keyWindow) { group.dirty = true }
    }

    func ordered<Layer: AnyObject>(from root: Layer, sublayers: (Layer) -> [Layer]?) -> [(id: ObjectIdentifier, group: Group)] {
        var order: [ObjectIdentifier: Int] = [:]
        func number(_ layer: Layer) {
            order[ObjectIdentifier(layer)] = order.count
            for child in sublayers(layer) ?? [] { number(child) }
        }
        if groups.count > 1 { number(root) }
        return groups.sorted { (order[$0.key] ?? Int.max) < (order[$1.key] ?? Int.max) }.map { (id: $0.key, group: $0.value) }
    }

    func draw(_ ordered: [(id: ObjectIdentifier, group: Group)], group: (Group) -> Bool, commit: () -> Void) -> Int {
        var drawn = 0
        var busy = false
        for (id, member) in ordered {
            guard member.isMounted else {
                member.unmount()
                groups[id] = nil
                continue
            }
            if group(member) { drawn += 1 }
            busy = busy || member.isBusy
        }
        commit()
        self.busy = busy
        return drawn
    }

    func record(drawn: Int, seconds: Double) {
        guard drawn > 0 else {
            lastHashSeconds = seconds
            return
        }
        passes += 1
        lastPassSeconds = seconds
    }
}
