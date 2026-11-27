import AppKit
import IOKit.hidsystem

/// macOS virtual key codes distinguish the two physical keys of each kind.
enum ModifierKey: UInt16, Codable, CaseIterable {
    case rightCommand = 54, leftCommand = 55, leftShift = 56
    case leftOption = 58, leftControl = 59, rightShift = 60, rightOption = 61, rightControl = 62

    var name: String {
        switch self {
        case .leftCommand: return "Left Command"
        case .rightCommand: return "Right Command"
        case .leftControl: return "Left Control"
        case .rightControl: return "Right Control"
        case .leftOption: return "Left Option"
        case .rightOption: return "Right Option"
        case .leftShift: return "Left Shift"
        case .rightShift: return "Right Shift"
        }
    }

    var flag: NSEvent.ModifierFlags {
        switch self {
        case .leftCommand, .rightCommand: return .command
        case .leftControl, .rightControl: return .control
        case .leftOption, .rightOption: return .option
        case .leftShift, .rightShift: return .shift
        }
    }

    private var deviceMask: Int32 {
        switch self {
        case .leftCommand: return NX_DEVICELCMDKEYMASK
        case .rightCommand: return NX_DEVICERCMDKEYMASK
        case .leftControl: return NX_DEVICELCTLKEYMASK
        case .rightControl: return NX_DEVICERCTLKEYMASK
        case .leftOption: return NX_DEVICELALTKEYMASK
        case .rightOption: return NX_DEVICERALTKEYMASK
        case .leftShift: return NX_DEVICELSHIFTKEYMASK
        case .rightShift: return NX_DEVICERSHIFTKEYMASK
        }
    }

    enum KeysDown: Equatable {
        case none, single(ModifierKey), chord

        static var current: Self {
            let flags = CGEventSource.flagsState(.combinedSessionState)
            return Self(flags: NSEvent.ModifierFlags(rawValue: UInt(flags.rawValue)))
        }

        init(flags: NSEvent.ModifierFlags, eventKey: ModifierKey? = nil) {
            let kinds = flags.intersection([.command, .control, .option, .shift])
            guard !kinds.isEmpty else { self = .none; return }
            guard !flags.contains(.function) else { self = .chord; return }
            let keys = ModifierKey.allCases.filter { flags.rawValue & UInt($0.deviceMask) != 0 }
            if keys.count == 1, let key = keys.first, kinds == key.flag {
                self = .single(key)
            } else if keys.isEmpty, let eventKey, kinds == eventKey.flag {
                // Some event sources supply the side only in the virtual key code.
                self = .single(eventKey)
            } else {
                self = .chord
            }
        }
    }
}

struct ModifierSequence: Hashable, Codable {
    let first: ModifierKey
    let second: ModifierKey

    var label: String {
        first == second ? "Double \(first.name)" : "\(first.name) → \(second.name)"
    }

    var spokenLabel: String {
        first == second ? "\(first.name) twice" : "\(first.name) then \(second.name)"
    }
}

/// Both the recorder and the global listener match completed taps, on release.
struct ModifierTapGesture {
    private(set) var keysDown: ModifierKey.KeysDown
    private var pressedAt: TimeInterval?
    private var previousTap: (key: ModifierKey, releasedAt: TimeInterval)?
    private var lastInputCount: UInt32?

    init(keysDown: ModifierKey.KeysDown = .none) { self.keysDown = keysDown }

    mutating func update(_ keys: ModifierKey.KeysDown, at time: TimeInterval, inputCount: UInt32,
                         interval: TimeInterval, matching expected: ModifierSequence? = nil) -> ModifierSequence? {
        if let lastInputCount, lastInputCount != inputCount {
            previousTap = nil
            pressedAt = nil
        }
        lastInputCount = inputCount
        let oldKeys = keysDown
        keysDown = keys
        guard oldKeys != keys else { return nil }

        switch (oldKeys, keys) {
        case (.none, .single):
            if let previousTap, time - previousTap.releasedAt > interval { self.previousTap = nil }
            pressedAt = time
        case (.single(let key), .none):
            defer { pressedAt = nil }
            guard let pressedAt, time - pressedAt < OptionPushToTalk.holdDuration else {
                previousTap = nil
                return nil
            }
            if let previousTap {
                let sequence = ModifierSequence(first: previousTap.key, second: key)
                if expected == nil || expected == sequence {
                    self.previousTap = nil
                    return sequence
                }
            }
            previousTap = (key, time)
        default:
            pressedAt = nil
            previousTap = nil
        }
        return nil
    }
}
