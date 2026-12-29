import Foundation
import LoomCore

enum ModalKeyResponse: Equatable {
    case pass
    case dismiss
    case escape

    init(_ code: UInt16, receives: Bool, dismissesOnAnyKey: Bool, composing: @autoclosure () -> Bool) {
        if !receives {
            self = .pass
        } else if dismissesOnAnyKey {
            self = .dismiss
        } else if composing() {
            self = .pass
        } else {
            self = LoomDocumentModal.Input(keyCode: code) == .escape ? .escape : .pass
        }
    }

    var consumesKey: Bool { self == .escape }
}

struct ModalOutsidePress {
    private var began = false

    mutating func begin(_ accepts: Bool, at point: CGPoint, bounds: CGRect, container: CGRect) {
        began = accepts && bounds.contains(point) && !container.contains(point)
    }

    mutating func end(at point: CGPoint, bounds: CGRect, container: CGRect) -> Bool {
        defer { began = false }
        return began && bounds.contains(point) && !container.contains(point)
    }
}

extension LoomDocumentModal.Bindings {
    func consumes(_ input: LoomDocumentModal.Input, composing: @autoclosure () -> Bool) -> Bool {
        if input == .press {
            closingPress?()
            return pointer?() == .invoked
        }
        guard !composing() else { return false }
        let handler = input == .escape ? escape : input == .enter ? enter : self.any
        return handler?() == .invoked
    }
}

extension LoomDocumentModal {
    enum Input: Equatable {
        case press
        case escape
        case enter
        case key

        init(keyCode: UInt16?) {
            guard let keyCode else {
                self = .press
                return
            }
            switch LoomKeyNames.navigation(keyCode) {
            case "escape": self = .escape
            case "return": self = .enter
            default: self = .key
            }
        }

        func reaches(passivePreview: Bool) -> Bool {
            self == .escape || !passivePreview
        }
    }
}
