#if LOOM_PHONE_LAB
import Foundation
import CLoomHost
import LoomCore
import LoomRenderer

private var screen: Screen?

@_cdecl("loom_android_start")
public func start() -> Bool {
    do {
        let data = try Data(contentsOf: URL(fileURLWithPath: "page.loomb"))
        let theme = try Palette(file: nil, name: FileManager.default.fileExists(atPath: "dark") ? "dark" : "day")
        screen = try Screen(.init(document: Document(data: data), title: "", size: .zero, theme: theme,
            images: Images(icons: nil, media: nil), environment: Environment(nil), libraries: .standard, clock: Clock(runs: true)))
        screen?.scrollingByTouch = true
        loom_host_on_glide(scroll)
        return loom_host_run("Lab", 360, 800, frame, { _, _, _, _, _, _ in }, { _, _, _, _, _ in }, { _, _, _ in })
    } catch {
        loom_android_log(String(describing: error))
        return false
    }
}

@_cdecl("loom_android_frame")
public func frame(_ width: Float, _ height: Float, _ scale: Float, _ time: Double) {
    screen?.frame(CGSize(width: Double(width), height: Double(height)), scale: Double(scale), time: time)
}

@_cdecl("loom_android_scroll")
public func scroll(_ x: Float, _ y: Float, _ dx: Float, _ dy: Float) -> Bool {
    screen?.scroll(CGPoint(x: Double(x), y: Double(y)), dx: Double(dx), dy: Double(dy), precise: true) ?? false
}
#endif
