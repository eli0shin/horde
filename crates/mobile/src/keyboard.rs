//! Where the on-screen keyboard leaves the terminal and the key bar, in points from the window's
//! bottom.
//!
//! While an iPhone Duo stands half folded, iOS reports the keyboard as the whole half under the
//! hinge, whatever its height. It tells the height only as the keyboard goes away.

use std::collections::HashMap;
use std::time::{Duration, Instant};

/// All an iPad shows of its keyboard while a hardware one is connected is shorter than this.
pub const SHORTCUTS_BAR: f32 = 120.0;

/// Measured half folded: Hordex and Apple's keyboard, and Apple's with its suggestions over it.
const KEYS: f32 = 396.0;
const SUGGESTING: f32 = 445.0;

/// As the phone turns, opens or closes, iOS takes the keyboard away and brings it back about a second
/// later. It takes it away the same way when the person does.
const TURNS: Duration = Duration::from_secs(3);

/// The language Hordex gives as its own, which has no suggestions over it.
const HORDEX: &str = "mul";

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Kind {
    /// Typing goes to a box that takes corrections, for which Apple's keyboard has suggestions.
    pub prompt: bool,
    pub language: String,
}

impl Kind {
    fn measured(&self) -> f32 {
        if self.prompt && self.language != HORDEX {
            SUGGESTING
        } else {
            KEYS
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Place {
    /// Where the terminal ends.
    pub inset: f32,
    /// Where the key bar stands, when that's under the terminal's end.
    pub bar_at: Option<f32>,
}

#[derive(Debug, Default)]
pub struct Keyboard {
    /// The last one up on the half-folded phone.
    stood: Option<Kind>,
    heights: HashMap<Kind, f32>,
    turned: Option<Instant>,
}

impl Keyboard {
    /// `covers` is what iOS says the keyboard covers, and `hinge` its top edge while the phone is
    /// half folded with the hinge across the window.
    pub fn place(&mut self, covers: f32, hinge: Option<f32>, kind: Kind) -> Place {
        let Some(hinge) = hinge.filter(|_| covers > SHORTCUTS_BAR) else {
            return Place {
                inset: covers,
                bar_at: None,
            };
        };
        let height = self.heights.get(&kind).copied();
        let bar_at = Some(height.unwrap_or_else(|| kind.measured()));
        self.stood = Some(kind);
        Place {
            inset: hinge,
            bar_at,
        }
    }

    /// The phone starts to turn, open or close.
    pub fn turns(&mut self, now: Instant) {
        self.turned = Some(now);
    }

    /// How long a keyboard that's away may still come back by itself, after a turn.
    pub fn may_return(&self, now: Instant) -> Option<Duration> {
        let left = TURNS.checked_sub(now.saturating_duration_since(self.turned?))?;
        (!left.is_zero()).then_some(left)
    }

    /// The keyboard went away in `secs` from a frame with these top and bottom edges. As the phone
    /// turns, iOS takes it away from frames it never had, or had before the turn.
    pub fn left(&mut self, (top, bottom): (f32, f32), secs: f64, hinge: Option<f32>, now: Instant) {
        if secs <= 0.0 || self.may_return(now).is_some() {
            return;
        }
        let Some(kind) = self.stood.take() else {
            return;
        };
        if hinge.is_some_and(|hinge| top < hinge) && top > SHORTCUTS_BAR && bottom.abs() < 1.0 {
            self.heights.insert(kind, top);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HINGE: Option<f32> = Some(495.5);

    fn kind(prompt: bool, language: &str) -> Kind {
        Kind {
            prompt,
            language: language.to_owned(),
        }
    }

    fn half(bar_at: f32) -> Place {
        Place {
            inset: 495.5,
            bar_at: Some(bar_at),
        }
    }

    fn over(inset: f32) -> Place {
        Place {
            inset,
            bar_at: None,
        }
    }

    #[test]
    fn half_folded_the_terminal_ends_at_the_hinge_and_the_bar_stands_on_the_keyboard() {
        let mut keyboard = Keyboard::default();
        let hordex = || kind(false, HORDEX);
        assert_eq!(keyboard.place(327.0, None, hordex()), over(327.0));
        // Folding and turning, iOS can leave another pose's height behind.
        for covers in [327.0, 495.5, 278.0] {
            assert_eq!(keyboard.place(covers, HINGE, hordex()), half(396.0));
        }
        assert_eq!(keyboard.place(327.0, None, hordex()), over(327.0));
    }

    #[test]
    fn half_folded_with_the_keyboard_away_nothing_is_kept_free() {
        let mut keyboard = Keyboard::default();
        for covers in [0.0, 55.0] {
            let place = keyboard.place(covers, HINGE, kind(false, "en-US"));
            assert_eq!(place, over(covers));
        }
    }

    #[test]
    fn the_bar_stands_over_apples_suggestions_and_hordex_has_none() {
        let mut keyboard = Keyboard::default();
        for (prompt, language, height) in [
            (false, "en-US", 396.0),
            (true, "en-US", 445.0),
            (false, HORDEX, 396.0),
            (true, HORDEX, 396.0),
        ] {
            let place = keyboard.place(495.5, HINGE, kind(prompt, language));
            assert_eq!(place, half(height), "{prompt} {language}");
        }
    }

    #[test]
    fn a_keyboard_of_another_height_is_known_once_it_went_away() {
        let mut keyboard = Keyboard::default();
        // Suggestions turned off in iOS's settings.
        let apple = || kind(true, "en-US");
        assert_eq!(keyboard.place(495.5, HINGE, apple()), half(445.0));
        assert_eq!(keyboard.place(0.0, HINGE, kind(false, "en-US")), over(0.0));
        keyboard.left((396.0, 0.0), 0.38, HINGE, Instant::now());
        assert_eq!(keyboard.place(495.5, HINGE, apple()), half(396.0));
        let other = kind(true, "de-DE");
        assert_eq!(keyboard.place(495.5, HINGE, other), half(445.0));
    }

    #[test]
    fn a_keyboard_away_as_the_phone_turns_may_come_back_for_a_while() {
        let mut keyboard = Keyboard::default();
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        assert_eq!(keyboard.may_return(at(0)), None, "put away");
        keyboard.turns(at(1000));
        assert_eq!(keyboard.may_return(at(1000)), Some(TURNS));
        let left = keyboard.may_return(at(1450));
        assert_eq!(left, Some(Duration::from_millis(2550)));
        keyboard.turns(at(2000));
        assert_eq!(keyboard.may_return(at(4000)), Some(Duration::from_secs(1)));
        assert_eq!(keyboard.may_return(at(5000)), None, "it never came back");
        assert_eq!(keyboard.may_return(at(60_000)), None, "put away");
    }

    #[test]
    fn a_keyboard_that_leaves_as_the_phone_turns_teaches_nothing() {
        let mut keyboard = Keyboard::default();
        let hordex = || kind(false, HORDEX);
        let start = Instant::now();
        assert_eq!(keyboard.place(495.5, HINGE, hordex()), half(396.0));
        keyboard.turns(start);
        keyboard.left((327.0, 0.0), 0.38, HINGE, start);
        assert_eq!(keyboard.place(495.5, HINGE, hordex()), half(396.0));
        keyboard.left((350.0, 0.0), 0.38, HINGE, start + TURNS);
        assert_eq!(keyboard.place(495.5, HINGE, hordex()), half(350.0));
    }

    #[test]
    fn a_frame_that_isnt_the_keyboard_standing_there_teaches_nothing() {
        let mut keyboard = Keyboard::default();
        let apple = || kind(false, "en-US");
        for (top, bottom, secs, hinge) in [
            (0.0, -396.0, 0.38, HINGE),
            (495.5, 0.0, 0.38, HINGE),
            (75.0, 0.0, 0.38, HINGE),
            (350.0, 0.0, 0.38, None),
            (213.3, 0.0, 0.0, HINGE),
            (495.3, 0.0, 0.0, HINGE),
        ] {
            assert_eq!(keyboard.place(495.5, HINGE, apple()), half(396.0));
            keyboard.left((top, bottom), secs, hinge, Instant::now());
            assert_eq!(keyboard.place(495.5, HINGE, apple()), half(396.0));
        }
        let mut open = Keyboard::default();
        let _ = open.place(311.0, None, apple());
        open.left((311.0, 0.0), 0.38, HINGE, Instant::now());
        assert_eq!(open.place(495.5, HINGE, apple()), half(396.0));
    }
}
