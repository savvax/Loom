#if LOOM_PLATFORM_SERVICES
import Foundation
import PlatformWindows

final class FakeOwner: WindowsClipboardTransport {
    private(set) var sequenceNumber: UInt32 = 0
    private(set) var reads = 0
    var entries: [WindowsClipboardEntry] = []

    func availableFormats() -> [WindowsClipboardFormat] { entries.map(\.format) }

    func read(_ format: WindowsClipboardFormat) -> Data? {
        reads += 1
        return entries.first { $0.format == format && !$0.data.isEmpty }?.data
    }

    func write(_ entries: [WindowsClipboardEntry], expecting sequence: UInt32?) -> Bool {
        guard sequence == nil || sequence == sequenceNumber else { return false }
        sequenceNumber &+= 1
        self.entries = entries
        return true
    }

    func copy(_ text: String) -> Bool {
        write([WindowsClipboardEntry(format: .unicodeText, data: WindowsClipboardCodec.encodeUnicodeText(text))], expecting: nil)
    }
}
#endif
