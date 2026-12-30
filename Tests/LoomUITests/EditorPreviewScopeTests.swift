import AppKit
@testable import LoomCore
import LoomUI
import XCTest
@testable import LoomTools

final class EditorPreviewScopeTests: XCTestCase {
    func testAPreviewPaneKeepsItsDocumentScopeAcrossSourceChanges() throws {
        _ = NSApplication.shared
        LoomCompilation.useInProcessCompiler()
        let scope = LoomDocumentScope()
        var config = LoomEditorConfiguration(title: "Pane", source: #"Text("One")"#,
                                             context: LoomUIContext(theme: .light, localize: { $0 }))
        config.documentScope = scope
        let pane = LoomPreviewPane(configuration: config)
        defer { pane.release() }
        func show(_ source: String) throws {
            pane.apply(.success(try EditorCompilation(source, prelude: nil, libraries: config.context.libraries,
                                                      trust: config.trust, modules: nil, sourceID: nil)))
        }
        try show(#"Text("One")"#)
        XCTAssertTrue(try XCTUnwrap(pane.preview).runtime.documentScope === scope)
        try show(#"Text("Two")"#)
        XCTAssertTrue(try XCTUnwrap(pane.preview).runtime.documentScope === scope)
    }

    func testAnEmptyPreviewPaneShowsTheCanvasOfItsAppearance() {
        _ = NSApplication.shared
        let pane = LoomPreviewPane(configuration: LoomEditorConfiguration(title: "Pane", source: "", context: LoomUIContext(theme: .light, localize: { $0 })))
        defer { pane.release() }
        for dark in [true, false, true] {
            pane.appearance = NSAppearance(named: dark ? .darkAqua : .aqua)
            XCTAssertEqual(pane.layer?.backgroundColor, EditorDesignPalette.canvasBackground(dark: dark).color.cgColor)
        }
    }
}
