// What the iPhone's own safe area leaves its rounded corners to take from a row's end.
const TAKEN: f32 = 4.0;

// Cleared down the screen's long side, so the terminal keeps its width upright and its height
// sideways.
pub fn clear_of_corners((w, h): (f32, f32), bars: [f32; 4], corners: [f32; 4]) -> [f32; 4] {
    const TOP: usize = 0;
    const RIGHT: usize = 1;
    const BOTTOM: usize = 2;
    const LEFT: usize = 3;
    let mut safe = bars;
    for (radius, end, side) in [
        (corners[0], TOP, LEFT),
        (corners[1], TOP, RIGHT),
        (corners[2], BOTTOM, RIGHT),
        (corners[3], BOTTOM, LEFT),
    ] {
        let (grown, across) = if h >= w { (end, side) } else { (side, end) };
        safe[grown] = safe[grown].max(needed(radius, bars[across]));
    }
    safe
}

fn needed(radius: f32, across: f32) -> f32 {
    let from_center = radius - across - TAKEN;
    if from_center <= 0.0 {
        return 0.0;
    }
    radius - (radius * radius - from_center * from_center).sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;

    const UPRIGHT: (f32, f32) = (411.0, 891.0);
    const SIDEWAYS: (f32, f32) = (891.0, 411.0);

    #[test]
    fn bars_past_the_corners_are_the_safe_area() {
        let bars = [32.0, 0.0, 48.0, 0.0];
        assert_eq!(clear_of_corners(UPRIGHT, bars, [40.0; 4]), bars);
        assert_eq!(clear_of_corners(UPRIGHT, bars, [0.0; 4]), bars);
    }

    #[test]
    fn upright_with_no_navigation_bar_the_bottom_clears_the_corners() {
        let [top, right, bottom, left] =
            clear_of_corners(UPRIGHT, [32.0, 0.0, 0.0, 0.0], [40.0; 4]);
        assert_eq!((top, right, left), (32.0, 0.0, 0.0));
        assert!((bottom - 22.6).abs() < 0.1, "{bottom}");
    }

    #[test]
    fn sideways_the_side_without_the_camera_clears_the_corners() {
        let [top, right, bottom, left] =
            clear_of_corners(SIDEWAYS, [0.0, 0.0, 0.0, 36.0], [40.0; 4]);
        assert_eq!((top, bottom, left), (0.0, 0.0, 36.0));
        assert!((right - 22.6).abs() < 0.1, "{right}");
    }
}
