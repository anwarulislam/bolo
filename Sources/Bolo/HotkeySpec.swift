import AppKit
import Carbon.HIToolbox

/// A global toggle shortcut, stored in the user preferences.
enum HotkeySpec: Codable, Equatable, Hashable {
    enum Problem: Equatable {
        case needsModifier
        case modifierOnly
        case reserved

        var message: String {
            switch self {
            case .needsModifier: return "Use Control, Option, or Command with a key."
            case .modifierOnly: return "Add a key or tap two modifiers in sequence."
            case .reserved: return "macOS uses this shortcut. Choose another one."
            }
        }
    }

    case chord(KeyChord)
    case doubleTap(ModifierSequence)

    static let `default` = HotkeySpec(keyCode: UInt32(kVK_Space), modifiers: UInt32(controlKey | optionKey))
    static let commandSpace = HotkeySpec(keyCode: UInt32(kVK_Space), modifiers: UInt32(cmdKey))

    init(keyCode: UInt32, modifiers: UInt32) {
        self = .chord(KeyChord(keyCode: keyCode, modifiers: modifiers))
    }

    init(keyCode: UInt16, cocoaModifiers: NSEvent.ModifierFlags) {
        self = .chord(KeyChord(keyCode: keyCode, cocoaModifiers: cocoaModifiers))
    }

    private enum CodingKeys: String, CodingKey { case doubleTap }

    init(from decoder: Decoder) throws {
        let values = try decoder.container(keyedBy: CodingKeys.self)
        if values.contains(.doubleTap) {
            self = .doubleTap(try values.decode(ModifierSequence.self, forKey: .doubleTap))
        } else {
            self = .chord(try KeyChord(from: decoder))
        }
    }

    func encode(to encoder: Encoder) throws {
        switch self {
        case .chord(let chord):
            try chord.encode(to: encoder) // Preserve the original {keyCode, modifiers} format.
        case .doubleTap(let sequence):
            var values = encoder.container(keyedBy: CodingKeys.self)
            try values.encode(sequence, forKey: .doubleTap)
        }
    }

    var problem: Problem? {
        if case .chord(let chord) = self { return chord.problem }
        return nil
    }

    var isValid: Bool { problem == nil }

    var keycaps: [String] {
        switch self {
        case .chord(let chord): return chord.keycaps
        case .doubleTap(let sequence): return [sequence.label]
        }
    }

    var displayLabel: String { keycaps.joined() }

    var accessibilityLabel: String {
        switch self {
        case .chord(let chord): return chord.accessibilityLabel
        case .doubleTap(let sequence): return sequence.spokenLabel
        }
    }
}
