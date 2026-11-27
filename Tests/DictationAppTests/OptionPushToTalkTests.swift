import AppKit
import XCTest
@testable import Bolo

final class OptionPushToTalkTests: XCTestCase {
    func testHoldStartsOnceAndReleaseFinishesOnce() {
        var gesture = OptionPushToTalk.Gesture()
        XCTAssertNil(gesture.update(flags: [], inputCount: 10, now: 0))
        XCTAssertNil(gesture.update(flags: .maskAlternate, inputCount: 10, now: 1))
        XCTAssertNil(gesture.update(flags: .maskAlternate, inputCount: 10, now: 1.2))
        XCTAssertEqual(gesture.update(flags: .maskAlternate, inputCount: 10, now: 1.3), .start)
        XCTAssertNil(gesture.update(flags: .maskAlternate, inputCount: 10, now: 2))
        XCTAssertEqual(gesture.update(flags: [], inputCount: 10, now: 3), .finish)
        XCTAssertNil(gesture.update(flags: [], inputCount: 10, now: 4))
    }

    func testTapsChordsAndOptionAlreadyDownAtLaunchAreIgnored() {
        var gesture = OptionPushToTalk.Gesture()
        XCTAssertNil(gesture.update(flags: .maskAlternate, inputCount: 0, now: 0))
        XCTAssertNil(gesture.update(flags: .maskAlternate, inputCount: 0, now: 1))
        XCTAssertNil(gesture.update(flags: [], inputCount: 0, now: 2))
        XCTAssertNil(gesture.update(flags: .maskAlternate, inputCount: 0, now: 3))
        XCTAssertNil(gesture.update(flags: [], inputCount: 0, now: 3.1))
        XCTAssertNil(gesture.update(flags: [.maskAlternate, .maskControl], inputCount: 0, now: 4))
        XCTAssertNil(gesture.update(flags: .maskAlternate, inputCount: 0, now: 5))
        XCTAssertNil(gesture.update(flags: .maskAlternate, inputCount: 0, now: 6))
        XCTAssertNil(gesture.update(flags: [], inputCount: 0, now: 7))
        XCTAssertNil(gesture.update(flags: .maskAlternate, inputCount: 0, now: 8))
        XCTAssertNil(gesture.update(flags: .maskAlternate, inputCount: 1, now: 8.1))
        XCTAssertNil(gesture.update(flags: .maskAlternate, inputCount: 1, now: 9))
        XCTAssertNil(gesture.update(flags: [], inputCount: 1, now: 10))
    }

    @MainActor
    func testReleasingOptionLeavesAnIndependentTranscriptionRunning() async {
        let defaults = UserDefaults(suiteName: UUID().uuidString)!
        let fileURL = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        let model = AppModel(preferences: AppPreferences(defaults: defaults),
                             history: TranscriptionHistory(fileURL: fileURL)) { _ in "Practice transcript" }
        defer { model.cleanup() }
        model.transcribeFile(fileURL, forPractice: true)
        XCTAssertEqual(model.phase, .preparing)
        model.handleOptionHold(.start)
        model.handleOptionHold(.finish)
        XCTAssertEqual(model.phase, .preparing)
        for _ in 0..<100 where model.phase != .finished(.previewed) {
            try? await Task.sleep(nanoseconds: 10_000_000)
        }
        XCTAssertEqual(model.practiceTranscript, "Practice transcript")
    }

    func testChordCancelsActiveHoldUntilOptionIsReleased() {
        var gesture = OptionPushToTalk.Gesture()
        XCTAssertNil(gesture.update(flags: [], inputCount: 0, now: 0))
        XCTAssertNil(gesture.update(flags: .maskAlternate, inputCount: 0, now: 1))
        XCTAssertEqual(gesture.update(flags: .maskAlternate, inputCount: 0, now: 2), .start)
        XCTAssertEqual(gesture.update(flags: .maskAlternate, inputCount: 1, now: 3), .cancel)
        XCTAssertNil(gesture.update(flags: .maskAlternate, inputCount: 1, now: 4))
        XCTAssertNil(gesture.update(flags: [], inputCount: 1, now: 5))
    }
}
