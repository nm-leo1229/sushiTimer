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
}

impl Timer {
    pub fn new(period: u64) -> Self {
        assert!(period > 0);
        Self {
            period,
            started: None,
            held: Duration::ZERO,
        }
    }
    pub fn running(&self) -> bool {
        self.started.is_some()
    }
    fn elapsed(&self, now: Instant) -> Duration {
        self.held + self.started.map_or(Duration::ZERO, |t| now - t)
    }
    pub fn phase(&self, now: Instant) -> u64 {
        (self.elapsed(now).as_millis() % self.period as u128) as u64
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
    fn late_frames_preserve_phase() {
        let mut t = Timer::new(7081);
        let now = Instant::now();
        t.toggle(now);
        assert_eq!(t.phase(now + Duration::from_millis(7081)), 0);
        assert_eq!(t.phase(now + Duration::from_millis(7081 * 500 + 319)), 319);
    }
    #[test]
    fn pause_resume() {
        let mut t = Timer::new(100);
        let start = Instant::now();
        t.toggle(start);
        t.toggle(start + Duration::from_millis(90));
        assert_eq!(t.phase(start + Duration::from_secs(1)), 90);
        t.toggle(start + Duration::from_secs(1));
        assert_eq!(t.phase(start + Duration::from_millis(1020)), 10);
    }
}
