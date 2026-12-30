# Loom code view and preview

The two views `LoomTools` gives a host for its developer screens: `LoomCodeEditorView`, code editing with completion and diagnostics, and `LoomPreviewPane`, a live preview with its events, state and element tree. Read it when you embed them in a host's Debug build. The command-line equivalents are in [cli.md](cli.md); the example pages are in [demo.md](demo.md). The engine has no editor window of its own: the host places the views, saves the source and opens its assistant.

```swift
import LoomTools
import LoomUI

let context = LoomUIContext(theme: .light, localize: { $0 })
var config = LoomEditorConfiguration(title: "settings.main", source: source, context: context, prelude: prelude)
config.trust = .user
let preview = LoomPreviewPane(configuration: config)
let editor = LoomCodeEditorView(frame: frame)
editor.setText(source, language: .loom)
editor.onChange = { preview.update(source: $0) }
preview.update(source: source, immediately: true)
```

## Trust

A host opens the preview with a configuration, and its `trust` decides what the preview may call:

| Factory | Trust |
|---|---|
| `LoomEditorConfiguration(title:source:context:…)` | `.user` unless you set `trust` |
| `LoomEditorConfiguration.bundledScreen(id:bundledURL:resolver:…)` | `.app` for the bundled screen, the resolver's `overrideTrust` once an override exists; uses the host's libraries like the running screen |
| `LoomEditorConfiguration.chatFile(name:source:…)` | `.untrusted` for any external file, whatever its name |

## Code

- **Typography & syntax theme.** SF Mono 12.5 pt (19 pt line height) with Day and Night palettes, current-line highlight, accent gutter bar, bounded bracket matching (`() [] {}`) that skips delimiters in strings and comments. With `LoomCodeEditorView.changedLines`, deleting trailing lines marks the last surviving line.
- **Diagnostics & inline previews.** Wavy error/warning squiggles, clickable gutter dots, inline diagnostic pills, hover cards for diagnostics and docs, inline color swatches next to theme color tokens (`.accent`, `.card`, …) and `#RRGGBB` literals, and inline SF Symbol thumbnails next to `Image("…")` / `RowIcon(name: "…")`. Click a gutter dot to jump to the diagnostic.
- The editor reuses the most recent document symbol scan for completion, signature help and hover. After an edit, the lexer can resume from a checkpoint on an unchanged line boundary outside strings and comments. The editor rebuilds symbol scopes from the resulting token stream and keeps ranges aligned with the editor’s UTF-16 offsets. Lexing errors use the same line-by-line recovery as a fresh scan.
- **Completion.** It appears while typing and on Esc or ⌃Space. Return or Tab accepts, ↑↓ move. Completing part of a Loom identifier replaces the whole name. If the call already has arguments or a block, completing its name keeps them. Each row shows a kind badge (`pure`, `action`, `source`, `async`, `component`, `modifier`, `view`, `library`, `timer`, `type`, `field`, `enum`, `state`, `token`, `string`), typed signature with parameter labels, required trust/permission badge (`app`, `user`, `chats.read`, …) and a one-line summary, alongside a live documentation detail pane (full summary, parameters, return shape and example). Backed by a cached per-library-set index (`LoomCompletionIndex`) so queries over thousands of items complete in well under 16 ms. It is context-aware and respects document trust and imports:
  - `import …` suggests libraries permitted by the document's trust (`.untrusted`, `.user`, `.app`);
  - `lib.` offers that imported library's functions. Large libraries are organized into subgroups (`lib.group.`). Source arguments with a fixed set of string values offer those values;
  - `await …` and `await(timeout: …) …` in actions suggest async library functions and local async helpers. Signature help and hover identify the overload used at the call site;
  - views, prelude components (from `LoomPrelude`), document components and functions, module exports, stdlib functions (including method syntax), timers (`after`, `every`, `debounce`, `throttle`, `.cancel()`), types and enum cases;
  - the plugin reference includes `plugin`, `network`, and manifest extension points. When comparing `context.point` or `input.point` to a string, completion offers the registered point names. Plugin calls run through the plugin compiler and host;
  - `.modifiers` (view modifiers, `Span` modifiers, and 3D modifiers inside `Scene3D`);
  - theme colour tokens inside `.color(.…)` / `.background(.…)`;
  - font styles in `.font(.…)` and enum values;
  - `$state` bindings and typed record fields (`record.field`);
  - l10n keys inside `l10n("…")`, image names inside `Image("…")` / `RowIcon(name: "…")`, and expressions inside `\(…)` string interpolation.
- **Signature help.** While typing arguments, a floating signature popover highlights the active parameter (positional or labelled) with its type and summary.
- **Hover docs & jump.** Hovering over any identifier in code opens a floating documentation popover showing the full entry (signature, kind, trust/permission, summary, parameters, return shape, example or prelude definition). ⌘-click or ⌥-click jumps to a document-local declaration (`state`, `component`, `func`, `type`, `enum`).
- **Editing keys.** In code, `() [] {} ""` auto-pair, Return between braces opens a block and typing a closer dedents. Inside strings and comments, brackets are ordinary text. An escaped quote at the end of a string keeps the closing quote. Code inside `\(…)` retains its usual pairing rules. ⌘/ comments the selected nonblank lines and preserves their line endings, ⌘S calls `onSave` and ⌘F opens Find. Edits support undo.

`LoomCodeEditorView` refreshes syntax colors from the full source when an edit touches an existing multiline comment or string. It keeps complete strings and comments before a lexing error and resumes highlighting on later lines. It highlights ordinary edited lines locally. It refreshes JSON syntax colors for the edited line when line boundaries and string escapes allow it. Edits that can affect other JSON lines use a full highlight.

## Preview

- **Updates.** `update(source:)` recompiles 120 ms after the last keystroke and keeps state across edits. The document fills the pane.
- **State, events and tree.** `stateSlots` lists the slots with their values and `setState(_:literal:)` changes one. `events` lists every `emit`. `treeRows` lists the elements with their kind, id, frame, layer count and flags (`hidden`, `culled` for an element without a rendered layer, `lazy n` for a lazy list).
- **Consent.** When `LoomEditorConsent` blocks a document, the pane shows its request with a review button in place of the preview.
- **Release.** `release()` stops the document's sources, timers and awaits.

## Local mockup images

Debug mockups can refer to an image beside the mockup with `Image("mockup:photo.png")`. For local files with a filesystem generation identifier, the built-in source reuses the image across slots and viewport sizes while that file generation stays the same. Its image cache targets 16 MiB and 64 entries. Hosts that provide a decoder keep their own loading and cancellation behavior.

## Rules and pitfalls

- Compiler diagnostic lines and columns identify the same token in LF and CRLF documents. The editor converts them to UTF-16 ranges for AppKit, underlining the full identifier or grapheme at the diagnostic location.

- The preview compiles at the configuration's `trust` (`.user` by default). Preview a plugin at `.user` and a widget at `.untrusted`, or calls that the host will reject work in the editor.
- The installed in-process compiler can reuse parsed syntax for an app-trusted file import when the source bytes match. Each compilation still resolves and validates imports, checks the module limits and links a fresh graph. The cache is bounded by entry count and retained source bytes.
- An override must keep every state slot of the bundled screen: `bundledScreen` reports one that drops a slot in `validate` ([overrides.md](../overrides.md)).
- Call `release()` on a pane you no longer show: it keeps its own `LoomView` and `LoomRustSession` alive.
- Headless shots of the preview draw host media and images as stubs unless the configuration supplies `media` and `images`.
