//! Shortcut recognition from modifier state and event counts, without reading typed text.
use std::time::Duration;

const HOLD: Duration = Duration::from_millis(250);

#[derive(Debug, PartialEq, Eq)]
pub enum HoldAction {
    Start,
    Finish,
    Cancel,
}

#[derive(Default)]
enum HoldState {
    #[default]
    WaitingForRelease,
    Ready,
    Pending(Duration),
    Held,
}

#[derive(Default)]
pub struct OptionHold {
    state: HoldState,
    last_input_count: u32,
}

impl OptionHold {
    pub fn update(
        &mut self,
        option_down: bool,
        other_modifier: bool,
        input_count: u32,
        now: Duration,
        since_modifier_change: Duration,
    ) -> Option<HoldAction> {
        let input_changed = self.last_input_count != input_count;
        self.last_input_count = input_count;
        if !option_down || other_modifier || input_changed {
            let was_held = matches!(self.state, HoldState::Held);
            self.state = if option_down {
                HoldState::WaitingForRelease
            } else {
                HoldState::Ready
            };
            return was_held.then_some(if option_down {
                HoldAction::Cancel
            } else {
                HoldAction::Finish
            });
        }
        match self.state {
            HoldState::Ready => self.state = HoldState::Pending(now),
            HoldState::Pending(since)
                if now.saturating_sub(since).min(since_modifier_change) >= HOLD =>
            {
                self.state = HoldState::Held;
                return Some(HoldAction::Start);
            }
            _ => {}
        }
        None
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u16)]
pub enum Modifier {
    RightCommand = 54,
    LeftCommand = 55,
    LeftShift = 56,
    LeftOption = 58,
    LeftControl = 59,
    RightShift = 60,
    RightOption = 61,
    RightControl = 62,
    #[cfg(target_os = "macos")]
    Function = 63,
}

#[derive(Default, Clone, Copy, PartialEq, Eq, Debug)]
pub enum ModifiersDown {
    #[default]
    None,
    Single(Modifier),
    Chord,
}

/// Recognize a simultaneous chord on release. A non-modifier key or a change
/// from one chord to another without a full release invalidates the gesture.
#[derive(Default)]
pub struct ModifierChord {
    held: u32,
    peak: u32,
    interrupted: bool,
    input_count: u32,
}
impl ModifierChord {
    pub fn interrupt(&mut self) {
        self.interrupted = true;
    }
    pub fn update(&mut self, held: u32, count: u32) -> Option<u32> {
        if self.held == 0 {
            self.peak = held;
            self.interrupted = false;
        } else if count != self.input_count
            || (held & !self.held != 0 && (self.held != self.peak || self.held & !held != 0))
        {
            self.interrupted = true;
        }
        self.input_count = count;
        self.peak |= held;
        self.held = held;
        (held == 0 && self.peak.count_ones() >= 2 && !self.interrupted).then_some(self.peak)
    }
}
#[derive(Default)]
pub struct ModifierTaps {
    down: ModifiersDown,
    pressed_at: Option<Duration>,
    previous: Option<(Modifier, Duration)>,
    input_count: Option<u32>,
}

impl ModifierTaps {
    pub fn pending(&self, now: Duration, interval: Duration) -> Option<Modifier> {
        self.previous
            .filter(|(_, released)| now.saturating_sub(*released) <= interval)
            .map(|(key, _)| key)
    }
    pub fn new(down: ModifiersDown) -> Self {
        Self {
            down,
            ..Self::default()
        }
    }

    /// Match completed taps on release. An unexpected second tap can be the start of a new pair.
    pub fn update(
        &mut self,
        down: ModifiersDown,
        now: Duration,
        input_count: u32,
        double_click_interval: Duration,
        expected: Option<[Modifier; 2]>,
    ) -> Option<[Modifier; 2]> {
        if self
            .input_count
            .replace(input_count)
            .is_some_and(|old| old != input_count)
        {
            self.previous = None;
            self.pressed_at = None;
        }
        match (std::mem::replace(&mut self.down, down), down) {
            (old, new) if old == new => {}
            (ModifiersDown::None, ModifiersDown::Single(_)) => {
                self.previous = self
                    .previous
                    .filter(|(_, release)| now.saturating_sub(*release) <= double_click_interval);
                self.pressed_at = Some(now);
            }
            (ModifiersDown::Single(key), ModifiersDown::None) => {
                let previous = self.previous.take();
                let pressed = self.pressed_at.take()?;
                if now.saturating_sub(pressed) < HOLD {
                    if let Some((first, _)) = previous {
                        let pair = [first, key];
                        if expected.is_none_or(|wanted| wanted == pair) {
                            return Some(pair);
                        }
                    }
                    self.previous = Some((key, now));
                }
            }
            _ => {
                self.previous = None;
                self.pressed_at = None;
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Modifier::*;
    use ModifiersDown::{None as Up, Single};

    const MS: fn(u64) -> Duration = Duration::from_millis;

    #[test]
    fn modifier_chord_requires_one_uninterrupted_combination() {
        let detect = |events: &[(u32, u32)]| {
            let mut chord = ModifierChord::default();
            events
                .iter()
                .filter_map(|&(held, count)| chord.update(held, count))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            detect(&[(1, 0), (3, 0), (7, 0), (5, 0), (4, 0), (0, 0), (0, 0)]),
            [7]
        );
        assert!(detect(&[(1, 0), (3, 0), (3, 1), (0, 1)]).is_empty());
        assert!(detect(&[(1, 0), (3, 0), (2, 0), (6, 0), (0, 0)]).is_empty());
        assert!(detect(&[(1, 0), (0, 0), (1, 0), (0, 0)]).is_empty());
        assert!(detect(&[(1, 0), (2, 0), (0, 0)]).is_empty());
    }
    #[test]
    fn option_hold_requires_release_and_an_uninterrupted_quarter_second() {
        let mut gesture = OptionHold::default();
        let mut sample =
            |down, other, count, now, since| gesture.update(down, other, count, MS(now), MS(since));
        assert_eq!(sample(true, false, 0, 1000, 1000), None);
        assert_eq!(sample(false, false, 0, 1100, 0), None);
        assert_eq!(sample(true, false, 0, 1200, 0), None);
        assert_eq!(sample(true, false, 0, 1500, 10), None);
        assert_eq!(sample(true, false, 0, 1740, 250), Some(HoldAction::Start));
        assert_eq!(sample(true, false, 0, 1840, 350), None);
        assert_eq!(sample(true, true, 0, 1850, 0), Some(HoldAction::Cancel));
        assert_eq!(sample(true, false, 0, 2200, 300), None);
        assert_eq!(sample(false, false, 0, 2250, 0), None);
        assert_eq!(sample(true, false, 0, 2300, 0), None);
        assert_eq!(sample(true, false, 0, 2550, 250), Some(HoldAction::Start));
        assert_eq!(sample(false, false, 0, 2600, 0), Some(HoldAction::Finish));
    }

    #[test]
    fn matches_all_physical_modifier_pairs_only_in_saved_order() {
        let keys = [
            LeftCommand,
            RightCommand,
            LeftShift,
            RightShift,
            LeftOption,
            RightOption,
            LeftControl,
            RightControl,
        ];
        for first in keys {
            for second in keys {
                for expected in [None, Some([first, second]), Some([second, first])] {
                    let mut gesture = ModifierTaps::default();
                    let found: Vec<_> = [Single(first), Up, Single(second), Up]
                        .into_iter()
                        .enumerate()
                        .filter_map(|(i, down)| {
                            gesture.update(down, MS(i as u64 * 60), 0, MS(500), expected)
                        })
                        .collect();
                    if expected.is_none_or(|pair| pair == [first, second]) {
                        assert_eq!(found, [[first, second]]);
                    } else {
                        assert!(found.is_empty());
                    }
                }
            }
        }
    }

    #[test]
    fn rejects_typing_slow_taps_and_long_holds() {
        for (counts, times) in [
            ([0, 1, 1, 1], [0, 50, 100, 150]),
            ([0; 4], [0, 50, 551, 600]),
            ([0; 4], [0, 250, 300, 350]),
        ] {
            let mut gesture = ModifierTaps::default();
            for ((key, count), time) in [Single(LeftOption), Up, Single(RightOption), Up]
                .into_iter()
                .zip(counts)
                .zip(times)
            {
                assert_eq!(gesture.update(key, MS(time), count, MS(500), None), None);
            }
        }
    }
}
