#if LOOM_PLATFORM_SERVICES
import PlatformServices
import PlatformWindows
#endif
import XCTest
@testable import WindowsClipboard

final class DropTests: XCTestCase {
    func testSharedPathKeepsTheServerNameFromFoundation() throws {
        let url = try XCTUnwrap(URL(string: "file://xn--mnchen-3ya/share/a%20b"))
        let host = try XCTUnwrap(URLComponents(url: url, resolvingAgainstBaseURL: true)?.host)
        XCTAssertEqual(WindowsFormat.path(url), "\\\\\(host)\\share\\a b")
        for address in ["file://host%5Cdir/share/a", "file://host%2Fdir/share/a"] {
            XCTAssertNil(WindowsFormat.path(try XCTUnwrap(URL(string: address))))
        }
    }

    #if os(Windows) && LOOM_PLATFORM_SERVICES
    func testADroppedFileOfAShareCanBeRead() throws {
        let file = FileManager.default.temporaryDirectory.appendingPathComponent("\(UUID().uuidString) #1 東京.txt")
        try Data("from the share".utf8).write(to: file)
        defer { try? FileManager.default.removeItem(at: file) }
        let local = file.path.replacingOccurrences(of: "/", with: "\\"), path = #"\\localhost\"# + local.prefix(1) + "$" + local.dropFirst(2)
        let owner = FakeOwner(), board = WindowsPlatform(owner).pasteboard
        let header = Data([20] + [UInt8](repeating: 0, count: 15) + [1, 0, 0, 0])
        XCTAssertTrue(owner.write([WindowsClipboardEntry(format: .dropFiles, data: header + WindowsClipboardCodec.encodeUnicodeText(path) + [0, 0])], expecting: nil))
        let url = try XCTUnwrap(board.pasteboardItems.first?.fileURL)
        XCTAssertEqual(WindowsFormat.path(url), path)
        try XCTSkipUnless(FileManager.default.fileExists(atPath: "//localhost/C$"), "the drives of this computer are not shared")
        XCTAssertEqual(try String(contentsOf: url, encoding: .utf8), "from the share")
    }
    #endif
}
