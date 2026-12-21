use std::time::{Duration, Instant};

pub fn parse_ms(s: &str) -> Option<u64> {
    let (whole, fraction) = s.split_once('.').unwrap_or((s, ""));
    if whole.len() > 5
        || fraction.len() > 3
        || !whole
            .bytes()
            .chain(fraction.bytes())
            .all(|b| b.is_ascii_digit())
    {
        return None;
    }
    let seconds = if whole.is_empty() {
        0
    } else {
        whole.parse::<u64>().ok()?
    };
    let ms = seconds * 1000 + format!("{fraction:0<3}").parse::<u64>().ok()?;
    (ms > 0).then_some(ms)
}

pub fn seconds(ms: u64) -> String {
    if ms.is_multiple_of(10) {
        format!("{}.{:02}", ms / 1000, ms % 1000 / 10)
    } else {
        format!("{}.{:03}", ms / 1000, ms % 1000)
    }
}

pub struct Timer {
    pub period: u64,
    started: Option<Instant>,
    held: Duration,
    alerted_cycle: Option<u128>,
}

impl Timer {
    pub fn new(period: u64) -> Self {
        assert!(period > 0);
        Self {
            period,
            started: None,
            held: Duration::ZERO,
            alerted_cycle: None,
        }
    }
    pub fn running(&self) -> bool {
        self.started.is_some()
    }
    pub(crate) fn elapsed(&self, now: Instant) -> Duration {
        self.held + self.started.map_or(Duration::ZERO, |t| now - t)
    }
    pub fn remaining(&self, now: Instant) -> u64 {
        let elapsed = self.elapsed(now).as_nanos();
        let phase = elapsed % Duration::from_millis(self.period).as_nanos();
        if elapsed > 0 && phase == 0 {
            return 0;
        }
        self.period - (phase / 1_000_000) as u64
    }
    pub fn display_remaining(&self, now: Instant) -> u64 {
        let left = self.remaining(now);
        // Keep zero visible for one refresh without delaying the next cycle.
        if self.period >= 500
            && self.elapsed(now) >= Duration::from_millis(self.period)
            && self.period - left < 17
        {
            return 0;
        }
        left
    }
    pub fn warning_active(&self, now: Instant) -> bool {
        let cycle = self.elapsed(now).as_millis() / self.period as u128;
        self.alerted_cycle == Some(cycle)
    }
    pub fn take_alert(&mut self, now: Instant) -> bool {
        if !self.running() || self.period < 1000 {
            return false;
        }
        let ms = self.elapsed(now).as_millis();
        let period = self.period as u128;
        let cycle = ms / period;
        if ms % period < period - 1000 || self.alerted_cycle == Some(cycle) {
            return false;
        }
        self.alerted_cycle = Some(cycle);
        true
    }
    pub fn toggle(&mut self, now: Instant) {
        if self.running() {
            self.held = self.elapsed(now);
            self.started = None
        } else {
            self.started = Some(now)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn one_alert_per_cycle_even_when_frames_skip_and_pause() {
        let mut t = Timer::new(7081);
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        t.toggle(start);
        assert!(!t.take_alert(at(6080)));
        assert!(!t.warning_active(at(6080)));
        assert!(t.take_alert(at(6086)));
        assert!(t.warning_active(at(6086)));
        t.toggle(at(6090));
        assert!(t.warning_active(at(6100)));
        assert!(!t.take_alert(at(6100)));
        t.toggle(at(6190));
        assert!(!t.take_alert(at(6200)));
        assert!(t.warning_active(at(7180)));
        assert!(!t.warning_active(at(7181)));
        assert!(!t.take_alert(at(13261)));
        assert!(t.take_alert(at(13262)));
    }
    #[test]
    fn short_periods() {
        let now = Instant::now();
        for period in [999, 1000] {
            let mut t = Timer::new(period);
            assert!(!t.take_alert(now));
            t.toggle(now);
            assert_eq!(t.take_alert(now), period == 1000);
            assert_eq!(t.take_alert(now + Duration::from_secs(1)), period == 1000);
        }
    }
    #[test]
    fn decimal_input() {
        for (s, ms) in [
            ("7.08", 7080),
            (".001", 1),
            ("1.2", 1200),
            ("99999.999", 99999999),
            ("8", 8000),
        ] {
            assert_eq!(parse_ms(s), Some(ms));
            assert_eq!(parse_ms(&seconds(ms)), Some(ms));
        }
        for s in ["", "0.000", "2.0001", "1.2.3", "-1", "100000", "abc"] {
            assert_eq!(parse_ms(s), None)
        }
    }
    #[test]
    fn countdown_repeats_without_drift() {
        let mut t = Timer::new(7081);
        let now = Instant::now();
        assert_eq!(t.remaining(now), 7081);
        t.toggle(now);
        for (ms, left) in [
            (0, 7081),
            (1, 7080),
            (7080, 1),
            (7081, 0),
            (7082, 7080),
            (7081 * 500 + 319, 6762),
        ] {
            assert_eq!(t.remaining(now + Duration::from_millis(ms)), left);
        }
    }
    #[test]
    fn zero_is_visible_without_extending_the_cycle() {
        let mut t = Timer::new(7080);
        let start = Instant::now();
        t.toggle(start);
        for (ms, left) in [(0, 7080), (7080, 0), (7090, 0), (7100, 7060), (14160, 0)] {
            assert_eq!(t.display_remaining(start + Duration::from_millis(ms)), left);
        }
    }
    #[test]
    fn pause_resume() {
        let mut t = Timer::new(100);
        let start = Instant::now();
        t.toggle(start);
        t.toggle(start + Duration::from_millis(90));
        assert_eq!(t.remaining(start + Duration::from_secs(1)), 10);
        t.toggle(start + Duration::from_secs(1));
        assert_eq!(t.remaining(start + Duration::from_millis(1020)), 90);
    }
}
