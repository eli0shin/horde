use herdr_frontend_mobile::TouchPhase;

type Finger = (u64, (f32, f32));

#[derive(Debug, Default)]
pub struct Pinch {
    fingers: Vec<Finger>,
    apart: Option<f32>,
    pinching: bool,
    before: f32,
    scale: f32,
}

#[derive(Debug, PartialEq)]
pub enum Step {
    Pass,
    Began(Vec<Finger>),
    Scaled(f32),
    Taken,
}

impl Pinch {
    const SLOP: f32 = 16.0;

    pub fn pinching(&self) -> bool {
        self.pinching
    }

    pub fn touch(&mut self, id: u64, phase: TouchPhase, at: (f32, f32), sample_ends: bool) -> Step {
        let held = self.fingers.iter().position(|(finger, _)| *finger == id);
        match (phase, held) {
            (TouchPhase::Started, None) => self.fingers.push((id, at)),
            (TouchPhase::Started | TouchPhase::Moved, Some(i)) => self.fingers[i].1 = at,
            (TouchPhase::Ended | TouchPhase::Cancelled, Some(i)) => {
                self.fingers.remove(i);
            }
            _ => {}
        }
        if phase != TouchPhase::Moved {
            self.apart = self.span();
            self.before = self.scale;
            let taken = self.pinching;
            if self.fingers.is_empty() {
                *self = Pinch::default();
            }
            return if taken { Step::Taken } else { Step::Pass };
        }
        // Android moves every finger at once and reports them one by one: between two of them the
        // span is neither the old one nor the new.
        let span = self.span().filter(|_| sample_ends);
        let (Some(from), Some(span)) = (self.apart, span) else {
            return if self.pinching {
                Step::Taken
            } else {
                Step::Pass
            };
        };
        if self.pinching {
            self.scale = self.before * span / from;
            return Step::Scaled(self.scale);
        }
        if (span - from).abs() <= Self::SLOP {
            return Step::Pass;
        }
        self.pinching = true;
        self.apart = Some(span);
        (self.before, self.scale) = (1.0, 1.0);
        Step::Began(self.fingers.clone())
    }

    fn span(&self) -> Option<f32> {
        let [(_, a), (_, b), ..] = self.fingers[..] else {
            return None;
        };
        Some((a.0 - b.0).hypot(a.1 - b.1).max(1.0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use TouchPhase::{Ended, Moved, Started};

    fn two_fingers() -> Pinch {
        let mut pinch = Pinch::default();
        assert_eq!(pinch.touch(1, Started, (100.0, 100.0), true), Step::Pass);
        assert_eq!(pinch.touch(2, Started, (100.0, 200.0), true), Step::Pass);
        pinch
    }

    #[test]
    fn one_finger_and_two_moving_together_are_the_apps() {
        let mut pinch = Pinch::default();
        assert_eq!(pinch.touch(1, Started, (100.0, 100.0), true), Step::Pass);
        assert_eq!(pinch.touch(1, Moved, (100.0, 300.0), true), Step::Pass);
        assert_eq!(pinch.touch(1, Ended, (100.0, 300.0), true), Step::Pass);

        for by in [10.0, 40.0, -40.0] {
            let mut pinch = two_fingers();
            for step in 1..=20 {
                let y = by * step as f32;
                let first = pinch.touch(1, Moved, (100.0, 100.0 + y), false);
                let second = pinch.touch(2, Moved, (100.0, 200.0 + y), true);
                assert_eq!((first, second), (Step::Pass, Step::Pass), "{by} a sample");
            }
        }
    }

    #[test]
    fn spreading_fingers_scale_from_where_the_pinch_began() {
        let mut pinch = two_fingers();
        let fingers = vec![(1, (100.0, 100.0)), (2, (100.0, 220.0))];
        assert_eq!(
            pinch.touch(2, Moved, (100.0, 220.0), true),
            Step::Began(fingers),
            "the app lets both go"
        );
        assert_eq!(
            pinch.touch(2, Moved, (100.0, 280.0), true),
            Step::Scaled(1.5)
        );
        assert_eq!(
            pinch.touch(1, Moved, (100.0, 220.0), true),
            Step::Scaled(0.5)
        );
    }

    #[test]
    fn a_pinch_keeps_its_fingers_until_all_lift() {
        let mut pinch = two_fingers();
        pinch.touch(2, Moved, (100.0, 220.0), true);
        pinch.touch(2, Moved, (100.0, 340.0), true);
        assert_eq!(pinch.touch(2, Ended, (100.0, 340.0), true), Step::Taken);
        assert_eq!(pinch.touch(1, Moved, (100.0, 150.0), true), Step::Taken);
        assert_eq!(pinch.touch(3, Started, (100.0, 250.0), true), Step::Taken);
        assert_eq!(
            pinch.touch(3, Moved, (100.0, 200.0), true),
            Step::Scaled(1.0),
            "twice as large, then half that"
        );
        assert_eq!(pinch.touch(3, Ended, (100.0, 200.0), true), Step::Taken);
        assert!(pinch.pinching());
        assert_eq!(pinch.touch(1, Ended, (100.0, 150.0), true), Step::Taken);
        assert!(!pinch.pinching());
        assert_eq!(pinch.touch(1, Started, (100.0, 100.0), true), Step::Pass);
    }
}
