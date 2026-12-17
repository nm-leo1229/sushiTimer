#![windows_subsystem = "windows"]
#![allow(non_snake_case)]
mod timer;
mod view;
use std::{
    cell::RefCell,
    ptr::{null, null_mut},
    time::Instant,
};
use timer::{parse_ms, seconds, Timer};
use view::{BAR, H, W};
use windows_sys::{
    core::w,
    Win32::{
        Foundation::*,
        System::LibraryLoader::GetModuleHandleW,
        UI::{HiDpi::*, WindowsAndMessaging::*},
    },
};

struct App {
    timer: Timer,
    input: Option<String>,
    replace: bool,
}

impl App {
    fn edit(&mut self) {
        self.input = Some(seconds(self.timer.period));
        self.replace = true;
    }
    fn accept(&mut self) {
        if let Some(ms) = self.input.as_deref().and_then(parse_ms) {
            let running = self.timer.running();
            self.timer = Timer::new(ms);
            if running {
                self.timer.toggle(Instant::now())
            }
            self.input = None;
        }
    }
    fn click(&mut self, x: i32) {
        if x < 54 {
            if self.input.is_some() {
                self.accept()
            } else {
                self.timer.toggle(Instant::now())
            }
        } else if x >= W - 54 {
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
                'r' | 'R' => self.timer = Timer::new(self.timer.period),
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
    static APP:RefCell<App>=RefCell::new(App{timer:Timer::new(7080),input:None,replace:false});
}

unsafe fn update(hwnd: HWND, action: impl FnOnce(&mut App)) {
    APP.with_borrow_mut(|app| {
        let running = app.timer.running();
        action(app);
        if running != app.timer.running() {
            if running {
                KillTimer(hwnd, 1);
            } else {
                SetTimer(hwnd, 1, 10, None);
            }
        }
    });
    APP.with_borrow(|app| view::draw(hwnd, app));
}

unsafe extern "system" fn window(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_LBUTTONDOWN => {
            if ((lp >> 16) as i16) < BAR as i16 {
                windows_sys::Win32::UI::Input::KeyboardAndMouse::ReleaseCapture();
                SendMessageW(hwnd, WM_NCLBUTTONDOWN, HTCAPTION as _, GetMessagePos() as _);
            } else {
                update(hwnd, |a| a.click(lp as i16 as i32));
            }
        }
        WM_CHAR => update(hwnd, |a| {
            a.key(char::from_u32(wp as u32).unwrap_or_default())
        }),
        WM_KILLFOCUS => update(hwnd, |a| a.input = None),
        WM_TIMER => APP.with_borrow(|a| view::draw(hwnd, a)),
        WM_RBUTTONUP => {
            let menu = CreatePopupMenu();
            AppendMenuW(menu, MF_STRING, 1, w!("시작 / 일시정지\tSpace"));
            AppendMenuW(menu, MF_STRING, 2, w!("반복 시간 설정 (초)\tEnter"));
            AppendMenuW(menu, MF_STRING, 3, w!("초기화\tR"));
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
                    a.click(match cmd {
                        1 => 20,
                        2 => W / 2,
                        _ => W - 30,
                    })
                })
            }
        }
        WM_DESTROY => PostQuitMessage(0),
        _ => return DefWindowProcW(hwnd, msg, wp, lp),
    }
    0
}

fn main() {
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
        update(hwnd, |_| {});
        ShowWindow(hwnd, SW_SHOW);
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}
