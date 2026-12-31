//! Hunter mode: a small target on top of everything. Hold it, drag it over a window, let go.
//!
//! It only looks at windows and says which program one belongs to. What happens then is decided in NEVO's window.

use std::cell::RefCell;
use std::path::Path;

use serde_json::json;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, PCWSTR, w};

use crate::win;

const SIZES: [(&str, i32); 3] = [("small", 64), ("medium", 88), ("large", 120)];
const CARAMEL: COLORREF = COLORREF(0x001C4D8A); // blue, green, red

#[derive(Default)]
struct State {
    size: usize,
    aiming: bool,
    over: Option<Caught>,
    frame: HWND,
    label: HWND,
}

#[derive(Clone, PartialEq, Debug)]
struct Caught { window: isize, pid: u32, exe: String, title: String, name: String }

thread_local!(static STATE: RefCell<State> = RefCell::new(State::default()));

fn say(value: serde_json::Value) {
    use std::io::Write;
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{value}");
    let _ = out.flush();
}

pub fn run(size: &str) -> windows::core::Result<()> {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let instance = HINSTANCE(GetModuleHandleW(None)?.0);
        let class = |name: PCWSTR, proc: WNDPROC, brush: HBRUSH, cursor: PCWSTR| {
            let c = WNDCLASSW { lpfnWndProc: proc, hInstance: instance, lpszClassName: name, hbrBackground: brush, hCursor: LoadCursorW(None, cursor).unwrap_or_default(), ..Default::default() };
            RegisterClassW(&c)
        };
        class(w!("NevoHunter"), Some(target_proc), HBRUSH::default(), IDC_HAND);
        class(w!("NevoHunterFrame"), Some(plain_proc), CreateSolidBrush(CARAMEL), IDC_ARROW);
        class(w!("NevoHunterLabel"), Some(plain_proc), HBRUSH::default(), IDC_ARROW);
        let helper = WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT | WS_EX_LAYERED;
        let frame = CreateWindowExW(helper, w!("NevoHunterFrame"), w!(""), WS_POPUP, 0, 0, 0, 0, None, None, Some(instance), None)?;
        SetLayeredWindowAttributes(frame, COLORREF(0), 235, LWA_ALPHA)?;
        let label = CreateWindowExW(helper, w!("NevoHunterLabel"), w!(""), WS_POPUP, 0, 0, 0, 0, None, None, Some(instance), None)?;
        let size = SIZES.iter().position(|(n, _)| *n == size).unwrap_or(1);
        STATE.with_borrow_mut(|s| *s = State { size, frame, label, ..Default::default() });
        let target = CreateWindowExW(WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_LAYERED, w!("NevoHunter"), w!("NEVO Hunter"), WS_POPUP, 0, 0, 0, 0, None, None, Some(instance), None)?;
        place(target);
        let _ = ShowWindow(target, SW_SHOW);
        // Without NEVO there is nobody to tell, so the target goes away when NEVO does.
        let id = target.0 as isize;
        std::thread::spawn(move || {
            let _ = std::io::copy(&mut std::io::stdin(), &mut std::io::sink());
            let _ = PostMessageW(Some(HWND(id as _)), WM_CLOSE, WPARAM(0), LPARAM(0));
        });
        say(json!({ "event": "ready", "window": id }));
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&m);
            DispatchMessageW(&m);
        }
    }
    Ok(())
}

/// Top right corner of the main screen, without covering the taskbar.
fn place(h: HWND) {
    unsafe {
        let mut area = RECT::default();
        let _ = SystemParametersInfoW(SPI_GETWORKAREA, 0, Some(&mut area as *mut _ as _), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0));
        let side = SIZES[STATE.with_borrow(|s| s.size)].1 * GetDpiForSystem() as i32 / 96;
        let gap = 24 * GetDpiForSystem() as i32 / 96;
        draw(h, area.right - side - gap, area.top + gap, side);
    }
}

/// Paints a cream coin with a caramel ring and a cross. Every pixel is worked out, so the edge is smooth.
fn draw(h: HWND, x: i32, y: i32, side: i32) {
    let aiming = STATE.with_borrow(|s| s.aiming);
    let r = side as f32 / 2.0;
    paint(h, x, y, side, side, |px| {
        for (i, p) in px.chunks_exact_mut(4).enumerate() {
            let (dx, dy) = ((i as i32 % side) as f32 + 0.5 - r, (i as i32 / side) as f32 + 0.5 - r);
            let d = (dx * dx + dy * dy).sqrt();
            let band = |from: f32, to: f32| ((d - from * r + 0.5).clamp(0.0, 1.0)).min((to * r - d + 0.5).clamp(0.0, 1.0));
            let coin = (0.96 * r - d + 0.5).clamp(0.0, 1.0);
            let arm = |a: f32, b: f32| if (0.24 * r..0.86 * r).contains(&b.abs()) { (0.035 * r + 0.8 - a.abs()).clamp(0.0, 1.0) } else { 0.0 };
            let ink = band(0.86, 0.96).max(band(0.44, 0.52)).max(arm(dx, dy)).max(arm(dy, dx)).max((0.12 * r - d + 0.5).clamp(0.0, 1.0));
            // While aiming the coin stays behind nearly empty, because the target is at the mouse now.
            let alpha = coin * if aiming { 0.35 } else { 1.0 };
            for (c, (paper, dark)) in [(0xE6u32, 0x1Cu32), (0xF4, 0x4D), (0xFF, 0x8A)].into_iter().enumerate() {
                p[c] = ((paper as f32 * (1.0 - ink) + dark as f32 * ink) * alpha) as u8;
            }
            // A window only gets clicks where it isn't fully see-through.
            p[3] = (255.0 * alpha) as u8;
        }
    });
}

fn paint(h: HWND, x: i32, y: i32, w: i32, hgt: i32, fill: impl FnOnce(&mut [u8])) {
    unsafe {
        let screen = GetDC(None);
        let dc = CreateCompatibleDC(Some(screen));
        let info = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -hgt, biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
        let mut bits = std::ptr::null_mut();
        if let Ok(bmp) = CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0) {
            let old = SelectObject(dc, bmp.into());
            fill(std::slice::from_raw_parts_mut(bits as *mut u8, (w * hgt * 4) as usize));
            let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8, ..Default::default() };
            let _ = UpdateLayeredWindow(h, Some(screen), Some(&POINT { x, y }), Some(&SIZE { cx: w, cy: hgt }), Some(dc), Some(&POINT::default()), COLORREF(0), Some(&blend), ULW_ALPHA);
            SelectObject(dc, old);
            let _ = DeleteObject(bmp.into());
        }
        let _ = DeleteDC(dc);
        ReleaseDC(None, screen);
    }
}

unsafe extern "system" fn plain_proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe { DefWindowProcW(h, m, wp, lp) }
}

unsafe extern "system" fn target_proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        let mouse = || {
            let mut p = POINT { x: (lp.0 & 0xFFFF) as i16 as i32, y: ((lp.0 >> 16) & 0xFFFF) as i16 as i32 };
            let _ = ClientToScreen(h, &mut p);
            p
        };
        match m {
            WM_LBUTTONDOWN => {
                SetCapture(h);
                STATE.with_borrow_mut(|s| s.aiming = true);
                redraw(h);
                SetCursor(LoadCursorW(None, IDC_CROSS).ok());
            }
            WM_MOUSEMOVE if STATE.with_borrow(|s| s.aiming) => aim(mouse()),
            WM_LBUTTONUP if STATE.with_borrow(|s| s.aiming) => {
                aim(mouse());
                // Taken before letting go: ReleaseCapture sends WM_CAPTURECHANGED at once, and that clears it.
                let caught = STATE.with_borrow_mut(|s| { s.aiming = false; s.over.take() });
                let _ = ReleaseCapture();
                hide_helpers();
                redraw(h);
                if let Some(c) = caught {
                    say(json!({ "event": "caught", "pid": c.pid, "exe": c.exe, "title": c.title, "name": c.name }));
                    let _ = DestroyWindow(h);
                }
            }
            WM_CAPTURECHANGED => {
                STATE.with_borrow_mut(|s| { s.aiming = false; s.over = None });
                hide_helpers();
            }
            WM_RBUTTONUP => menu(h, mouse()),
            WM_KEYDOWN if wp.0 == VK_ESCAPE.0 as usize => back(h),
            WM_CLOSE => back(h),
            WM_DESTROY => PostQuitMessage(0),
            _ => return DefWindowProcW(h, m, wp, lp),
        }
        LRESULT(0)
    }
}

fn back(h: HWND) {
    say(json!({ "event": "back" }));
    unsafe { let _ = DestroyWindow(h); }
}

fn redraw(h: HWND) {
    let mut r = RECT::default();
    unsafe { let _ = GetWindowRect(h, &mut r); }
    draw(h, r.left, r.top, r.right - r.left);
}

fn menu(h: HWND, at: POINT) {
    unsafe {
        let Ok(menu) = CreatePopupMenu() else { return };
        let now = STATE.with_borrow(|s| s.size);
        for (i, name) in [w!("Small"), w!("Medium"), w!("Large")].into_iter().enumerate() {
            let _ = AppendMenuW(menu, if i == now { MF_STRING | MF_CHECKED } else { MF_STRING }, i + 1, name);
        }
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
        let _ = AppendMenuW(menu, MF_STRING, 9, w!("Back to NEVO"));
        let _ = SetForegroundWindow(h);
        let picked = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_RIGHTBUTTON, at.x, at.y, None, h, None).0;
        let _ = DestroyMenu(menu);
        match picked {
            1..=3 => {
                STATE.with_borrow_mut(|s| s.size = picked as usize - 1);
                place(h);
                say(json!({ "event": "size", "size": SIZES[picked as usize - 1].0 }));
            }
            9 => back(h),
            _ => {}
        }
    }
}

fn hide_helpers() {
    let (f, l) = STATE.with_borrow(|s| (s.frame, s.label));
    unsafe {
        let _ = ShowWindow(f, SW_HIDE);
        let _ = ShowWindow(l, SW_HIDE);
    }
}

fn aim(at: POINT) {
    let found = window_at(at);
    let changed = STATE.with_borrow_mut(|s| { let c = s.over != found; s.over = found.clone(); c });
    if changed {
        match &found { Some(c) => show_frame(HWND(c.window as _)), None => hide_helpers() }
    }
    if let Some(c) = found { show_label(at, &c.name) }
}

/// The topmost window at this point that a person can see. NEVO's own helpers are skipped.
fn window_at(at: POINT) -> Option<Caught> {
    struct Look { at: POINT, found: Option<HWND> }
    unsafe extern "system" fn each(h: HWND, p: LPARAM) -> BOOL {
        unsafe {
            let look = &mut *(p.0 as *mut Look);
            let (mut pid, mut cloaked) = (0u32, 0u32);
            GetWindowThreadProcessId(h, Some(&mut pid));
            let _ = DwmGetWindowAttribute(h, DWMWA_CLOAKED, &mut cloaked as *mut _ as _, 4);
            let see_through = GetWindowLongW(h, GWL_EXSTYLE) as u32 & WS_EX_TRANSPARENT.0 != 0;
            if pid != std::process::id() && IsWindowVisible(h).as_bool() && !IsIconic(h).as_bool() && cloaked == 0 && !see_through && PtInRect(&bounds(h), look.at).as_bool() {
                look.found = Some(h);
                return false.into();
            }
            true.into()
        }
    }
    let mut look = Look { at, found: None };
    unsafe {
        let _ = EnumWindows(Some(each), LPARAM(&mut look as *mut _ as isize));
        let h = look.found?;
        let mut class = [0u16; 64];
        GetClassNameW(h, &mut class);
        // The desktop and the taskbar aren't programs someone wants to remove.
        if ["Progman", "WorkerW", "Shell_TrayWnd", "Shell_SecondaryTrayWnd"].contains(&win::from_wide(&class).as_str()) {
            return None;
        }
        let pid = real_owner(h);
        let exe = win::exe_of(pid)?;
        let mut title = [0u16; 256];
        GetWindowTextW(h, &mut title);
        let title = win::from_wide(&title);
        let name = win::file_detail(&exe, "ProductName").or_else(|| win::file_detail(&exe, "FileDescription")).unwrap_or_else(|| exe.file_stem().map_or(title.clone(), |s| s.to_string_lossy().to_string()));
        Some(Caught { window: h.0 as isize, pid, exe: exe.display().to_string(), title, name })
    }
}

/// Windows draws the frame of Store apps itself. The app is a window inside it.
fn real_owner(h: HWND) -> u32 {
    unsafe extern "system" fn inner(h: HWND, p: LPARAM) -> BOOL {
        unsafe {
            let pair = &mut *(p.0 as *mut (u32, u32));
            let mut pid = 0;
            GetWindowThreadProcessId(h, Some(&mut pid));
            if pid != pair.0 { pair.1 = pid; return false.into() }
            true.into()
        }
    }
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) };
    let is_frame = win::exe_of(pid).is_some_and(|e| e.file_name() == Path::new("ApplicationFrameHost.exe").file_name());
    if is_frame {
        let mut pair = (pid, pid);
        unsafe { let _ = EnumChildWindows(Some(h), Some(inner), LPARAM(&mut pair as *mut _ as isize)); }
        return pair.1;
    }
    pid
}

/// The visible part of a window. Windows 11 adds an invisible border around it.
fn bounds(h: HWND) -> RECT {
    let mut r = RECT::default();
    unsafe {
        if DwmGetWindowAttribute(h, DWMWA_EXTENDED_FRAME_BOUNDS, &mut r as *mut _ as _, size_of::<RECT>() as u32).is_err() || r.right <= r.left {
            let _ = GetWindowRect(h, &mut r);
        }
    }
    r
}

fn show_frame(h: HWND) {
    let (r, frame) = (bounds(h), STATE.with_borrow(|s| s.frame));
    let (w, t) = (r.right - r.left, r.bottom - r.top);
    unsafe {
        let outer = CreateRoundRectRgn(0, 0, w + 1, t + 1, 16, 16);
        let inner = CreateRoundRectRgn(5, 5, w - 4, t - 4, 12, 12);
        CombineRgn(Some(outer), Some(outer), Some(inner), RGN_DIFF);
        SetWindowRgn(frame, Some(outer), true); // the window owns this region now
        let _ = DeleteObject(inner.into());
        let _ = SetWindowPos(frame, Some(HWND_TOPMOST), r.left, r.top, w, t, SWP_NOACTIVATE | SWP_SHOWWINDOW);
    }
}

fn show_label(at: POINT, name: &str) {
    let label = STATE.with_borrow(|s| s.label);
    unsafe {
        let scale = GetDpiForSystem() as i32;
        let font = CreateFontW(-15 * scale / 96, 0, 0, 0, 600, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, ANTIALIASED_QUALITY, 0, w!("Segoe UI"));
        let mut text: Vec<u16> = name.encode_utf16().take(60).collect();
        let screen = GetDC(None);
        let old = SelectObject(screen, font.into());
        let mut size = SIZE::default();
        let _ = GetTextExtentPoint32W(screen, &text, &mut size);
        SelectObject(screen, old);
        ReleaseDC(None, screen);
        let pad = 12 * scale / 96;
        let (w, h) = (size.cx + 2 * pad, size.cy + pad);
        // Text goes through its own picture first: Windows' text drawing knows nothing about see-through pixels.
        let dc = CreateCompatibleDC(None);
        let info = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
        let mut bits = std::ptr::null_mut();
        if let Ok(bmp) = CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0) {
            let (old_bmp, old_font) = (SelectObject(dc, bmp.into()), SelectObject(dc, font.into()));
            SetTextColor(dc, COLORREF(0x00FFFFFF));
            SetBkMode(dc, TRANSPARENT);
            let mut r = RECT { left: 0, top: 0, right: w, bottom: h };
            DrawTextW(dc, &mut text, &mut r, DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX);
            let _ = GdiFlush();
            let ink = std::slice::from_raw_parts(bits as *const u8, (w * h * 4) as usize).to_vec();
            paint(label, at.x + 20, at.y + 22, w, h, |px| {
                let round = h as f32 / 2.6;
                for (i, (p, t)) in px.chunks_exact_mut(4).zip(ink.chunks_exact(4)).enumerate() {
                    let (x, y) = ((i as i32 % w) as f32 + 0.5, (i as i32 / w) as f32 + 0.5);
                    let (qx, qy) = ((round - x).max(x - (w as f32 - round)).max(0.0), (round - y).max(y - (h as f32 - round)).max(0.0));
                    let a = (round - (qx * qx + qy * qy).sqrt() + 0.5).clamp(0.0, 1.0);
                    for (c, dark) in [0x1Au32, 0x26, 0x3A].into_iter().enumerate() {
                        p[c] = ((dark as f32 + (255.0 - dark as f32) * t[c] as f32 / 255.0) * a) as u8;
                    }
                    p[3] = (255.0 * a) as u8;
                }
            });
            SelectObject(dc, old_bmp);
            SelectObject(dc, old_font);
            let _ = DeleteObject(bmp.into());
        }
        let _ = DeleteDC(dc);
        let _ = DeleteObject(font.into());
        let _ = SetWindowPos(label, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW);
    }
}
