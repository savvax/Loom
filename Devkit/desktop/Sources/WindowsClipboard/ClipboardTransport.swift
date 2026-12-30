#if os(Windows) && LOOM_PLATFORM_SERVICES
import CLoomHost
import Foundation
import PlatformWindows

final class ClipboardTransport: WindowsClipboardTransport {
    private static let standard: [WindowsClipboardFormat: String] = [
        .unicodeText: "CF_UNICODETEXT", .dropFiles: "CF_HDROP", .dib: "CF_DIB", .dibV5: "CF_DIBV5",
    ]
    private static let calls = NSLock()
    private static var found: [String] = []

    var sequenceNumber: UInt32 { loom_pasteboard_sequence() }

    func availableFormats() -> [WindowsClipboardFormat] {
        let names = Self.calls.withLock {
            loom_pasteboard_formats { ClipboardTransport.found = String(cString: $0).split(separator: "\n").map(String.init) }
            return Self.found
        }
        return names.map { name in Self.standard.first { $0.value == name }?.key ?? .registered(name) }
    }

    func read(_ format: WindowsClipboardFormat) -> Data? {
        guard let name = Self.name(format) else { return nil }
        return Self.calls.withLock {
            var size: Int64 = 0
            guard Self.finish({ size = loom_pasteboard_read(name, .max) }) else { return nil }
            var bytes = [UInt8](repeating: 0, count: Int(size))
            return loom_pasteboard_take(&bytes, bytes.count) ? Data(bytes) : nil
        }
    }

    func write(_ entries: [WindowsClipboardEntry], expecting sequence: UInt32?) -> Bool {
        let names = entries.compactMap { Self.name($0.format) }
        guard names.count == entries.count else { return false }
        return Self.calls.withLock {
            for (name, entry) in zip(names, entries) { loom_pasteboard_give(name, [UInt8](entry.data), entry.data.count) }
            return Self.finish { _ = sequence.map(loom_pasteboard_replace) ?? loom_pasteboard_offer() }
        }
    }

    static func copy(_ text: String) -> Bool {
        calls.withLock {
            loom_pasteboard_give("text/plain;charset=utf-8", Array(text.utf8), text.utf8.count)
            return finish { _ = loom_pasteboard_offer() }
        }
    }

    private static func finish(_ attempt: () -> Void) -> Bool {
        while true {
            let turn = Int(loom_pasteboard_turn(Task.isCancelled))
            guard turn == LOOM_PASTEBOARD_TRY else { return turn == LOOM_PASTEBOARD_DONE }
            attempt()
        }
    }

    private static func name(_ format: WindowsClipboardFormat) -> String? {
        if case let .registered(name) = format { return name }
        return standard[format]
    }
}
#endif
