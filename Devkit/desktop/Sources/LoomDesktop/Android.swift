#if LOOM_ANDROID_DEMO || LOOM_PHONE_LAB
import Foundation
import CLoomHost
import LoomCore
import LoomRenderer

private var screen: Screen?
#if LOOM_ANDROID_DEMO
private var home: Screen?
private var pendingAckSeq: UInt64 = 0

private func readImeText() -> String {
    let count = Int(loom_android_ime_text_len())
    guard count > 0 else { return "" }
    return String(decoding: (0..<count).map { loom_android_ime_text_byte(UInt32($0)) }, as: UTF8.self)
}

private func syncField(_ field: Field?, restart: Bool) {
    guard let field, let element = field.element else {
        loom_android_ime_state(0, 0, 0, "", 0, 0, -1, -1, 0, pendingAckSeq, restart)
        return
    }
    var flags: UInt32 = 0
    if LoomFieldStep.takesLines(element) { flags |= 1 }
    if element.kind == .searchField { flags |= 2 }
    if element.style.secure || Field.takesKeys(element) { flags |= 4 }
    if element.style.onTap != nil || element.kind == .searchField { flags |= 8 }
    if screen?.hasMultipleFields == true { flags |= 16 }
    let sel = field.editor.utf16Selection
    let marked = field.editor.utf16Marked
    loom_android_ime_state(UInt64(field.session), flags, Int32(field.edit.limit), field.edit.text,
        Int32(sel.start), Int32(sel.end), Int32(marked?.start ?? -1), Int32(marked?.end ?? -1),
        UInt64(field.editor.commitCount), pendingAckSeq, restart)
}

private func attach(_ loaded: Screen) -> Screen {
    loaded.emitted = { name, args in
        let summary = args.isEmpty ? name : "\(name) \(args.map(\.text).joined(separator: " "))"
        loom_android_log(summary)
        return true
    }
    loaded.onFieldSync = syncField
    return loaded
}
#endif

@_cdecl("loom_android_start")
public func start() -> Bool {
    do {
        #if LOOM_PHONE_LAB
        let data = try Data(contentsOf: URL(fileURLWithPath: "page.loomb"))
        let theme = try Palette(file: nil, name: FileManager.default.fileExists(atPath: "dark") ? "dark" : "day")
        screen = try Screen(.init(document: Document(data: data), title: "", size: .zero, theme: theme,
            images: Images(icons: nil, media: nil), environment: Environment(nil), libraries: .standard, clock: Clock(runs: true)))
        screen?.scrollingByTouch = true
        loom_host_on_glide(scroll)
        return loom_host_run("Lab", 360, 800, frame, { _, _, _, _, _, _ in }, { _, _, _, _, _ in }, { _, _, _ in })
        #else
        if FileManager.default.fileExists(atPath: "demo/android-ime.loom") {
            screen = try attach(Screen(Options(["demo/android-ime.loom"])))
            return true
        }
        let base = URL(fileURLWithPath: FileManager.default.currentDirectoryPath)
        let screens = try DemoScreens.list(base)
        let made = try attach(Screen(Options(["demo/home.loom"]), state: ["screens": DemoScreens.value(screens)]))
        made.emitted = { name, args in
            guard name == "open", let index = args.first?.asInt, screens.indices.contains(index) else { return false }
            do {
                screen = try attach(Screen(Options([screens[index].file.path])))
            } catch {
                loom_android_log(String(describing: error))
                home?.show(["problem": .string("\(error)")])
            }
            loom_host_redraw()
            return true
        }
        home = made
        screen = made
        return true
        #endif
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
    let moved = screen?.scroll(CGPoint(x: Double(x), y: Double(y)), dx: Double(dx), dy: Double(dy), precise: true) ?? false
    #if LOOM_ANDROID_DEMO
    screen?.exit()
    #endif
    return moved
}

#if LOOM_ANDROID_DEMO
@_cdecl("loom_android_tap")
public func tap(_ x: Float, _ y: Float, _ clicks: UInt32) {
    let point = CGPoint(x: Double(x), y: Double(y))
    screen?.down(point, button: 0, clicks: Int(clicks), modifiers: 0)
    screen?.up(point, button: 0, clicks: Int(clicks), modifiers: 0)
    screen?.exit()
}

@_cdecl("loom_android_hold_delay")
public func holdDelay(_ x: Float, _ y: Float) -> Double {
    screen?.holdDelay(CGPoint(x: Double(x), y: Double(y))) ?? -1
}

@_cdecl("loom_android_hold")
public func hold(_ x: Float, _ y: Float) {
    screen?.hold(CGPoint(x: Double(x), y: Double(y)))
}

@_cdecl("loom_android_back")
public func back(_ release: Bool) -> Bool {
    guard let current = screen else { return false }
    if current.editing {
        if release { current.key("escape", modifiers: 0) }
        return true
    }
    guard let home, current !== home else { return false }
    if release {
        screen = home
        loom_host_redraw()
    }
    return true
}

@_cdecl("loom_android_ime_batch")
public func imeBatch(_ session: UInt64, _ begin: Bool, _ seq: UInt64) -> Bool {
    pendingAckSeq = max(pendingAckSeq, seq)
    return screen?.ime(begin ? .beginBatch : .endBatch, session: session) ?? false
}

@_cdecl("loom_android_ime_compose")
public func imeCompose(_ session: UInt64, _ cursor: Int32, _ seq: UInt64) -> Bool {
    pendingAckSeq = max(pendingAckSeq, seq)
    return screen?.ime(.setComposingText, text: readImeText(), cursor: Int(cursor), session: session) ?? false
}

@_cdecl("loom_android_ime_commit")
public func imeCommit(_ session: UInt64, _ cursor: Int32, _ seq: UInt64) -> Bool {
    pendingAckSeq = max(pendingAckSeq, seq)
    return screen?.ime(.commitText, text: readImeText(), cursor: Int(cursor), session: session) ?? false
}

@_cdecl("loom_android_ime_compose_region")
public func imeComposeRegion(_ session: UInt64, _ start: Int32, _ end: Int32, _ seq: UInt64) -> Bool {
    pendingAckSeq = max(pendingAckSeq, seq)
    return screen?.ime(.setRegion, start: Int(start), end: Int(end), session: session) ?? false
}

@_cdecl("loom_android_ime_finish_compose")
public func imeFinishCompose(_ session: UInt64, _ seq: UInt64) -> Bool {
    pendingAckSeq = max(pendingAckSeq, seq)
    return screen?.ime(.finishComposition, session: session) ?? false
}

@_cdecl("loom_android_ime_selection")
public func imeSelection(_ session: UInt64, _ start: Int32, _ end: Int32, _ seq: UInt64) -> Bool {
    pendingAckSeq = max(pendingAckSeq, seq)
    return screen?.ime(.setSelection, start: Int(start), end: Int(end), session: session) ?? false
}

@_cdecl("loom_android_ime_replace")
public func imeReplace(_ session: UInt64, _ start: Int32, _ end: Int32, _ cursor: Int32, _ seq: UInt64) -> Bool {
    pendingAckSeq = max(pendingAckSeq, seq)
    return screen?.ime(.replaceText, text: readImeText(), start: Int(start), end: Int(end), cursor: Int(cursor), session: session) ?? false
}

@_cdecl("loom_android_ime_delete")
public func imeDelete(_ session: UInt64, _ before: Int32, _ after: Int32, _ codePoints: Bool, _ seq: UInt64) -> Bool {
    pendingAckSeq = max(pendingAckSeq, seq)
    return screen?.ime(codePoints ? .deleteCodePoints : .deleteAroundComposition, start: Int(before), end: Int(after), session: session) ?? false
}

@_cdecl("loom_android_ime_action")
public func imeAction(_ session: UInt64, _ action: UInt32, _ seq: UInt64) -> Bool {
    pendingAckSeq = max(pendingAckSeq, seq)
    return screen?.imePerformAction(action, session: session) ?? false
}

@_cdecl("loom_android_ime_dismiss")
public func imeDismiss(_ session: UInt64, _ seq: UInt64) {
    pendingAckSeq = max(pendingAckSeq, seq)
    screen?.imeDismissed(session: session)
}

@_cdecl("loom_android_stop")
public func stop() {
    screen = nil
}
#endif
#endif
