#if LOOM_PLATFORM_SERVICES
import Foundation
import PlatformServices
import PlatformWindows
import XCTest
@testable import WindowsClipboard

final class PlatformTests: XCTestCase {
    #if os(Windows)
    func testCameraSessionsWaitForStartBeforeRequestingAccess() throws {
        let platform = WindowsPlatform(FakeOwner())
        XCTAssertTrue(platform.captureDevices === platform.captureDevices)
        let first = try XCTUnwrap(platform.makeCameraSession(uniqueID: "missing"))
        let second = try XCTUnwrap(platform.makeCameraSession(uniqueID: "missing"))
        XCTAssertFalse(first === second)
        first.stop()
        second.stop()
    }

    func testTheSystemProxyComesFromWindows() {
        XCTAssertTrue(WindowsPlatform(FakeOwner()).systemProxy as? WindowsSystemProxy === WindowsSystemProxy.system)
    }
    #endif

    func testRegistryAndNamedBoards() {
        let saved = Platform.current
        defer { Platform.install(saved) }
        let owner = FakeOwner()
        Platform.install(WindowsPlatform(owner))
        let host = Platform.current
        let general = host.pasteboard
        let helper = IsolatedHelper(name: "helper", operations: [.echo])
        XCTAssertTrue(host.isolatedService(helper) === host.isolatedService(helper))
        XCTAssertTrue(general.copy("system 👋"))
        XCTAssertEqual(owner.availableFormats(), [.unicodeText])
        XCTAssertEqual(general.string(forType: .string), "system 👋")
        let count = general.changeCount
        let drag = host.pasteboard(named: "drag")
        XCTAssertTrue(drag.copy("local"))
        XCTAssertTrue(host.pasteboard(named: "drag") === drag)
        XCTAssertEqual(host.pasteboard(named: "drag").string(forType: .string), "local")
        XCTAssertNil(host.pasteboard(named: "other").string(forType: .string))
        XCTAssertEqual(general.changeCount, count)
        XCTAssertEqual(general.string(forType: .string), "system 👋")
        XCTAssertEqual(host.screens.captureAvailable, host.screenSharing != nil)
    }

    func testServicesWithoutAWindowsVersionComeFromTheInstalledPlatform() {
        let base = Platform.current
        let platform = WindowsPlatform(FakeOwner())
        #if os(Windows)
        XCTAssertTrue(platform.userVerification is WindowsUserVerification)
        XCTAssertEqual(platform.biometricsAvailable, platform.userVerification.biometry.isAvailable)
        XCTAssertTrue(platform.filePreviews is WindowsFilePreviews)
        XCTAssertTrue(platform.screenSharing is WindowsScreenSharing && !platform.screens.captureAvailable)
        #else
        XCTAssertTrue(platform.userVerification === base.userVerification)
        XCTAssertEqual(platform.biometricsAvailable, base.biometricsAvailable)
        XCTAssertTrue(platform.filePreviews === base.filePreviews)
        #endif
        XCTAssertTrue(platform.mapSnapshots === base.mapSnapshots)
        XCTAssertTrue(platform.formulaFonts === base.formulaFonts)
        XCTAssertEqual(platform.distanceString(meters: 1_500), base.distanceString(meters: 1_500))
        let sound = PlatformAACEncoderConfiguration(outputSampleRate: 48_000, outputChannels: 2, bitRate: 128_000)
        XCTAssertEqual(platform.makeAACEncoder(sound) == nil, base.makeAACEncoder(sound) == nil)
        let video = PlatformH264EncoderConfiguration(width: 320, height: 240, frameRate: 30, keyFrameInterval: 30, bitRate: 500_000, timescale: 600)
        XCTAssertEqual(platform.makeH264Encoder(video) == nil, base.makeH264Encoder(video) == nil)
    }

    #if os(Windows)
    func testTheWindowKeepsTheServicesOfTheProgram() {
        let saved = Platform.current, audio = HeadlessAudio()
        defer { Platform.install(saved) }
        let program = Platform.headless(audio: audio)
        Platform.install(program)
        let helper = IsolatedHelper(name: "helper", operations: [.echo])
        for _ in 0 ..< 2 {
            WindowsPlatform.install()
            XCTAssertTrue((Platform.current as? WindowsPlatform)?.base === program)
            XCTAssertTrue(Platform.current.audio === audio)
            XCTAssertFalse(Platform.current.isolatedService(helper) === program.isolatedService(helper))
        }
    }
    #endif

    func testIdleTimeComesFromTheReadings() {
        let input = WindowsPlatform(FakeOwner(), idle: { 90 }).input
        XCTAssertEqual(input.idleTime, 90)
        XCTAssertEqual(input.interactionIdleTime, 90)
    }

    func testDrivePathDoesNotAdvertiseURL() {
        let owner = FakeOwner()
        let board = WindowsPlatform(owner).pasteboard
        let path = #"C:\Users\A\report.txt"#
        XCTAssertTrue(owner.copy(path))
        XCTAssertEqual(board.types, [.string])
        XCTAssertEqual(board.availableType(from: [.url, .string]), .string)
        XCTAssertNil(board.string(forType: .url))
        XCTAssertEqual(board.string(forType: .string), path)
    }

    func testFormatPriorityAndOwnershipChange() throws {
        let owner = FakeOwner()
        let board = WindowsPlatform(owner).pasteboard
        board.declareTypes([.url, .string])
        board.addTypes([.png, .png])
        XCTAssertNil(board.availableType(from: [.url, .string, .png]))
        XCTAssertTrue(board.setString("https://example.org/", forType: .url))
        XCTAssertTrue(board.setString("website", forType: .string))
        XCTAssertTrue(board.setData(Data([1, 2, 3]), forType: .png))
        XCTAssertTrue(board.canReadImage)
        XCTAssertEqual(board.availableType(from: [.html, .png, .string]), .png)
        XCTAssertEqual(board.availableType(from: [.string, .url]), .string)
        XCTAssertEqual(board.string(forType: .string), "website")
        XCTAssertEqual(board.string(forType: .url), "https://example.org/")
        XCTAssertEqual(board.data(forType: .png), Data([1, 2, 3]))
        XCTAssertFalse(board.setData(Data([0xff]), forType: .string))
        XCTAssertTrue(owner.copy("another app"))
        XCTAssertFalse(board.setData(Data([4]), forType: .png))
        XCTAssertEqual(board.types, [.string])
        XCTAssertEqual(board.string(forType: .string), "another app")
        XCTAssertTrue(board.copy("replacement"))
        XCTAssertNil(board.data(forType: .png))
    }

    func testAPlainBitmapIsReadAsPNG() throws {
        let owner = FakeOwner(), pixels = Data([255, 0, 0, 255, 0, 0, 0, 255])
        owner.entries = try [WindowsClipboardEntry(format: .dib, data: XCTUnwrap(WindowsClipboardCodec.encodeDIB(width: 2, height: 1, premultipliedRGBA: pixels)))]
        let board = WindowsPlatform(owner).pasteboard
        XCTAssertEqual(board.availableType(from: [.string, .png]), .png)
        XCTAssertEqual(board.data(forType: .png)?.prefix(8), Data([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]))
        owner.entries = [WindowsClipboardEntry(format: .dib, data: Data([1, 2, 3]))]
        XCTAssertNil(board.data(forType: .png))
    }

    func testListingTypesReadsNothing() {
        let owner = FakeOwner(), reader = WindowsPlatform(owner).pasteboard, message = PlatformPasteboardType("TelegramRichTextMessagePboardType")
        owner.entries = [.png, .html, .registered(message.rawValue), .dropFiles, .registered("Ole Private Data")].map { WindowsClipboardEntry(format: $0, data: Data([1])) }
        XCTAssertEqual(Set(reader.types), [.png, .html, message, .fileNames, .fileURL, PlatformPasteboardType("Ole Private Data")])
        XCTAssertTrue(reader.canReadImage)
        XCTAssertFalse(reader.hasString)
        XCTAssertEqual(owner.reads, 0)
    }

    func testPictureFormatsKeepTheirPriorityAndTransparency() throws {
        let owner = FakeOwner(), reader = WindowsPlatform(owner).pasteboard
        let flat = try WindowsClipboardEntry(format: .dib, data: XCTUnwrap(WindowsClipboardCodec.encodeDIB(width: 1, height: 1, premultipliedRGBA: Data([255, 127, 127, 255]))))
        let alpha = try XCTUnwrap(PlatformPNG.encode(width: 1, height: 1, premultipliedRGBA: [128, 0, 0, 128]))
        let opaque = try XCTUnwrap(PlatformPNG.encode(width: 1, height: 1, premultipliedRGBA: [255, 127, 127, 255]))
        let words: [UInt32] = [124, 1, .max, 0x0020_0001, 3, 4, 0, 0, 0, 0, 0x00ff_0000, 0x0000_ff00, 0x0000_00ff, 0xff00_0000]
        let header = words.flatMap { word in (0..<4).map { UInt8(truncatingIfNeeded: word >> ($0 * 8)) } }
        let bitmapV5 = WindowsClipboardEntry(format: .dibV5, data: Data(header + Array(repeating: 0, count: 68) + [0, 0, 255, 128]))
        owner.entries = [bitmapV5]
        XCTAssertEqual(reader.availableType(from: [.png]), .png, "A CF_DIBV5-only picture is discoverable")
        XCTAssertEqual(reader.data(forType: .png), alpha, "CF_DIBV5 keeps its alpha")
        for entries in [[bitmapV5, flat], [flat, bitmapV5]] {
            owner.entries = entries
            XCTAssertEqual(reader.data(forType: .png), alpha, "CF_DIBV5 keeps its alpha")
        }
        for encoded in [opaque, Data([0xff, 0, 0xab])] {
            owner.entries = [flat, bitmapV5, WindowsClipboardEntry(format: .png, data: encoded)]
            XCTAssertEqual(reader.data(forType: .png), encoded, "PNG wins over CF_DIBV5")
        }
        owner.entries = [WindowsClipboardEntry(format: .dibV5, data: Data()), flat]
        XCTAssertEqual(reader.data(forType: .png), opaque, "CF_DIB remains the fallback for a CF_DIBV5 that Rust refuses")
        owner.entries = [WindowsClipboardEntry(format: .dib, data: Data([0xff, 0, 0xab]))]
        XCTAssertNil(reader.data(forType: .png))
        XCTAssertEqual(WindowsClipboardCodec.maxPayloadBytes, 64 << 20, "The limit of a picture in Rust")
    }

    func testFileItemsAndMixedPayload() throws {
        let board = WindowsPlatform(FakeOwner()).pasteboard
        let paths = [#"C:\folder\a #1"#, #"D:\東京\b"#, #"\\host\共享\two.txt"#, "\\\\host\\\u{0301}share\\\u{0308}e\u{0301}.txt"]
        let urls = try ["file:///C:/folder/a%20%231", "file:///D:/%E6%9D%B1%E4%BA%AC/b", "file:////host/%E5%85%B1%E4%BA%AB/two.txt", "file:////host/%CC%81share/%CC%88e%CC%81.txt"].map { try XCTUnwrap(URL(string: $0)) }
        XCTAssertTrue(board.writeFileURLs(urls))
        XCTAssertTrue(board.setString("caption", forType: .string))
        XCTAssertEqual(board.filePaths, paths)
        XCTAssertEqual(board.pasteboardItems.compactMap(\.fileURL), urls)
        XCTAssertEqual(board.string(forType: .fileURL), urls.first?.absoluteString)
        XCTAssertEqual(board.availableType(from: [.png, .fileNames, .string]), .fileNames)
        XCTAssertEqual(board.availableType(from: [.string, .fileURL]), .string)
        XCTAssertTrue(board.copy("clear"))
        XCTAssertNil(board.filePaths)
    }

    func testCopyImagePublishesPNGAndABitmapAndPreservesThemOnUpdate() throws {
        let owner = FakeOwner()
        let board = WindowsPlatform(owner).pasteboard
        XCTAssertTrue(board.setString("old", forType: .string))
        let image = try XCTUnwrap(PlatformImage(width: 2, height: 1, pixels: PlatformPixels(premultipliedRGBA: Data([0, 0, 0, 0, 255, 0, 0, 255]))))
        let bitmap = try XCTUnwrap(WindowsClipboardCodec.encodeDIB(width: 2, height: 1, premultipliedRGBA: Data([0, 0, 0, 0, 255, 0, 0, 255])))
        XCTAssertTrue(board.copyImage(image))
        let expected = try XCTUnwrap(board.data(forType: .png))
        XCTAssertEqual(expected.prefix(8), Data([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]))
        XCTAssertEqual(owner.read(.dib), bitmap)
        XCTAssertNil(owner.read(.dibV5))
        XCTAssertNil(board.string(forType: .string))
        let revision = board.changeCount
        XCTAssertTrue(board.setString("caption", forType: .string))
        XCTAssertEqual(board.changeCount, revision + 1)
        XCTAssertEqual(board.data(forType: .png), expected)
        XCTAssertEqual(owner.read(.dib), bitmap)
    }

    func testWriteSupportsFilesImagesAndMixedPayload() throws {
        let board = WindowsPlatform(FakeOwner()).pasteboard
        let url = try XCTUnwrap(URL(string: "file:///C:/folder/a"))
        let image = try XCTUnwrap(PlatformImage(width: 1, height: 1, pixels: PlatformPixels(premultipliedRGBA: Data([1, 2, 3, 255]))))
        XCTAssertTrue(board.write(fileURLs: [url], images: []))
        XCTAssertNil(board.data(forType: .png))
        XCTAssertEqual(board.filePaths, [#"C:\folder\a"#])
        XCTAssertTrue(board.write(fileURLs: [], images: [image]))
        XCTAssertNil(board.filePaths)
        XCTAssertNotNil(board.data(forType: .png))
        XCTAssertTrue(board.write(fileURLs: [url], images: [image]))
        XCTAssertTrue(board.setString("caption", forType: .string))
        XCTAssertEqual(board.filePaths, [#"C:\folder\a"#])
        XCTAssertNotNil(board.data(forType: .png))
        XCTAssertEqual(board.string(forType: .string), "caption")
    }

    func testAnUnreadablePictureLeavesTheClipboardAlone() throws {
        let board = WindowsPlatform(FakeOwner()).pasteboard
        XCTAssertTrue(board.writeFileURLs([try XCTUnwrap(URL(string: "file:///C:/folder/a"))]))
        let count = board.changeCount
        XCTAssertFalse(board.copyImage(PlatformImage(width: 1, height: 1, storage: UnreadableImage())))
        XCTAssertEqual(board.changeCount, count)
        XCTAssertEqual(board.filePaths, [#"C:\folder\a"#])
    }

    private final class UnreadableImage: PlatformImageStorage {
        func pixels() -> PlatformPixels? { nil }
    }
}
#endif
