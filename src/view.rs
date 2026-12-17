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
    let face = if symbol {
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

pub unsafe fn draw(hwnd: HWND, app: &App) {
    let dc = CreateCompatibleDC(null_mut());
    if dc.is_null() {
        return;
    }
    let mut info = BITMAPINFO::default();
    info.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as _;
    info.bmiHeader.biWidth = W;
    info.bmiHeader.biHeight = -H;
    info.bmiHeader.biPlanes = 1;
    info.bmiHeader.biBitCount = 32;
    let mut ptr = null_mut();
    let bitmap = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut ptr, null_mut(), 0);
    if bitmap.is_null() {
        DeleteDC(dc);
        return;
    }
    let old = SelectObject(dc, bitmap);
    let pixels = std::slice::from_raw_parts_mut(ptr.cast::<u32>(), (W * H) as usize);
    pixels.fill(0);
    SetBkMode(dc, TRANSPARENT as _);
    SetTextColor(dc, WHITE);
    let left = app.timer.display_remaining(Instant::now());
    let period = app.timer.period;
    let digits = if period.is_multiple_of(10) { 2 } else { 3 };
    let remaining = format!(
        "{}.{:0digits$}",
        left / 1000,
        if digits == 2 {
            left % 1000 / 10
        } else {
            left % 1000
        }
    );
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
        [48, BAR, W - 96, 34],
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
        [W - 52, BAR, 36, 34],
        20,
        if editing { "×" } else { "↺" },
        true,
    );
    GdiFlush();
    let mask: Vec<u8> = pixels.iter().map(|p| *p as u8).collect();
    let invalid = editing && parse_ms(value).is_none();
    let progress = left * (W - 40) as u64 / period;
    for y in 0..H {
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
                pixels[i] = over((shadow / 17) << 24, GREEN, a);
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
                } else if x < 52 || (editing && x < W - 52) {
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
        SourceConstantAlpha: 255,
        AlphaFormat: AC_SRC_ALPHA as u8,
    };
    UpdateLayeredWindow(
        hwnd,
        null_mut(),
        null(),
        &SIZE { cx: W, cy: H },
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
