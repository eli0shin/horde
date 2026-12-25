use crate::view::tabs::PILL;
use crate::view::top_bar::{BAR, TOP};

/// As wide as the battery's ring.
pub const COLUMN: f32 = 122.0 / 3.0;
pub const KEY: f32 = 32.0;
/// The keys above the keyboard button.
pub const KEYS: usize = 14;
const GAP: f32 = 4.0;
const GAP_LEAST: f32 = 3.0;
const GAP_MOST: f32 = 6.0;
const FOOT: f32 = 20.0;
/// Where iOS starts a bar of its own under the clock and battery: closed, below the camera too, and
/// open in landscape. Anywhere else at the side it shows neither.
const UNDER_CLOSED: f32 = 174.0;
const UNDER_LANDSCAPE: f32 = 124.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Left,
    Right,
}

/// The part of the screen an iPhone Duo keeps for its clock and battery, in the window's points,
/// which Horde's zoom doesn't scale.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Strip {
    Side {
        side: Side,
        edge: f32,
        top: f32,
        bottom: f32,
    },
    Top {
        clock: f32,
        right: f32,
    },
}

/// What iOS says of the window, each inset `[top, right, bottom, left]`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Reported {
    pub safe: [f32; 4],
    pub side: Option<Side>,
    /// A bar `COLUMN` wide on `side`, where iOS would put its own.
    pub side_bar: [f32; 4],
    /// A bar `BAR` high along the top, where iOS would put its own.
    pub top_bar: [f32; 4],
}

/// Where the keys start when iOS's own bar would start at `bar`.
// iOS doesn't say where the battery ends: these are from screenshots of Eli's phone, on 5G. An
// arrow for location above the clock moves it about 10 lower, over the top key, which is fine.
fn under_battery(bar: f32) -> f32 {
    if (bar - UNDER_CLOSED).abs() < 1.0 {
        445.0 / 3.0
    } else if (bar - UNDER_LANDSCAPE).abs() < 1.0 {
        287.0 / 3.0
    } else {
        bar
    }
}

impl Strip {
    // While the phone folds or turns, UIKit changes the insets, the side and the bars one by one:
    // a mix of two poses is no strip.
    pub fn of(reported: &Reported) -> Option<Strip> {
        let [safe_top, safe_right, safe_bottom, safe_left] = reported.safe;
        let [top, right, _, left] = reported.top_bar;
        if top + BAR <= safe_top && right > left {
            return Some(Strip::Top {
                clock: top + BAR / 2.0,
                right,
            });
        }
        let side = reported.side?;
        let [top, right, bottom, left] = reported.side_bar;
        let (edge, inset) = match side {
            Side::Left => (left, safe_left),
            Side::Right => (right, safe_right),
        };
        let within = inset <= 0.0 || edge + COLUMN <= inset;
        (safe_top <= 0.0 && edge > 0.0 && within).then_some(Strip::Side {
            side,
            edge,
            top: under_battery(top),
            bottom: if bottom > safe_bottom { bottom } else { FOOT },
        })
    }

    /// What the shell leaves free at the window's edges, in the points of a view zoomed by `zoom`.
    pub fn room(self, [top, right, bottom, left]: [f32; 4], zoom: f32) -> [f32; 4] {
        let [top, right, bottom, left] = [top, right, bottom, left].map(|v| v / zoom);
        match self {
            Strip::Side { side, edge, .. } => {
                let taken = (edge + COLUMN) / zoom;
                match side {
                    Side::Left => [top, right, bottom, taken],
                    Side::Right => [top, taken, bottom, left],
                }
            }
            Strip::Top { clock, .. } => {
                let bar = (clock / zoom - TOP - PILL / 2.0).max(0.0);
                [bar, right, bottom, left]
            }
        }
    }
}

/// The gap between keys, and how tall the ones above the keyboard button stand, for `keys` of them
/// in a column `height` tall: those that don't fit are scrolled to, the top one shown cut off.
pub fn stack(height: f32, keys: usize) -> (f32, f32) {
    let above = (height - KEY).max(0.0);
    let tight = above / keys as f32 - KEY;
    let gap = if (GAP_LEAST..=GAP_MOST).contains(&tight) {
        tight
    } else {
        GAP
    };
    let all = keys as f32 * (KEY + gap);
    (gap, (above.min(all) - gap).max(0.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    const RIGHT: Option<Side> = Some(Side::Right);

    fn inset(size: (f32, f32), [x, y, w, h]: [f32; 4]) -> [f32; 4] {
        [y, size.0 - x - w, size.1 - y - h, x]
    }

    fn reported(
        size: (f32, f32),
        safe: [f32; 4],
        side: Option<Side>,
        side_bar: [f32; 4],
        top_bar: [f32; 4],
    ) -> Option<Strip> {
        Strip::of(&Reported {
            safe,
            side,
            side_bar: inset(size, side_bar),
            top_bar: inset(size, top_bar),
        })
    }

    fn side(strip: Option<Strip>) -> (Side, [f32; 3]) {
        match strip {
            Some(Strip::Side {
                side,
                edge,
                top,
                bottom,
            }) => (side, [edge, top, bottom].map(f32::round)),
            other => panic!("{other:?}"),
        }
    }

    fn closed() -> Option<Strip> {
        reported(
            (466.0, 678.0),
            [0.0, 84.0, 34.0, 0.0],
            RIGHT,
            [397.667, 174.0, 40.667, 470.0],
            [2.333, 29.0, 379.667, 38.0],
        )
    }

    fn landscape() -> Option<Strip> {
        reported(
            (951.0, 669.0),
            [0.0, 84.0, 34.0, 0.0],
            RIGHT,
            [882.667, 124.0, 40.667, 511.0],
            [16.0, 29.0, 851.0, 38.0],
        )
    }

    #[test]
    fn closed_the_column_stands_under_the_clock_and_the_shell_runs_up_to_it() {
        let strip = closed();
        assert_eq!(side(strip), (Side::Right, [28.0, 148.0, 20.0]));
        let [top, right, bottom, left] = strip.unwrap().room([0.0, 84.0, 34.0, 0.0], 1.0);
        assert_eq!((top, bottom, left), (0.0, 34.0, 0.0));
        assert!((466.0 - right - 397.667).abs() < 0.01, "{right}");
        let (gap, keys) = stack(678.0 - 148.0 - 20.0, KEYS);
        assert_eq!((gap, keys + gap + KEY), (GAP, 510.0), "up to the battery");
    }

    #[test]
    fn open_in_landscape_every_key_shows_up_to_the_battery() {
        assert_eq!(side(landscape()), (Side::Right, [28.0, 96.0, 20.0]));
        let (gap, keys) = stack(669.0 - 96.0 - 20.0, KEYS);
        assert!((GAP..GAP + 1.5).contains(&gap), "{gap}");
        assert!((keys + gap + KEY - 553.0).abs() < 0.01, "{keys}");
    }

    #[test]
    fn closed_and_turned_the_column_keeps_clear_of_the_camera_on_either_side() {
        let left = reported(
            (678.0, 466.0),
            [0.0, 0.0, 34.0, 84.0],
            Some(Side::Left),
            [27.667, 82.0, 40.667, 350.0],
            [84.0, 29.0, 576.667, 38.0],
        );
        assert_eq!(side(left), (Side::Left, [28.0, 82.0, 20.0]));
        let room = left.unwrap().room([0.0, 0.0, 34.0, 84.0], 1.0);
        assert!((room[3] - 68.334).abs() < 0.01, "{room:?}");
        let right = reported(
            (678.0, 466.0),
            [0.0, 84.0, 34.0, 0.0],
            RIGHT,
            [609.667, 2.333, 40.667, 381.667],
            [17.333, 29.0, 576.667, 38.0],
        );
        assert_eq!(side(right), (Side::Right, [28.0, 2.0, 82.0]));
    }

    #[test]
    fn in_split_view_away_from_the_clock_the_column_goes_where_ios_puts_its_bar() {
        let left = reported(
            (469.0, 669.0),
            [0.0, 0.0, 34.0, 0.0],
            Some(Side::Left),
            [27.667, 16.0, 40.667, 619.0],
            [16.0, 29.0, 437.0, 38.0],
        );
        assert_eq!(side(left), (Side::Left, [28.0, 16.0, 20.0]));
        let (gap, keys) = stack(669.0 - 16.0 - 20.0, KEYS);
        assert_eq!((gap, keys), (GAP, 14.0 * 36.0 - 4.0), "no wider apart");
    }

    #[test]
    fn open_in_portrait_the_top_bar_centers_on_the_clock_and_ends_before_it() {
        let strip = reported(
            (669.0, 951.0),
            [82.0, 0.0, 34.0, 0.0],
            None,
            [600.667, 82.0, 40.667, 835.0],
            [16.0, 29.0, 509.0, 38.0],
        )
        .unwrap();
        assert_eq!(
            strip,
            Strip::Top {
                clock: 48.0,
                right: 144.0
            }
        );
        for zoom in [0.5, 0.9, 1.0, 1.3, 3.0] {
            let [y, ..] = strip.room([82.0, 0.0, 34.0, 0.0], zoom);
            let center = (y + TOP + PILL / 2.0) * zoom;
            if zoom < 2.0 {
                assert!((center - 48.0).abs() < 0.01, "{zoom}: {center}");
            } else {
                assert_eq!(y, 0.0, "{zoom}: no higher than the window");
            }
        }
    }

    #[test]
    fn phones_whose_top_bar_goes_under_the_clock_have_no_strip() {
        for (size, safe, top_bar) in [
            (
                (402.0, 874.0),
                [62.0, 0.0, 34.0, 0.0],
                [16.0, 62.0, 370.0, 38.0],
            ),
            (
                (874.0, 402.0),
                [0.0, 62.0, 21.0, 62.0],
                [62.0, 0.0, 750.0, 38.0],
            ),
        ] {
            assert_eq!(reported(size, safe, None, top_bar, top_bar), None);
        }
        assert_eq!(Strip::of(&Reported::default()), None);
    }

    #[test]
    fn a_report_that_mixes_two_poses_is_no_strip_or_the_new_one() {
        let launching = reported(
            (466.0, 678.0),
            [0.0, 84.0, 34.0, 0.0],
            RIGHT,
            [341.333, 17.333, 40.667, 626.667],
            [2.333, 0.0, 379.667, 38.0],
        );
        assert_eq!(launching, None, "the bar beside the strip, not in it");
        let turned = reported(
            (669.0, 951.0),
            [82.0, 0.0, 34.0, 0.0],
            RIGHT,
            [600.667, 82.0, 40.667, 835.0],
            [16.0, 29.0, 509.0, 38.0],
        );
        assert!(matches!(turned, Some(Strip::Top { .. })), "{turned:?}");
    }

    #[test]
    fn keys_that_do_not_fit_fill_the_column() {
        for height in [100.0, 200.0, 333.0] {
            let (gap, keys) = stack(height, KEYS);
            assert_eq!((gap, keys + gap + KEY), (GAP, height));
        }
        assert_eq!(stack(36.0, KEYS).1, 0.0, "the keyboard button alone");
        assert_eq!(stack(20.0, KEYS).1, 0.0);
    }

    #[test]
    fn keys_that_nearly_fit_stand_closer() {
        let (gap, keys) = stack(525.0, KEYS);
        assert!((GAP_LEAST..GAP).contains(&gap), "{gap}");
        assert!((keys + gap + KEY - 525.0).abs() < 0.01, "{keys}");
    }
}
