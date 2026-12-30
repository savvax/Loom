#if LOOM_PLATFORM_SERVICES
import Foundation
import PlatformServices
import XCTest
@testable import WindowsClipboard

final class InheritedSecretsTests: XCTestCase {
    private final class Store: PlatformSecrets {
        var value: Data?
        var onList: (() throws -> Void)?
        var failure: Error?

        func services(prefix: String) throws -> [String] { ["s"] }
        func accounts(service: String) throws -> [String] { try onList?(); return value == nil ? [] : ["a"] }
        func read(service: String, account: String) throws -> Data? {
            if let failure { throw failure }
            return value
        }
        func add(_ secret: Data, service: String, account: String) throws { value = secret }
        func replace(_ secret: Data, service: String, account: String) throws -> Bool {
            guard value != nil else { return false }
            value = secret
            return true
        }
        func remove(service: String, account: String) throws { value = nil }
    }

    private let own = Store(), earlier = Store()
    private let folder = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
    private var taken: URL { folder.appendingPathComponent("taken") }
    private var secrets: InheritedSecrets { InheritedSecrets(own: own, earlier: earlier, taken: taken) }
    override func tearDown() { try? FileManager.default.removeItem(at: folder) }

    func testEmptyValueAndRestartAcrossTheBridge() throws {
        earlier.value = Data()
        XCTAssertEqual(try secrets.read(service: "s", account: "a"), Data())
        XCTAssertEqual(own.value, Data())
        XCTAssertTrue(try secrets.replace(Data([0xff]), service: "s", account: "a"))
        XCTAssertEqual(try secrets.read(service: "s", account: "a"), Data([0xff]))
        try secrets.remove(service: "s", account: "a")
        XCTAssertNil(try secrets.read(service: "s", account: "a"))
        XCTAssertEqual(earlier.value, Data())
    }

    func testUnreadableListAndUnexpectedStoreErrors() throws {
        earlier.value = Data([1])
        try FileManager.default.createDirectory(at: taken, withIntermediateDirectories: true)
        XCTAssertThrowsError(try secrets.read(service: "s", account: "a")) { XCTAssertEqual($0 as? PlatformSecretsError, .failed) }
        own.value = Data([2])
        XCTAssertEqual(try secrets.read(service: "s", account: "a"), own.value)
        XCTAssertThrowsError(try secrets.remove(service: "s", account: "a"))
        own.failure = NSError(domain: "synthetic", code: 17, userInfo: [NSLocalizedDescriptionKey: "private"])
        XCTAssertThrowsError(try secrets.read(service: "s", account: "a")) { XCTAssertEqual($0 as? PlatformSecretsError, .failed) }
    }

    func testConcurrentListChangeStopsRemoval() throws {
        earlier.value = Data([1])
        own.value = Data([2])
        let other = Data(#"[{"service":"s","account":"b"}]"#.utf8)
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        earlier.onList = { [taken] in try other.write(to: taken, options: .atomic) }
        XCTAssertThrowsError(try secrets.remove(service: "s", account: "a"))
        XCTAssertEqual(try Data(contentsOf: taken), other)
        XCTAssertEqual(own.value, Data([2]))
    }
}
#endif
