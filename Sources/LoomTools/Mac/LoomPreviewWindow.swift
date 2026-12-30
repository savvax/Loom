import AppKit

public enum LoomPreviewWindow {
    private static var observers: [NSWindow: NSObjectProtocol] = [:]

    public static func run(_ configuration: LoomEditorConfiguration) {
        let app = NSApplication.shared
        let standalone = !app.isRunning
        if standalone {
            app.setActivationPolicy(.regular)
        }
        let pane = LoomPreviewPane(configuration: configuration)
        let window = NSWindow(contentRect: pane.frame, styleMask: [.titled, .closable, .resizable, .miniaturizable], backing: .buffered, defer: false)
        window.isReleasedWhenClosed = false
        window.title = configuration.title
        window.colorSpace = .sRGB
        window.contentView = pane
        window.center()
        window.makeKeyAndOrderFront(nil)
        pane.update(source: configuration.source, immediately: true)
        observers[window] = NotificationCenter.default.addObserver(forName: NSWindow.willCloseNotification, object: window, queue: .main) { _ in
            if let observer = observers.removeValue(forKey: window) {
                NotificationCenter.default.removeObserver(observer)
            }
            pane.release()
            if standalone {
                app.stop(nil)
            }
        }
        guard standalone else { return }
        app.activate(ignoringOtherApps: true)
        app.run()
    }
}
