use std::{
    fs::{self, OpenOptions},
    io::Write,
    sync::{mpsc, OnceLock},
    time::{Instant, SystemTime, UNIX_EPOCH},
};
#[link(name = "kernel32")]
extern "system" {
    fn GetTickCount64() -> u64;
}

static LOG: OnceLock<mpsc::SyncSender<String>> = OnceLock::new();
pub fn init() {
    let Some(base) = std::env::var_os("LOCALAPPDATA") else {
        return;
    };
    let path = std::path::PathBuf::from(base).join("sushiTimer");
    let _ = fs::create_dir_all(&path);
    let file = path.join("timing.log");
    let (tx, rx) = mpsc::sync_channel::<String>(64);
    let _ = LOG.set(tx);
    std::thread::spawn(move || {
        for line in rx {
            if fs::metadata(&file).is_ok_and(|m| m.len() > 4_000_000) {
                let _ = fs::rename(&file, path.join("timing.previous.log"));
            }
            if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(&file) {
                let _ = writeln!(f, "{}", line);
            }
        }
    });
    event("start version=0.2.2-diag");
}
pub fn event(line: &str) {
    if let Some(tx) = LOG.get() {
        let utc = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis();
        let _ = tx.try_send(format!(
            "utc={} uptime={} pid={} {}",
            utc,
            unsafe { GetTickCount64() },
            std::process::id(),
            line
        ));
    }
}
#[derive(Default)]
struct Stats {
    last: Option<Instant>,
    report: Option<Instant>,
    frames: u64,
    max_gap: u128,
    max_draw: u128,
    failed: u64,
    running: bool,
}
thread_local! {static STATS:std::cell::RefCell<Stats>=Default::default();}
pub fn frame(t: &crate::Timer, now: Instant, shown: &str, ok: bool) {
    STATS.with_borrow_mut(|s| {
        let running = t.running();
        if running != s.running {
            *s = Stats {
                running,
                ..Default::default()
            };
            event(if running { "running" } else { "stopped" });
        }
        if !running {
            return;
        }
        if let Some(last) = s.last.replace(now) {
            s.max_gap = s.max_gap.max((now - last).as_millis());
        }
        s.frames += 1;
        s.failed += u64::from(!ok);
        s.max_draw = s.max_draw.max(now.elapsed().as_millis());
        if s.report.is_none_or(|prev| (now - prev).as_millis() >= 1000) {
            event(&format!(
                "period={} elapsed={} shown={} frames={} gap_max={} draw_max={} failed={}",
                t.period,
                t.elapsed(now).as_millis(),
                shown,
                s.frames,
                s.max_gap,
                s.max_draw,
                s.failed
            ));
            *s = Stats {
                running,
                last: Some(now),
                report: Some(now),
                ..Default::default()
            };
        }
    })
}
