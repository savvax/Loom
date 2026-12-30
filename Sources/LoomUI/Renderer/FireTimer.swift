import CLoomBridge
import Foundation
import LoomBridge
import LoomCore

enum FireTimerEvent: String { case half, timeout }

final class FireTimer {
    var state: LoomBridgeObject?
    var marks = [LoomFireMark](repeating: .init(), count: 130)

    static func of(_ e: Element) -> FireTimer { e.drawn(by: FireTimer()) }
}

extension Painter {
    func fireTimer(_ e: Element, _ c: Canvas, _ bounds: CGRect, _ visible: Area, sendsEvents: Bool) {
        let timer = FireTimer.of(e), s = e.style, wall = wall, start = time
        let listed = (s.steps.asList ?? []).compactMap { ColorRef($0).flatMap { palette.ink($0) } }
        let inks = listed.isEmpty ? [palette.ink(s.foreground ?? s.tint, "accent")] : Array(listed.prefix(16))
        let colors = inks.map { LoomFireColor(red: $0.r, green: $0.g, blue: $0.b, alpha: $0.a) }
        var look = LoomFireLook(width: Double(bounds.width), height: Double(bounds.height), deadline: s.value, timeout: s.maxValue, line: Double(s.lineWidth ?? 2), disc: Double(s.inset),
                                wall: 0, time: 0, density: Double(scale) * c.t.magnitude,
                                seed: timer.state != nil || GlassHost.capturing ? 0 : .random(in: .min ... .max), paused: s.hold, sparks: s.markers.isTruthy && trusted, events: false)
        let isSeen = !c.t.area(bounds).shared(visible).isEmpty && !RenderWindows.current.isOccluded
        var action = sendsEvents ? s.onChange : nil, due: Double?
        play { [self] elapsed in
            (look.wall, look.time, look.events) = (wall(), start + elapsed, action != nil)
            let drawing = loom_fire_draw(timer.state?.id ?? 0, look, colors, colors.count, &timer.marks, timer.marks.count)
            if timer.state == nil { timer.state = try? LoomBridgeObject(drawing.timer) }
            if let action {
                if drawing.half { fireTimerEvents.append((e, action, .half)) }
                if drawing.timeout { fireTimerEvents.append((e, action, .timeout)) }
                due = drawing.due.isFinite ? drawing.due : nil
            }
            action = nil
            for mark in timer.marks.prefix(drawing.marks) {
                let color = mark.color, ink = Ink(color.red, color.green, color.blue, color.alpha)
                if mark.stroke > 0 { c.arc(CGPoint(x: mark.x, y: mark.y), mark.radius, mark.from, mark.to, width: mark.stroke, ink) }
                else { c.fill(CGRect(x: mark.x, y: mark.y, width: mark.size, height: mark.size), Radii(mark.size / 2), ink) }
            }
            return isSeen && drawing.wait.isFinite ? drawing.wait : nil
        }
        if let due { again(due) }
    }
}
