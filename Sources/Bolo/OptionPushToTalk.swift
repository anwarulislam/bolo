import AppKit

/// Recognizes a solo Option hold without intercepting shortcuts or reading typed keys.
@MainActor
final class OptionPushToTalk {
    enum Action { case start, finish, cancel }

    struct Gesture {
        private enum State: Equatable { case waitingForRelease, ready, pending(TimeInterval), held }
        private var state: State = .waitingForRelease
        private var lastInputCount: UInt32 = 0

        mutating func update(flags: CGEventFlags, inputCount: UInt32, now: TimeInterval) -> Action? {
            let otherInput = inputCount != lastInputCount
            lastInputCount = inputCount
            let optionDown = flags.contains(.maskAlternate)
            let chord = otherInput || !flags.intersection([.maskCommand, .maskControl, .maskShift, .maskSecondaryFn]).isEmpty

            if !optionDown || chord {
                let wasHeld = state == .held
                state = optionDown ? .waitingForRelease : .ready
                guard wasHeld else { return nil }
                return optionDown ? .cancel : .finish
            }
            switch state {
            case .ready:
                state = .pending(now)
            case .pending(let since) where now - since >= 0.25:
                state = .held
                return .start
            default:
                break
            }
            return nil
        }
    }

    private var timer: Timer?
    private var gesture = Gesture()
    private let onAction: (Action) -> Void

    init(onAction: @escaping (Action) -> Void) {
        self.onAction = onAction
    }

    /// Use the common run-loop modes so release is seen while a menu is tracking.
    func start() {
        guard timer == nil else { return }
        gesture = Gesture()
        sample()
        let timer = Timer(timeInterval: 0.05, repeats: true) { [weak self] _ in
            MainActor.assumeIsolated { self?.sample() }
        }
        timer.tolerance = 0.01
        self.timer = timer
        RunLoop.main.add(timer, forMode: .common)
    }

    func ignoreUntilRelease() { gesture = Gesture() }

    func stop() {
        timer?.invalidate()
        timer = nil
    }

    deinit { timer?.invalidate() }

    private func sample() {
        let source = CGEventSourceStateID.combinedSessionState
        let flags = CGEventSource.flagsState(source)
        let inputCount = CGEventSource.counterForEventType(source, eventType: .keyDown)
            &+ CGEventSource.counterForEventType(source, eventType: .leftMouseDown)
            &+ CGEventSource.counterForEventType(source, eventType: .rightMouseDown)
            &+ CGEventSource.counterForEventType(source, eventType: .otherMouseDown)
        if let action = gesture.update(flags: flags, inputCount: inputCount, now: ProcessInfo.processInfo.systemUptime) {
            onAction(action)
        }
    }
}
