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
/// How far under the battery the top key can be pulled.
const CLEAR: f32 = 15.0;
/// Where iOS starts a bar of its own under the clock and battery: closed, below the camera too, and
/// open in landscape. Anywhere else at the side it shows neither.
const UNDER_CLOSED: f32 = 174.0;
const UNDER_LANDSCAPE: f32 = 124.0;
/// Closed, the Duo's corners along its hinge are 8. Text may run into those, Eli decided.
const SHARP: f32 = 10.0;
/// How far from the top and bottom the terminal keeps where a corner beside it is rounded. That deep
/// the corner is only a few points wide, which the terminal leaves free at the side.
const DEPTH: f32 = BAR;
/// Half the height of the tallest text in the top bar.
const NAME: f32 = 7.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Left,
    Right,
}

/// The radii of the screen's corners beside the terminal, 0 for sharp ones.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Round {
    pub top: f32,
    pub bottom: f32,
}

impl Round {
    fn of(top: f32, bottom: f32) -> Round {
        let [top, bottom] = [top, bottom].map(|r| if r > SHARP { r } else { 0.0 });
        Round { top, bottom }
    }

    fn side(self) -> f32 {
        width(self.top.max(self.bottom), DEPTH)
    }
}

/// How much of the screen's width a corner takes `depth` from its top or bottom.
fn width(radius: f32, depth: f32) -> f32 {
    let from_center = (radius - depth).max(0.0);
    radius - (radius * radius - from_center * from_center).sqrt()
}

/// The part of the screen an iPhone Duo keeps for its clock and battery, in the window's points,
/// which Horde's zoom doesn't scale.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Strip {
    Side {
        side: Side,
        edge: f32,
        /// Where the battery ends, or iOS's own bar would start.
        top: f32,
        /// How far under `top` the top key can be pulled.
        clear: f32,
        bottom: f32,
        round: Round,
    },
    Top {
        clock: f32,
        right: f32,
        round: Round,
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
    /// The radius of each corner: top left, top right, bottom right, bottom left.
    pub corners: [f32; 4],
}

/// Where the battery ends when iOS's own bar would start at `bar`, if it's above that bar.
// iOS doesn't say where the battery ends: these are from screenshots of Eli's phone, on 5G. An
// arrow for location above the clock moves it about 10 lower, over the top key, which is fine.
fn battery(bar: f32) -> Option<f32> {
    if (bar - UNDER_CLOSED).abs() < 1.0 {
        Some(445.0 / 3.0)
    } else if (bar - UNDER_LANDSCAPE).abs() < 1.0 {
        Some(287.0 / 3.0)
    } else {
        None
    }
}

impl Strip {
    // While the phone folds or turns, UIKit changes the insets, the side and the bars one by one:
    // a mix of two poses is no strip.
    pub fn of(reported: &Reported) -> Option<Strip> {
        let [safe_top, safe_right, safe_bottom, safe_left] = reported.safe;
        let [top_left, top_right, bottom_right, bottom_left] = reported.corners;
        let [top, right, _, left] = reported.top_bar;
        if top + BAR <= safe_top && right > left {
            return Some(Strip::Top {
                clock: top + BAR / 2.0,
                right,
                round: Round::of(top_left.max(top_right), bottom_left.max(bottom_right)),
            });
        }
        let side = reported.side?;
        let [top, right, bottom, left] = reported.side_bar;
        let (edge, inset) = match side {
            Side::Left => (left, safe_left),
            Side::Right => (right, safe_right),
        };
        let within = inset <= 0.0 || edge + COLUMN <= inset;
        let (top, clear) = battery(top).map_or((top, 0.0), |battery| (battery, CLEAR));
        (safe_top <= 0.0 && edge > 0.0 && within).then_some(Strip::Side {
            side,
            edge,
            top,
            clear,
            bottom: if bottom > safe_bottom { bottom } else { FOOT },
            round: match side {
                Side::Left => Round::of(top_right, bottom_right),
                Side::Right => Round::of(top_left, bottom_left),
            },
        })
    }

    pub fn round(self) -> Round {
        match self {
            Strip::Side { round, .. } | Strip::Top { round, .. } => round,
        }
    }

    /// What the terminal leaves free under it with nothing else there.
    pub fn under(self, zoom: f32) -> f32 {
        match self {
            Strip::Side { round, .. } => round.bottom.min(DEPTH) / zoom,
            Strip::Top { round, .. } => round.bottom / zoom,
        }
    }

    /// How far from the shell's right edge the clock or a rounded corner reaches into the top bar.
    pub fn beside_top_bar(self, zoom: f32) -> f32 {
        match self {
            Strip::Top { right, .. } => right / zoom,
            Strip::Side {
                side: Side::Left,
                round,
                ..
            } => {
                let text = shell_top(round, zoom) + TOP + PILL / 2.0 - NAME;
                (width(round.top, text * zoom) - round.side()) / zoom
            }
            Strip::Side { .. } => 0.0,
        }
    }

    /// What the shell leaves free at the window's edges, in the points of a view zoomed by `zoom`.
    pub fn room(self, [top, right, bottom, left]: [f32; 4], zoom: f32) -> [f32; 4] {
        let [top, right, bottom, left] = [top, right, bottom, left].map(|v| v / zoom);
        match self {
            Strip::Side {
                side, edge, round, ..
            } => {
                let taken = (edge + COLUMN) / zoom;
                let top = top.max(shell_top(round, zoom));
                let beside = round.side() / zoom;
                match side {
                    Side::Left => [top, right + beside, bottom, taken],
                    Side::Right => [top, taken, bottom, left + beside],
                }
            }
            Strip::Top { clock, .. } => {
                let bar = (clock / zoom - TOP - PILL / 2.0).max(0.0);
                [bar, right, bottom, left]
            }
        }
    }
}

/// Zoomed out, the top bar is too low for the terminal under it to start past a rounded corner.
fn shell_top(round: Round, zoom: f32) -> f32 {
    (round.top.min(DEPTH) / zoom - BAR).max(0.0)
}

/// The gap between `keys` keys above the keyboard button in a column `height` tall.
pub fn gap(height: f32, keys: usize) -> f32 {
    let tight = (height - KEY) / keys as f32 - KEY;
    if (GAP_LEAST..=GAP_MOST).contains(&tight) {
        tight
    } else {
        GAP
    }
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
        cornered(size, safe, side, side_bar, top_bar, [0.0; 4])
    }

    fn cornered(
        size: (f32, f32),
        safe: [f32; 4],
        side: Option<Side>,
        side_bar: [f32; 4],
        top_bar: [f32; 4],
        corners: [f32; 4],
    ) -> Option<Strip> {
        Strip::of(&Reported {
            safe,
            side,
            side_bar: inset(size, side_bar),
            top_bar: inset(size, top_bar),
            corners,
        })
    }

    fn side(strip: Option<Strip>) -> (Side, [f32; 4]) {
        match strip {
            Some(Strip::Side {
                side,
                edge,
                top,
                clear,
                bottom,
                ..
            }) => (side, [edge, top, clear, bottom].map(f32::round)),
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
        assert_eq!(side(strip), (Side::Right, [28.0, 148.0, 15.0, 20.0]));
        let [top, right, bottom, left] = strip.unwrap().room([0.0, 84.0, 34.0, 0.0], 1.0);
        assert_eq!((top, bottom, left), (0.0, 34.0, 0.0));
        assert!((466.0 - right - 397.667).abs() < 0.01, "{right}");
        assert_eq!(gap(678.0 - 148.0 - 20.0, KEYS), GAP);
    }

    #[test]
    fn open_in_landscape_the_keys_spread_up_to_the_battery() {
        assert_eq!(side(landscape()), (Side::Right, [28.0, 96.0, 15.0, 20.0]));
        let gap = gap(669.0 - 96.0 - 20.0, KEYS);
        assert!((GAP..GAP + 1.5).contains(&gap), "{gap}");
        let all = KEY + KEYS as f32 * (KEY + gap);
        assert!((all - 553.0).abs() < 0.01, "{all}");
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
        assert_eq!(side(left), (Side::Left, [28.0, 82.0, 0.0, 20.0]));
        let room = left.unwrap().room([0.0, 0.0, 34.0, 84.0], 1.0);
        assert!((room[3] - 68.334).abs() < 0.01, "{room:?}");
        let right = reported(
            (678.0, 466.0),
            [0.0, 84.0, 34.0, 0.0],
            RIGHT,
            [609.667, 2.333, 40.667, 381.667],
            [17.333, 29.0, 576.667, 38.0],
        );
        assert_eq!(side(right), (Side::Right, [28.0, 2.0, 0.0, 82.0]));
    }

    #[test]
    fn the_shell_clears_the_rounded_corners_beside_the_terminal_and_not_the_sharp_ones() {
        let around = |strip: Option<Strip>, safe| {
            let strip = strip.unwrap();
            let [top, right, _, left] = strip.room(safe, 1.0);
            let beside = match strip {
                Strip::Side {
                    side: Side::Left, ..
                } => right,
                _ => left,
            };
            (
                strip.round(),
                [top, beside, strip.under(1.0)].map(f32::round),
            )
        };
        let upright = [0.0, 84.0, 34.0, 0.0];
        let strip = cornered(
            (466.0, 678.0),
            upright,
            RIGHT,
            [397.667, 174.0, 40.667, 470.0],
            [2.333, 29.0, 379.667, 38.0],
            [8.0, 59.0, 59.0, 8.0],
        );
        assert_eq!(around(strip, upright), (Round::default(), [0.0; 3]));
        let rounded_down = cornered(
            (678.0, 466.0),
            upright,
            RIGHT,
            [609.667, 2.333, 40.667, 381.667],
            [17.333, 29.0, 576.667, 38.0],
            [8.0, 8.0, 59.0, 59.0],
        );
        let round = Round {
            top: 0.0,
            bottom: 59.0,
        };
        assert_eq!(around(rounded_down, upright), (round, [0.0, 4.0, 38.0]));
        let safe = [0.0, 0.0, 34.0, 84.0];
        let sharp_down = cornered(
            (678.0, 466.0),
            safe,
            Some(Side::Left),
            [27.667, 82.0, 40.667, 350.0],
            [84.0, 29.0, 576.667, 38.0],
            [59.0, 59.0, 8.0, 8.0],
        );
        let round = Round {
            top: 59.0,
            bottom: 0.0,
        };
        assert_eq!(around(sharp_down, safe), (round, [0.0, 4.0, 0.0]));
        let open = cornered(
            (951.0, 669.0),
            upright,
            RIGHT,
            [882.667, 124.0, 40.667, 511.0],
            [16.0, 29.0, 851.0, 38.0],
            [55.0; 4],
        );
        let round = Round {
            top: 55.0,
            bottom: 55.0,
        };
        assert_eq!(around(open, upright), (round, [0.0, 3.0, 38.0]));
    }

    #[test]
    fn a_corner_is_no_narrower_than_on_the_duos_screen() {
        // Read off the simulator's screenshots with the corners drawn in.
        for (radius, depth, wide) in [
            (59.0, 6.0, 32.7),
            (59.0, 18.0, 16.0),
            (59.0, 38.0, 4.0),
            (59.0, 60.0, 0.0),
            (55.0, 12.0, 19.0),
            (55.0, 24.0, 8.7),
            (55.0, 38.0, 2.7),
        ] {
            let got = width(radius, depth);
            assert!(
                (wide - 0.2..wide + 2.0).contains(&got),
                "{radius} {depth}: {got}"
            );
        }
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
        assert_eq!(side(left), (Side::Left, [28.0, 16.0, 0.0, 20.0]));
        assert_eq!(gap(669.0 - 16.0 - 20.0, KEYS), GAP, "no wider apart");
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
                right: 144.0,
                round: Round::default(),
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
    fn keys_that_do_not_fit_stand_no_closer() {
        for height in [20.0, 100.0, 200.0, 333.0] {
            assert_eq!(gap(height, KEYS), GAP);
        }
    }

    #[test]
    fn keys_that_nearly_fit_stand_closer() {
        let gap = gap(525.0, KEYS);
        assert!((GAP_LEAST..GAP).contains(&gap), "{gap}");
        assert!((KEY + KEYS as f32 * (KEY + gap) - 525.0).abs() < 0.01);
    }
}
