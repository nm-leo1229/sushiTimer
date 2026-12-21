use super::*;
use windows_sys::Win32::Graphics::Gdi::*;

pub const W: i32 = 272;
pub const H: i32 = 120;
pub const BAR: i32 = 82;
const GREEN: u32 = 0x12ed92;
const WHITE: u32 = 0xffffff;

// GDI renders a grayscale coverage mask. UpdateLayeredWindow needs premultiplied BGRA.
fn over(dst: u32, color: u32, a: u32) -> u32 {
    let channel = |shift: u32| {
        ((((color >> shift) & 255) * a + ((dst >> shift) & 255) * (255 - a) + 127) / 255) << shift
    };
    ((a + (dst >> 24) * (255 - a) / 255) << 24) | channel(16) | channel(8) | channel(0)
}

unsafe fn label(dc: HDC, [x, y, width, height]: [i32; 4], size: i32, s: &str, symbol: bool) {
    let face = if !symbol && !s.is_ascii() {
        w!("Malgun Gothic")
    } else if symbol {
        w!("Segoe UI Symbol")
    } else {
        w!("Segoe UI")
    };
    let font = CreateFontW(
        -size,
        0,
        0,
        0,
        if size > 30 { 800 } else { 600 },
        0,
        0,
        0,
        DEFAULT_CHARSET as _,
        0,
        0,
        ANTIALIASED_QUALITY as _,
        0,
        face,
    );
    let old = SelectObject(dc, font);
    let mut rect = RECT {
        left: x,
        top: y,
        right: x + width,
        bottom: y + height,
    };
    let utf: Vec<u16> = s.encode_utf16().collect();
    DrawTextW(
        dc,
        utf.as_ptr(),
        utf.len() as _,
        &mut rect,
        DT_CENTER | DT_VCENTER | DT_SINGLELINE,
    );
    SelectObject(dc, old);
    DeleteObject(font);
}

fn countdown_text(left: u64, period: u64, tenths: bool) -> String {
    if tenths {
        // Don't display zero while a fraction of a second remains.
        let ticks = left.div_ceil(100);
        format!("{}.{}", ticks / 10, ticks % 10)
    } else if period.is_multiple_of(10) {
        format!("{}.{:02}", left / 1000, left % 1000 / 10)
    } else {
        format!("{}.{:03}", left / 1000, left % 1000)
    }
}

#[test]
fn tenths_do_not_show_zero_early() {
    for (ms, expected) in [
        (7081, "7.1"),
        (1001, "1.1"),
        (1000, "1.0"),
        (900, "0.9"),
        (1, "0.1"),
        (0, "0.0"),
    ] {
        assert_eq!(countdown_text(ms, 7081, true), expected);
    }
    assert_eq!(countdown_text(7080, 7080, false), "7.08");
    assert_eq!(countdown_text(7080, 7081, false), "7.080");
}

pub unsafe fn draw(hwnd: HWND, app: &App) {
    let height = if app.panel { 436 } else { H };
    let dc = CreateCompatibleDC(null_mut());
    if dc.is_null() {
        return;
    }
    let mut info = BITMAPINFO::default();
    info.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as _;
    info.bmiHeader.biWidth = W;
    info.bmiHeader.biHeight = -height;
    info.bmiHeader.biPlanes = 1;
    info.bmiHeader.biBitCount = 32;
    let mut ptr = null_mut();
    let bitmap = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut ptr, null_mut(), 0);
    if bitmap.is_null() {
        DeleteDC(dc);
        return;
    }
    let old = SelectObject(dc, bitmap);
    let pixels = std::slice::from_raw_parts_mut(ptr.cast::<u32>(), (W * height) as usize);
    pixels.fill(0);
    SetBkMode(dc, TRANSPARENT as _);
    SetTextColor(dc, WHITE);
    let now = Instant::now();
    let left = app.timer.display_remaining(now);
    let numeral_color = if app.timer.warning_active(now) {
        0xff4141
    } else {
        GREEN
    };
    let period = app.timer.period;
    let remaining = countdown_text(left, period, app.settings.tenths);
    let size = match seconds(period).len() {
        0..=5 => 68,
        6 => 62,
        7 => 54,
        8 => 48,
        _ => 43,
    };
    label(dc, [0, -4, W, 86], size, &remaining, false);
    let setting = seconds(period);
    let editing = app.input.is_some();
    let value = app.input.as_ref().unwrap_or(&setting);
    label(
        dc,
        [
            if editing { 48 } else { 75 },
            BAR,
            if editing { W - 96 } else { 122 },
            34,
        ],
        19,
        if value.is_empty() {
            "0.001 – 99999.999"
        } else {
            value
        },
        false,
    );
    label(
        dc,
        [16, BAR, 36, 34],
        15,
        if editing {
            "✓"
        } else if app.timer.running() {
            "Ⅱ"
        } else {
            "▶"
        },
        true,
    );
    label(
        dc,
        [if editing { W - 52 } else { W - 84 }, BAR, 36, 34],
        20,
        if editing { "×" } else { "↺" },
        true,
    );
    if !editing {
        label(
            dc,
            [W - 52, BAR, 36, 34],
            20,
            if app.panel { "×" } else { "⚙" },
            true,
        );
    }
    if app.panel {
        label(dc, [21, 132, 28, 30], 14, "▶", true);
        label(dc, [48, 132, 78, 30], 15, "알림 볼륨", false);
        label(
            dc,
            [187, 132, 64, 30],
            16,
            &format!("{}%", app.settings.volume),
            false,
        );
        label(dc, [20, 196, 118, 30], 15, "전체 UI 투명도", false);
        label(
            dc,
            [187, 196, 64, 30],
            16,
            &format!("{}%", app.settings.transparency),
            false,
        );
        label(dc, [22, 265, 144, 38], 15, "소수점 한 자리 표시", false);
        for (y, title, action, code) in [
            (309, "초기화 후 시작", Shortcut::Restart, app.settings.key),
            (
                353,
                "시작 / 일시정지",
                Shortcut::Pause,
                app.settings.pause_key,
            ),
        ] {
            label(dc, [22, y, 118, 38], 15, title, false);
            let key = key_name(code).unwrap_or_default();
            label(
                dc,
                [150, y, 95, 38],
                16,
                if app.binding == Some(action) {
                    "키 입력…"
                } else {
                    &key
                },
                false,
            );
        }
        let hint = if app.save_failed {
            "설정 저장 실패"
        } else if app.binding.is_some() && app.conflict {
            "이미 사용 중인 키입니다"
        } else if app.binding.is_some() {
            "영문 · 숫자 · F1–F12 · Space / Esc 취소"
        } else {
            "다른 창에서도 작동합니다"
        };
        label(dc, [14, 395, W - 28, 26], 12, hint, false);
    }
    GdiFlush();
    let mask: Vec<u8> = pixels.iter().map(|p| *p as u8).collect();
    let invalid = editing && parse_ms(value).is_none();
    let progress = left * (W - 40) as u64 / period;
    for y in 0..height {
        for x in 0..W {
            let i = (y * W + x) as usize;
            let a = mask[i] as u32;
            if y < BAR {
                // Soft outline keeps the numerals legible over bright backgrounds.
                let mut shadow = 0;
                if (2..W - 2).contains(&x) && y >= 4 {
                    for dy in [0, 1, 3, 4] {
                        for dx in [-2, 0, 2] {
                            shadow += mask[(i as i32 - dy * W + dx) as usize] as u32;
                        }
                    }
                }
                pixels[i] = over((shadow / 17) << 24, numeral_color, a);
            } else if y >= H {
                pixels[i] = panel_pixel(app, x, y, a);
            } else {
                let dx = x - x.clamp(21, W - 22);
                let dy = y - y.clamp(BAR + 9, BAR + 25);
                let mut bg = if dx * dx + dy * dy <= 81 {
                    over(0, 0x101820, 185)
                } else {
                    0
                };
                if (BAR + 32..BAR + 34).contains(&y) && (20..W - 20).contains(&x) {
                    bg = over(
                        bg,
                        GREEN,
                        if editing || x - 20 < progress as i32 {
                            235
                        } else {
                            45
                        },
                    );
                }
                let color = if editing && invalid {
                    0xff998a
                } else if x < 52 || (editing && x < W - 52) || (app.panel && x >= W - 52) {
                    GREEN
                } else {
                    WHITE
                };
                pixels[i] = over(bg, color, a);
            }
        }
    }
    let blend = BLENDFUNCTION {
        BlendOp: AC_SRC_OVER as u8,
        BlendFlags: 0,
        SourceConstantAlpha: ((255 * (100 - app.settings.transparency as u32) + 50) / 100) as u8,
        AlphaFormat: AC_SRC_ALPHA as u8,
    };
    UpdateLayeredWindow(
        hwnd,
        null_mut(),
        null(),
        &SIZE { cx: W, cy: height },
        dc,
        &POINT::default(),
        0,
        &blend,
        ULW_ALPHA,
    );
    SelectObject(dc, old);
    DeleteObject(bitmap);
    DeleteDC(dc);
}

fn panel_pixel(app: &App, x: i32, y: i32, a: u32) -> u32 {
    let inside = |l: i32, t: i32, r: i32, b: i32, radius: i32| {
        let dx = x - x.clamp(l + radius, r - radius);
        let dy = y - y.clamp(t + radius, b - radius);
        dx * dx + dy * dy <= radius * radius
    };
    if !inside(12, 122, W - 13, 429, 13) {
        return 0;
    }
    let mut bg = over(0, 0x101820, 244);
    let slider = if y < 212 {
        Slider::Volume
    } else {
        Slider::Transparency
    };
    let (center, value, max) = slider.range(&app.settings);
    let knob = 30 + (212 * value + max / 2) / max;
    if (y - center).abs() <= 2 && (30..=242).contains(&x) {
        bg = over(bg, if x <= knob { GREEN } else { 0x48545d }, 255);
    }
    if (x - knob).pow(2) + (y - center).pow(2) <= 49 {
        bg = over(bg, WHITE, 255);
    }
    if inside(198, 272, 242, 296, 12) {
        let on = app.settings.tenths;
        let center = if on { 230 } else { 210 };
        bg = over(bg, if on { GREEN } else { 0x48545d }, 255);
        if (x - center).pow(2) + (y - 284).pow(2) <= 81 {
            bg = over(bg, if on { 0x101820 } else { WHITE }, 255);
        }
    }
    let active = app.binding
        == Some(if y < 351 {
            Shortcut::Restart
        } else {
            Shortcut::Pause
        });
    if inside(150, 311, 245, 345, 8) || inside(150, 355, 245, 389, 8) {
        bg = over(bg, GREEN, if active { 240 } else { 36 });
    }
    let color = if y > 394 {
        if app.save_failed || (app.binding.is_some() && app.conflict) {
            0xff998a
        } else {
            0xb6c5ce
        }
    } else if y > 308 && x > 148 && active {
        0x101820
    } else if (y < 167 && x < 48) || x > 185 || (y > 308 && x > 148) {
        GREEN
    } else {
        WHITE
    };
    over(bg, color, a)
}
