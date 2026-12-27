use std::collections::VecDeque;
use std::time::{Duration, Instant};

/// One answer the core or a sleeping phone was late with doesn't make the link slow.
const TRIPS: usize = 3;

const SLOWEST: Duration = Duration::from_secs(3);

const FORGIVES: u32 = 10;

const SLOWEST_UPLINK: u64 = 8 << 10;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Patience {
    pub ask_after: Duration,
    pub waiting_after: Duration,
    pub gone_after: Duration,
}

impl Default for Patience {
    fn default() -> Self {
        Patience {
            ask_after: Duration::from_secs(1),
            waiting_after: Duration::from_secs(1),
            gone_after: Duration::from_secs(2),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Health {
    Answering,
    Waiting,
    Gone,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Sent {
    Plain,
    Answered,
}

pub(crate) struct Flow {
    patience: Patience,
    pub sent: u64,
    pub confirmed: u64,
    unanswered: Option<Instant>,
    heard: Instant,
    asked: Option<Instant>,
    slowest: (Duration, Instant),
    trips: VecDeque<Duration>,
}

impl Flow {
    pub fn new(patience: Patience, now: Instant) -> Flow {
        Flow {
            patience,
            sent: 0,
            confirmed: 0,
            unanswered: None,
            heard: now,
            asked: None,
            slowest: (Duration::ZERO, now),
            trips: VecDeque::new(),
        }
    }

    pub fn trip(&mut self, trip: Duration) {
        if self.trips.len() == TRIPS {
            self.trips.pop_front();
        }
        self.trips.push_back(trip);
    }

    pub fn round_trip(&self) -> Option<Duration> {
        self.trips.iter().min().copied()
    }

    pub fn sent(&mut self, bytes: usize, what: Sent, now: Instant) -> u64 {
        self.sent += bytes as u64;
        if what != Sent::Plain {
            self.unanswered.get_or_insert(now);
        }
        self.sent
    }

    pub fn heard(&mut self, now: Instant) {
        self.slowest = (self.slowest(now), now);
        self.heard = now;
        self.unanswered = None;
    }

    pub fn answered(&mut self, sent: u64) {
        self.confirmed = self.confirmed.max(sent);
    }

    pub fn heard_within(&self, time: Duration, now: Instant) -> bool {
        now.saturating_duration_since(self.heard) < time
    }

    pub fn should_ask(&self, now: Instant) -> bool {
        self.unanswered
            .is_some_and(|at| now.saturating_duration_since(at) >= self.patience.ask_after)
    }

    pub fn ask(&mut self, now: Instant) -> bool {
        let first = self.asked.is_none();
        self.asked.get_or_insert(now);
        first
    }

    pub fn ask_answered(&mut self) {
        self.asked = None;
    }

    pub fn health(&self, now: Instant) -> Health {
        let slowest = self.remembered(now);
        let uplink = Duration::from_millis((self.sent - self.confirmed) * 1000 / SLOWEST_UPLINK);
        let silence = self.silence(now).saturating_sub(uplink);
        if silence >= self.patience.gone_after.max(slowest * 3) {
            Health::Gone
        } else if silence >= self.patience.waiting_after.max(slowest * 2) {
            Health::Waiting
        } else {
            Health::Answering
        }
    }

    pub fn slowest(&self, now: Instant) -> Duration {
        self.remembered(now).max(self.silence(now).min(SLOWEST))
    }

    fn remembered(&self, now: Instant) -> Duration {
        let (slowest, at) = self.slowest;
        slowest.saturating_sub(now.saturating_duration_since(at) / FORGIVES)
    }

    pub fn expect_slow(&mut self, slowest: Duration, now: Instant) {
        self.slowest = (slowest, now);
    }

    fn silence(&self, now: Instant) -> Duration {
        self.asked.map_or(Duration::ZERO, |asked| {
            now.saturating_duration_since(asked.max(self.heard))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Clock(Instant);

    impl Clock {
        fn at(&self, secs: f64) -> Instant {
            self.0 + Duration::from_secs_f64(secs)
        }
    }

    fn flow() -> (Flow, Clock) {
        let start = Instant::now();
        let flow = Flow::new(Patience::default(), start);
        (flow, Clock(start))
    }

    #[test]
    fn a_key_nothing_answers_is_noticed_in_seconds() {
        let (mut f, t) = flow();
        f.sent(10, Sent::Answered, t.at(10.0));
        assert!(!f.should_ask(t.at(10.9)));
        assert!(f.should_ask(t.at(11.0)));
        assert!(f.ask(t.at(11.0)));
        assert!(!f.ask(t.at(11.2)), "one test at a time");
        assert_eq!(f.health(t.at(11.9)), Health::Answering);
        assert_eq!(f.health(t.at(12.1)), Health::Waiting);
        assert_eq!(f.health(t.at(13.1)), Health::Gone);
        f.heard(t.at(13.2));
        assert_eq!(f.health(t.at(13.2)), Health::Answering);
    }

    #[test]
    fn a_round_trip_is_the_links_and_not_one_late_answers() {
        let (mut f, _) = flow();
        let ms = Duration::from_millis;
        assert_eq!(f.round_trip(), None);
        for trip in [ms(20), ms(30_000), ms(25)] {
            f.trip(trip);
        }
        assert_eq!(f.round_trip(), Some(ms(20)));
        for trip in [ms(240), ms(210), ms(400)] {
            f.trip(trip);
        }
        assert_eq!(f.round_trip(), Some(ms(210)));
    }

    #[test]
    fn a_quiet_connection_that_owes_no_answer_is_fine() {
        let (mut f, t) = flow();
        f.sent(13, Sent::Plain, t.at(0.0));
        assert!(!f.should_ask(t.at(600.0)));
        assert_eq!(f.health(t.at(600.0)), Health::Answering);
    }

    #[test]
    fn output_that_trickles_in_keeps_the_connection() {
        let (mut f, t) = flow();
        f.sent(10, Sent::Answered, t.at(0.0));
        f.ask(t.at(1.0));
        for i in 0..40 {
            f.heard(t.at(1.5 + f64::from(i) * 0.9));
            assert_eq!(
                f.health(t.at(2.3 + f64::from(i) * 0.9)),
                Health::Answering,
                "{i}"
            );
        }
    }

    #[test]
    fn a_link_that_was_slow_gets_longer_until_it_has_been_quick_for_a_while() {
        let (mut f, t) = flow();
        f.ask(t.at(0.0));
        assert_eq!(f.health(t.at(2.5)), Health::Gone);
        f.heard(t.at(2.5));
        f.ask_answered();
        f.ask(t.at(3.0));
        assert_eq!(f.health(t.at(7.0)), Health::Answering);
        assert_eq!(f.health(t.at(8.0)), Health::Waiting);
        assert_eq!(f.health(t.at(10.0)), Health::Gone);
        f.heard(t.at(3.1));
        f.ask_answered();
        f.ask(t.at(33.0));
        assert_eq!(f.health(t.at(35.1)), Health::Gone);
    }

    #[test]
    fn an_upload_on_its_way_out_gets_the_time_a_slow_link_needs() {
        let (mut f, t) = flow();
        let chunk = f.sent(340 << 10, Sent::Answered, t.at(0.0));
        f.ask(t.at(1.0));
        assert_eq!(f.health(t.at(40.0)), Health::Answering);
        assert_eq!(f.health(t.at(50.0)), Health::Gone);
        f.heard(t.at(40.0));
        f.answered(chunk);
        assert_eq!(f.health(t.at(50.0)), Health::Gone);
    }
}
