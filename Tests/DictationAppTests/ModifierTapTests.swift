import AppKit
import IOKit.hidsystem
import XCTest
@testable import Bolo

final class ModifierTapTests: XCTestCase {
    private typealias Keys = ModifierKey.KeysDown

    func testEveryPairRecordsAndMatchesOnlyItsSavedOrder() {
        for first in ModifierKey.allCases {
            for second in ModifierKey.allCases {
                let pair = ModifierSequence(first: first, second: second)
                let taps: [Keys] = [.single(first), .none, .single(second), .none]
                XCTAssertEqual(recognize(taps), [pair])
                XCTAssertEqual(recognize(taps, matching: pair), [pair])
                if first != second {
                    XCTAssertTrue(recognize(taps, matching: .init(first: second, second: first)).isEmpty)
                }
            }
        }
    }

    func testTapsMustBeIsolatedShortAndCloseTogether() {
        let command = Keys.single(.rightCommand)
        XCTAssertTrue(recognize([command, .none, command, .none], times: [0, 0.1, 1, 1.1]).isEmpty)
        XCTAssertTrue(recognize([command, .none, command, .none], counts: [0, 1, 1, 1]).isEmpty)
        XCTAssertTrue(recognize([command, .none, command, .none], counts: [0, 0, 1, 1]).isEmpty)
        XCTAssertTrue(recognize([command, .chord, command, .none, command, .none]).isEmpty)
        let option = Keys.single(.leftOption)
        XCTAssertTrue(recognize([option, .none, option, .none], times: [0, 0.3, 0.4, 0.45]).isEmpty)
    }

    func testOptionRepressBetweenTimerTicksCannotStartPushToTalk() {
        var hold = OptionPushToTalk.Gesture()
        XCTAssertNil(hold.update(flags: [], inputCount: 0, now: 0))
        XCTAssertNil(hold.update(flags: .maskAlternate, inputCount: 0, now: 1))
        XCTAssertNil(hold.update(flags: .maskAlternate, inputCount: 0, now: 1.26, sinceModifierChange: 0.1))
        XCTAssertNil(hold.update(flags: [], inputCount: 0, now: 1.3))
    }

    func testSideFlagsAndOverlappingKeys() {
        let left = NSEvent.ModifierFlags(rawValue: UInt(NX_DEVICELCTLKEYMASK))
        let right = NSEvent.ModifierFlags(rawValue: UInt(NX_DEVICERCTLKEYMASK))
        XCTAssertEqual(Keys(flags: [.control, left]), .single(.leftControl))
        XCTAssertEqual(Keys(flags: [.control, right]), .single(.rightControl))
        XCTAssertEqual(Keys(flags: [.control, left, right]), .chord)
        XCTAssertEqual(Keys(flags: [.control, .option, left]), .chord)
        XCTAssertEqual(Keys(flags: [.capsLock, .control], eventKey: .rightControl), .single(.rightControl))
    }

    @MainActor
    func testSettingsRecorderCommitsOnlyAfterTheSecondRelease() throws {
        let recorder = ShortcutRecorderNSView()
        var captured: [HotkeySpec] = []
        recorder.onCapture = { captured.append($0); return true }
        XCTAssertTrue(recorder.accessibilityPerformPress())
        let source = CGEventSource(stateID: .privateState)
        // The recorder may have opened while a modifier was already down.
        let release = try XCTUnwrap(CGEvent(keyboardEventSource: source, virtualKey: ModifierKey.leftCommand.rawValue, keyDown: false))
        release.flags = []
        recorder.flagsChanged(with: try XCTUnwrap(NSEvent(cgEvent: release)))
        for (index, key) in [ModifierKey.rightCommand, .leftCommand].enumerated() {
            for down in [true, false] {
                let event = try XCTUnwrap(CGEvent(keyboardEventSource: source, virtualKey: key.rawValue, keyDown: down))
                event.type = .flagsChanged
                event.flags = down ? .maskCommand : []
                event.timestamp = UInt64(1_000_000_000 + index * 100_000_000 + (down ? 0 : 50_000_000))
                recorder.flagsChanged(with: try XCTUnwrap(NSEvent(cgEvent: event)))
                if index == 0 || down { XCTAssertTrue(captured.isEmpty) }
            }
        }
        XCTAssertEqual(captured, [.doubleTap(.init(first: .rightCommand, second: .leftCommand))])
        XCTAssertFalse(recorder.isRecording)
    }

    @MainActor
    func testSettingsRestoreLabelsAndExistingChords() throws {
        let suite = "modifier-tap-\(UUID().uuidString)"
        let defaults = UserDefaults(suiteName: suite)!
        defer { defaults.removePersistentDomain(forName: suite) }
        defaults.set(Data(#"{"keyCode":49,"modifiers":256}"#.utf8), forKey: "hotkey")
        let prefs = AppPreferences(defaults: defaults)
        XCTAssertEqual(prefs.hotkey, .commandSpace)
        for (first, second, label) in [
            (ModifierKey.leftCommand, ModifierKey.leftCommand, "Double Left Command"),
            (.rightCommand, .rightCommand, "Double Right Command"),
            (.rightCommand, .leftCommand, "Right Command → Left Command"),
            (.leftControl, .rightControl, "Left Control → Right Control")
        ] {
            prefs.hotkey = .doubleTap(.init(first: first, second: second))
            let restored = AppPreferences(defaults: defaults).hotkey
            XCTAssertEqual(restored, prefs.hotkey)
            XCTAssertEqual(restored.displayLabel, label)
            XCTAssertEqual(restored.keycaps, [label])
        }
    }

    private func recognize(_ keys: [Keys], times: [TimeInterval]? = nil, counts: [UInt32]? = nil,
                           matching expected: ModifierSequence? = nil) -> [ModifierSequence] {
        var gesture = ModifierTapGesture()
        return keys.enumerated().compactMap { index, state in
            gesture.update(state, at: times?[index] ?? Double(index) * 0.06, inputCount: counts?[index] ?? 0,
                           interval: 0.5, matching: expected)
        }
    }
}
