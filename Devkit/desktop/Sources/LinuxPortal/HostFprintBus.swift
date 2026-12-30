import CLoomHost
import Foundation
import HostInput
import PlatformLinux
import PlatformServices

final class HostFprintBus: FprintBus {
    typealias Send = (UInt32, String, String) -> Bool
    private static let lock = NSLock()
    private static var connected: HostFprintBus?
    private static var next: UInt64 = 0
    private let lock = NSLock()
    private var disconnected = false
    private var texts: [UInt32: [String]] = [:]
    private let replies = HostReplies<[String]?>()
    private var lastSteps: [String: UInt32] = [:]
    private let statuses = HostEventObservers<(devices: Set<String>, result: String, isDone: Bool)>()
    private let losses = HostObservers()
    private let send: Send
    let generation: UInt64

    init(generation: UInt64 = 0, send: Send? = nil) {
        self.generation = generation
        self.send = send ?? { loom_fprint_call(generation, $0, $1, $2) }
    }

    static var current: HostFprintBus? { lock.withLock { connected } }
    static func connect(send: Send? = nil, open: (() -> Bool)? = nil) -> HostFprintBus? {
        lock.withLock {
            if let connected { return connected }
            guard next < .max else { return nil }
            next += 1
            let bus = HostFprintBus(generation: next, send: send)
            let opened = open?() ?? loom_fprint_connect(next) { generation, kind, id, code, text in
                HostFprintBus.route(generation, kind, id, code, String(cString: text))
            }
            guard opened else { return nil }
            connected = bus
            return bus
        }
    }

    static func route(_ generation: UInt64, _ kind: UInt32, _ id: UInt32, _ code: UInt32, _ text: String) {
        guard let bus = current, bus.generation == generation else { return }
        bus.receive(kind, id: id, code: code, text: text)
    }

    static func clearConnection(_ bus: HostFprintBus) { lock.withLock { if connected === bus { connected = nil } } }

    func defaultDevice(reply: @escaping (String?) -> Void) { call("GetDefaultDevice") { reply($0?.first) } }
    func enrolledFingers(device: String, reply: @escaping ([String]) -> Void) { call("ListEnrolledFingers", device) { reply($0 ?? []) } }
    func claim(device: String, reply: @escaping (Bool) -> Void) { call("Claim", device) { reply($0 != nil) } }
    func startVerification(device: String, reply: @escaping (Bool) -> Void) { call("VerifyStart", device) { reply($0 != nil) } }
    func stopVerification(device: String, reply: @escaping () -> Void) { call("VerifyStop", device) { _ in reply() } }
    func release(device: String, reply: @escaping () -> Void) { call("Release", device) { _ in reply() } }
    func onStatus(device: String, _ handler: @escaping (String, Bool) -> Void) -> PlatformObservation {
        statuses.add { if $0.devices.contains(device) { handler($0.result, $0.isDone) } }
    }
    func onServiceLoss(_ handler: @escaping () -> Void) -> PlatformObservation { losses.add(handler) }

    private func call(_ member: String, _ device: String = "", reply: @escaping ([String]?) -> Void) {
        let tracksStep = member != "ListEnrolledFingers"
        let call = lock.withLock { () -> (UInt32, UInt32?)? in
            guard !disconnected else { return nil }
            let id = replies.add(reply)
            texts[id] = []
            return (id, tracksStep ? lastSteps.updateValue(id, forKey: device) : nil)
        }
        guard let (id, previous) = call else { return reply(nil) }
        if !send(id, member, device) {
            lock.withLock {
                texts[id] = nil
                if tracksStep, lastSteps[device] == id { lastSteps[device] = previous }
            }
            replies.answer(id, nil)
        }
    }

    func receive(_ kind: UInt32, id: UInt32, code: UInt32, text: String) {
        let deliver: () -> Void = lock.withLock {
            guard !disconnected else { return {} }
            switch kind {
            case 1: texts[id]?.append(text); return {}
            case 2:
                let words = texts.removeValue(forKey: id), reply = replies.remove(id)
                return { reply?(code == 1 ? words : nil) }
            case 3:
                let devices = Set(lastSteps.filter { $0.value == id }.keys)
                return { [statuses] in statuses.notify((devices, text, code == 1)) }
            case 4, 5:
                disconnected = kind == 5
                texts.removeAll()
                lastSteps.removeAll()
                let pending = replies.removeAll()
                return { [self] in
                    if kind == 5 { Self.clearConnection(self) }
                    losses.notify()
                    pending.forEach { $0(nil) }
                }
            default: return {}
            }
        }
        deliver()
    }
}
