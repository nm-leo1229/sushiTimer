#![windows_subsystem = "windows"]
#![allow(non_snake_case)]
mod diag;
mod settings;
mod sound;
mod timer;
mod view;
use settings::{key_name, Settings};
use std::{
    cell::RefCell,
    ptr::{null, null_mut},
    time::Instant,
};
use timer::{parse_ms, seconds, Timer};
use view::{BAR, H, W};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, ReleaseCapture, SetCapture,
};
use windows_sys::{
    core::w,
    Win32::{
        Foundation::*,
        System::LibraryLoader::GetModuleHandleW,
        UI::{HiDpi::*, WindowsAndMessaging::*},
    },
};

#[derive(Clone, Copy, PartialEq)]
enum Slider {
    Volume,
    Transparency,
}

impl Slider {
    fn range(self, settings: &Settings) -> (i32, i32, i32) {
        match self {
            Self::Volume => (180, settings.volume as i32, 100),
            Self::Transparency => (
                244,
                settings.transparency as i32,
                settings::MAX_TRANSPARENCY as i32,
            ),
        }
    }
}

struct App {
    timer: Timer,
    input: Option<String>,
    replace: bool,
    settings: Settings,
    panel: bool,
    binding: bool,
    dragging: Option<Slider>,
    down: bool,
    save_failed: bool,
}

impl App {
    fn new(settings: Settings) -> Self {
        Self {
            timer: Timer::new(settings.period),
            settings,
            input: None,
            replace: false,
            panel: false,
            binding: false,
            dragging: None,
            down: false,
            save_failed: false,
        }
    }
    fn restart(&mut self, now: Instant) {
        self.timer = Timer::new(self.timer.period);
        self.timer.toggle(now);
    }
    fn slide(&mut self, x: i32) {
        let Some(slider) = self.dragging else { return };
        let (_, _, max) = slider.range(&self.settings);
        let value = (((x - 30).clamp(0, 212) * max + 106) / 212) as u8;
        match slider {
            Slider::Volume => self.settings.volume = value,
            Slider::Transparency => self.settings.transparency = value,
        }
    }
    fn poll(&mut self, down: bool, now: Instant) -> bool {
        let pressed = down && !self.down;
        self.down = down;
        if pressed && !self.binding && self.input.is_none() {
            diag::event("shortcut_restart");
            self.restart(now);
        }
        self.timer.running()
    }
    fn edit(&mut self) {
        self.binding = false;
        self.input = Some(seconds(self.timer.period));
        self.replace = true;
    }
    fn accept(&mut self) {
        if let Some(ms) = self.input.as_deref().and_then(parse_ms) {
            let running = self.timer.running();
            diag::event("period_change");
            self.timer = Timer::new(ms);
            if running {
                self.timer.toggle(Instant::now())
            }
            self.input = None;
        }
    }
    fn click(&mut self, x: i32, y: i32) {
        self.binding = false;
        if y >= H {
            if self.panel {
                self.dragging = [Slider::Volume, Slider::Transparency]
                    .into_iter()
                    .find(|s| (s.range(&self.settings).0 - y).abs() <= 13);
                if self.dragging.is_some() {
                    self.slide(x);
                } else if (265..=305).contains(&y) {
                    self.settings.tenths = !self.settings.tenths;
                } else if (309..=349).contains(&y) {
                    self.binding = true;
                    self.input = None;
                } else if y < 167 && x < 165 {
                    sound::play(self.settings.volume);
                }
            }
            return;
        }
        if x >= W - 52 && self.input.is_none() {
            self.panel = !self.panel;
            return;
        }
        if x < 54 {
            if self.input.is_some() {
                self.accept()
            } else {
                self.timer.toggle(Instant::now())
            }
        } else if x >= W - 52 || (x >= W - 85 && self.input.is_none()) {
            if self.input.take().is_none() {
                self.timer = Timer::new(self.timer.period)
            }
        } else if self.input.is_none() {
            self.edit()
        } else {
            self.replace = true;
        }
    }
    fn key(&mut self, c: char) {
        if let Some(s) = self.input.as_mut() {
            match c {
                '\r' => self.accept(),
                '\x1b' => self.input = None,
                '\x08' => {
                    s.pop();
                    self.replace = false;
                }
                '0'..='9' | '.' | ',' => {
                    if self.replace {
                        s.clear();
                        self.replace = false;
                    }
                    if s.len() < 9 {
                        s.push(if c == ',' { '.' } else { c })
                    }
                }
                _ => {}
            }
        } else {
            match c {
                ' ' => self.timer.toggle(Instant::now()),
                '\r' => self.edit(),
                '\x1b' => self.panel = false,
                '0'..='9' | '.' => {
                    self.edit();
                    self.key(c)
                }
                _ => {}
            }
        }
    }
}

thread_local! {
    static APP:RefCell<App>=RefCell::new(App::new(Settings::load()));
}

unsafe fn update(hwnd: HWND, action: impl FnOnce(&mut App)) {
    APP.with_borrow_mut(|app| {
        let old = app.settings;
        action(app);
        app.settings.period = app.timer.period;
        if old != app.settings {
            app.save_failed = app.settings.save().is_err();
        }
        if app.timer.take_alert(Instant::now()) {
            diag::event("alert");
            sound::play(app.settings.volume);
        }
    });
    APP.with_borrow(|app| view::draw(hwnd, app));
}

unsafe extern "system" fn window(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_LBUTTONDOWN => {
            let y = (lp >> 16) as i16 as i32;
            if y < BAR {
                ReleaseCapture();
                SendMessageW(hwnd, WM_NCLBUTTONDOWN, HTCAPTION as _, GetMessagePos() as _);
            } else {
                update(hwnd, |a| a.click(lp as i16 as i32, y));
                if APP.with_borrow(|a| a.dragging.is_some()) {
                    SetCapture(hwnd);
                }
            }
        }
        WM_MOUSEMOVE if APP.with_borrow(|a| a.dragging.is_some()) => {
            update(hwnd, |a| a.slide(lp as i16 as i32))
        }
        WM_LBUTTONUP if APP.with_borrow(|a| a.dragging.is_some()) => {
            APP.with_borrow_mut(|a| {
                if a.dragging.take() == Some(Slider::Volume) {
                    sound::play(a.settings.volume)
                }
            });
            ReleaseCapture();
        }
        WM_CAPTURECHANGED => APP.with_borrow_mut(|a| a.dragging = None),
        WM_CHAR => update(hwnd, |a| {
            a.key(char::from_u32(wp as u32).unwrap_or_default())
        }),
        WM_KILLFOCUS => update(hwnd, |a| {
            a.input = None;
            a.binding = false;
        }),
        WM_TIMER => {
            let redraw = APP.with_borrow_mut(|a| {
                let down = GetAsyncKeyState(a.settings.key as i32) < 0;
                a.poll(down, Instant::now())
            });
            if redraw {
                update(hwnd, |_| {});
            }
        }
        WM_RBUTTONUP => {
            let menu = CreatePopupMenu();
            AppendMenuW(menu, MF_STRING, 1, w!("시작 / 일시정지\tSpace"));
            AppendMenuW(menu, MF_STRING, 2, w!("반복 시간 설정 (초)\tEnter"));
            AppendMenuW(menu, MF_STRING, 3, w!("정지 및 초기화"));
            AppendMenuW(menu, MF_STRING, 5, w!("설정"));
            AppendMenuW(menu, MF_SEPARATOR, 0, null());
            AppendMenuW(menu, MF_STRING, 4, w!("종료\tAlt+F4"));
            let mut p = POINT::default();
            GetCursorPos(&mut p);
            SetForegroundWindow(hwnd);
            let cmd = TrackPopupMenu(menu, TPM_RETURNCMD, p.x, p.y, 0, hwnd, null());
            DestroyMenu(menu);
            if cmd == 4 {
                DestroyWindow(hwnd);
            } else if cmd != 0 {
                update(hwnd, |a| {
                    a.input = None;
                    a.binding = false;
                    match cmd {
                        1 => a.timer.toggle(Instant::now()),
                        2 => a.edit(),
                        3 => a.timer = Timer::new(a.timer.period),
                        _ => a.panel = !a.panel,
                    }
                })
            }
        }
        WM_DESTROY => PostQuitMessage(0),
        _ => return DefWindowProcW(hwnd, msg, wp, lp),
    }
    0
}

fn main() {
    diag::init();
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let class = WNDCLASSW {
            lpfnWndProc: Some(window),
            hInstance: GetModuleHandleW(null()),
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            lpszClassName: w!("sushiTimer"),
            ..Default::default()
        };
        RegisterClassW(&class);
        let hwnd = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_LAYERED,
            class.lpszClassName,
            class.lpszClassName,
            WS_POPUP,
            (GetSystemMetrics(SM_CXSCREEN) - W) / 2,
            64,
            W,
            H,
            null_mut(),
            null_mut(),
            class.hInstance,
            null(),
        );
        if hwnd.is_null() {
            MessageBoxW(
                null_mut(),
                w!("창을 만들 수 없습니다."),
                class.lpszClassName,
                MB_ICONERROR,
            );
            return;
        }
        update(hwnd, |a| {
            a.down = GetAsyncKeyState(a.settings.key as i32) < 0
        });
        SetTimer(hwnd, 1, 10, None);
        ShowWindow(hwnd, SW_SHOW);
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            if msg.message == WM_KEYDOWN {
                let key = msg.wParam as u8;
                if APP.with_borrow(|a| a.binding) {
                    update(hwnd, |a| {
                        if key == 27 {
                            a.binding = false;
                        } else if key_name(key).is_some() {
                            a.settings.key = key;
                            a.down = true;
                            a.binding = false;
                        }
                    });
                    continue;
                }
                if APP.with_borrow(|a| a.input.is_none() && key == a.settings.key) {
                    if msg.lParam & (1 << 30) == 0 {
                        update(hwnd, |a| {
                            a.poll(true, Instant::now());
                        });
                    }
                    continue;
                }
            }
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

#[test]
fn shortcut_restarts_once_per_press_and_respects_editing() {
    let mut app = App::new(Settings::default());
    let now = Instant::now();
    let at = |ms| now + std::time::Duration::from_millis(ms);
    assert_eq!(app.settings.key, b'F');
    assert!(app.poll(true, now));
    assert!(app.poll(true, at(500)));
    assert_eq!(app.timer.remaining(at(500)), 6580);
    app.poll(false, at(501));
    app.poll(true, at(510));
    assert_eq!(app.timer.remaining(at(510)), 7080);
    app.timer.toggle(at(520));
    app.poll(false, at(530));
    app.edit();
    assert!(!app.poll(true, at(540)));
    app.input = None;
    app.poll(false, at(550));
    assert!(app.poll(true, at(560)));
    assert_eq!(app.timer.remaining(at(560)), 7080);
}

#[test]
fn transparency_slider_is_independent_and_bounded() {
    let mut app = App::new(Settings::default());
    app.click(W - 30, BAR + 10);
    app.click(136, 244);
    assert_eq!(app.settings.transparency, 45);
    app.slide(300);
    assert_eq!(app.settings.transparency, 90);
    app.slide(-10);
    assert_eq!(app.settings.transparency, 0);
    assert_eq!(app.settings.volume, 50);
    app.click(242, 180);
    assert_eq!(app.settings.volume, 100);
    assert_eq!(app.settings.transparency, 0);
}
