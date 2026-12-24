pub const KEEP_MS: i64 = 30_000;

pub fn over(left_ms: i64, now_ms: i64) -> bool {
    now_ms - left_ms >= KEEP_MS
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_return_after_the_kept_time_finds_it_over_even_if_the_timer_slept() {
        assert!(!over(1_000, 1_000));
        assert!(!over(1_000, 1_000 + KEEP_MS - 1));
        assert!(over(1_000, 1_000 + KEEP_MS));
        assert!(over(1_000, 1_000 + 8 * 3_600_000));
    }
}
