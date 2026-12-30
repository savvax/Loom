#if LOOM_PLATFORM_SERVICES
import CLoomHost
import Foundation
import PlatformServices

final class InheritedSecrets: PlatformSecrets {
    private let own: PlatformSecrets, earlier: PlatformSecrets, taken: URL
    private static let lock = NSLock()

    init(own: PlatformSecrets, earlier: PlatformSecrets, taken: URL) { (self.own, self.earlier, self.taken) = (own, earlier, taken) }

    private func takenNames() throws -> Data? {
        if PlatformFiles.kind(taken) == .missing { return nil }
        guard let bytes = PlatformFiles.contents(taken, maximumLength: 1 << 20) else { throw PlatformSecretsError.failed }
        return Data(bytes)
    }

    private func answer(_ request: UInt32, _ parts: [Data], _ snapshot: inout Data?) throws -> [Data]? {
        if request == 30, parts.isEmpty {
            snapshot = try takenNames()
            return snapshot.map { [$0] }
        }
        if request == 31, parts.count == 1 {
            try FileManager.default.createDirectory(at: taken.deletingLastPathComponent(), withIntermediateDirectories: true)
            try PlatformFiles.withExclusiveLock(at: taken.appendingPathExtension("lock")) {
                guard try takenNames() == snapshot, PlatformFiles.save([UInt8](parts[0]), to: taken) else { throw PlatformSecretsError.failed }
            }
            return []
        }
        let store = request < 20 ? own : earlier
        let names = try parts.suffix(2).map { data in
            guard let name = String(data: data, encoding: .utf8) else { throw PlatformSecretsError.failed }
            return name
        }
        switch (request, parts.count) {
        case (10, 1), (20, 1): return try store.services(prefix: names[0]).map { Data($0.utf8) }
        case (11, 1), (21, 1): return try store.accounts(service: names[0]).map { Data($0.utf8) }
        case (12, 2), (22, 2): return try store.read(service: names[0], account: names[1]).map { [$0] }
        case (13, 3): try own.add(parts[0], service: names[0], account: names[1])
        case (14, 3): return try own.replace(parts[0], service: names[0], account: names[1]) ? [] : nil
        case (15, 2): try own.remove(service: names[0], account: names[1])
        default: throw PlatformSecretsError.failed
        }
        return []
    }

    private func call(_ operation: UInt32, _ arguments: [Data]) throws -> [Data] {
        try Self.lock.withLock {
            loom_inherited_begin(operation)
            defer { loom_inherited_finish() }
            var snapshot: Data?
            var (given, status, thrown): ([Data], UInt32, PlatformSecretsError) = (arguments, 0, .failed)
            while true {
                for part in given { loom_inherited_give([UInt8](part), part.count) }
                let request = loom_inherited_step(status)
                var parts: [Data] = []
                for index in 0..<loom_inherited_count() {
                    var bytes = [UInt8](repeating: 0, count: loom_inherited_size(index))
                    guard loom_inherited_take(index, &bytes, bytes.count) else { throw PlatformSecretsError.failed }
                    parts.append(Data(bytes))
                }
                if request == 0 { return parts }
                if request < 10 { throw request == 2 ? thrown : PlatformSecretsError.failed }
                do {
                    let answered = try answer(request, parts, &snapshot)
                    (given, status) = (answered ?? [], answered == nil ? 1 : 0)
                } catch { (given, status, thrown) = ([], 2, error as? PlatformSecretsError ?? .failed) }
            }
        }
    }

    private func texts(_ operation: UInt32, _ name: String) throws -> [String] { try call(operation, [Data(name.utf8)]).map { String(decoding: $0, as: UTF8.self) } }

    func services(prefix: String) throws -> [String] { try texts(0, prefix) }
    func accounts(service: String) throws -> [String] { try texts(1, service) }
    func read(service: String, account: String) throws -> Data? { try call(2, [Data(service.utf8), Data(account.utf8)]).first }
    func add(_ secret: Data, service: String, account: String) throws { _ = try call(3, [secret, Data(service.utf8), Data(account.utf8)]) }
    func replace(_ secret: Data, service: String, account: String) throws -> Bool { try !call(4, [secret, Data(service.utf8), Data(account.utf8)]).isEmpty }
    func remove(service: String, account: String) throws { _ = try call(5, [Data(service.utf8), Data(account.utf8)]) }
}
#endif
