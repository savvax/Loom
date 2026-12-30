import AppKit

public enum LoomPreviewWindow {
    public static func run(_ configuration: LoomEditorConfiguration) {
        let app = NSApplication.shared
        app.setActivationPolicy(.regular)
        let pane = LoomPreviewPane(configuration: configuration)
        let window = NSWindow(contentRect: pane.frame, styleMask: [.titled, .closable, .resizable, .miniaturizable], backing: .buffered, defer: false)
        window.title = configuration.title
        window.colorSpace = .sRGB
        window.contentView = pane
        window.center()
        window.makeKeyAndOrderFront(nil)
        pane.update(source: configuration.source, immediately: true)
        NotificationCenter.default.addObserver(forName: NSWindow.willCloseNotification, object: window, queue: .main) { _ in exit(0) }
        app.activate(ignoringOtherApps: true)
        app.run()
    }
}
