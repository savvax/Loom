import LoomCore

public enum LoomGallery {
    public static let messageFinderMaskName = "demo.message-finder.mask"

    package static let messageFinderLibrary = LoomLibrary(name: "finder", summary: "Message Finder presentation and navigation.", functions: [
        LoomFunction("avatarColor", ["peer"], access: .app, summary: "Placeholder color for a sender."),
        LoomFunction("initials", ["title", "kind"], access: .app, summary: "Initials for a sender."),
        LoomFunction("time", ["timestamp"], access: .app, summary: "Time of day in the current locale."),
        LoomFunction("open", ["messageId", "threadId"], kind: .action, access: .app, summary: "Show the message in its chat.")
    ])
}
