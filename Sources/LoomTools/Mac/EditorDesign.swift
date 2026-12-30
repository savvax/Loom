import AppKit
import LoomCore
import LoomUI

func pin(_ item: Any, to other: Any, _ edges: NSLayoutConstraint.Attribute...) {
    NSLayoutConstraint.activate((edges.isEmpty ? [.top, .leading, .trailing, .bottom] : edges).map {
        NSLayoutConstraint(item: item, attribute: $0, relatedBy: .equal, toItem: other, attribute: $0, multiplier: 1, constant: 0)
    })
}

extension EditorDesignPalette.ColorValue {
    var color: NSColor { EditorDesign.color(hex, alpha: alpha) }
}

struct EditorDesign {
    static let sRGBColorSpace: CGColorSpace = CGColorSpace(name: CGColorSpace.sRGB) ?? CGColorSpaceCreateDeviceRGB()

    static func color(_ hex: UInt32, alpha: CGFloat = 1) -> NSColor {
        NSColor(srgbRed: CGFloat((hex >> 16) & 0xff) / 255,
                green: CGFloat((hex >> 8) & 0xff) / 255,
                blue: CGFloat(hex & 0xff) / 255,
                alpha: alpha)
    }

    static func chromeTheme(dark: Bool) -> LoomTheme {
        LoomTheme(colors: EditorDesignPalette.chromeColors(dark: dark).mapValues { LoomTheme.rgb($0.hex, CGFloat($0.alpha)) }, isDark: dark)
    }

    static func parseHexColor(_ string: String) -> NSColor? {
        EditorDesignPalette.parseHex(string)?.color
    }

    static func hexString(_ color: CGColor) -> String {
        guard let rgb = color.converted(to: sRGBColorSpace, intent: .defaultIntent, options: nil),
              let comps = rgb.components, comps.count >= 3 else { return "" }
        let a = comps.count >= 4 ? Double(comps[3]) : 1
        return EditorDesignPalette.formatHex(red: Double(comps[0]), green: Double(comps[1]), blue: Double(comps[2]), alpha: a)
    }
}
