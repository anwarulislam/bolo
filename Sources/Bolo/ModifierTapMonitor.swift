import AppKit

/// Observe only modifier changes. The state-sampling fallback also works for manual-paste users.
@MainActor
final class ModifierTapMonitor {
    private var monitors: [Any] = []
    private var timer: Timer?
    private var gesture: ModifierTapGesture
    private let sequence: ModifierSequence
    private let onMatch: () -> Void

    init(sequence: ModifierSequence, onMatch: @escaping () -> Void) {
        self.sequence = sequence
        self.onMatch = onMatch
        gesture = ModifierTapGesture(keysDown: .current)
        if CGPreflightListenEventAccess() || AXIsProcessTrusted() {
            let global = NSEvent.addGlobalMonitorForEvents(matching: .flagsChanged) { [weak self] event in
                self?.receive(event)
            }
            if let global {
                monitors.append(global)
                if let local = NSEvent.addLocalMonitorForEvents(matching: .flagsChanged, handler: { [weak self] event in
                    self?.receive(event)
                    return event
                }) {
                    monitors.append(local)
                    return
                }
                NSEvent.removeMonitor(global)
                monitors.removeAll()
            }
        }
        // Only active while a two-tap shortcut is selected and event observation is unavailable.
        let timer = Timer(timeInterval: 0.01, repeats: true) { [weak self] _ in
            MainActor.assumeIsolated {
                self?.update(.current, at: ProcessInfo.processInfo.systemUptime)
            }
        }
        self.timer = timer
        RunLoop.main.add(timer, forMode: .common)
    }

    deinit {
        monitors.forEach(NSEvent.removeMonitor)
        timer?.invalidate()
    }

    private func receive(_ event: NSEvent) {
        guard let key = ModifierKey(rawValue: event.keyCode) else {
            gesture = ModifierTapGesture(keysDown: .init(flags: event.modifierFlags))
            return
        }
        update(.init(flags: event.modifierFlags, eventKey: key), at: event.timestamp)
    }

    private func update(_ keys: ModifierKey.KeysDown, at time: TimeInterval) {
        guard keys != gesture.keysDown else { return }
        if gesture.update(keys, at: time, inputCount: OptionPushToTalk.inputCount,
                          interval: NSEvent.doubleClickInterval, matching: sequence) != nil {
            onMatch()
        }
    }
}
