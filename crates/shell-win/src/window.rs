//! The floating iPhone windows: one borderless layered window (`UpdateLayeredWindow`,
//! per-pixel alpha) per preview session, showing the device frame, always on top by default,
//! dragged by its bezel, with a toolbar that appears on hover (ARCHITECTURE §4.9, ADR-0012,
//! ADR-0027).
//!
//! The UI thread never renders a preview: the engine thread publishes frames (see `app.rs`);
//! a window composes the toolbar over its newest frame and pushes the pixels. A message-only
//! controller window creates and closes the device windows when the engine's sessions change.
//! Idle = blocked in `GetMessageW`; the only timer is the one that takes a short message
//! ("Screenshot copied") away, once.
//!
//! Input: click = tap, holding the button still for half a second = long press, drag on the
//! screen = a touch (drag gestures, else scroll), wheel = scroll (Ctrl+wheel = zoom),
//! characters and IME results (`WM_CHAR`) = typing into the focused field, Return / Escape /
//! Backspace / Delete / arrows / Home / End = keys (Escape goes back without a focused field),
//! Ctrl+V pastes text, Ctrl+C copies a screenshot, Ctrl+D toggles dark mode, Ctrl+R resets the
//! state, Ctrl+T toggles always-on-top, Ctrl+N opens the preview in a new window, Ctrl+W closes
//! the window, Ctrl+plus / minus / 0 zoom; a file dropped on a window opens it there; right
//! click opens the menu. Every input goes to the window's own session.
//!
//! Over the device, `hud.rs` draws the name of the button under the mouse and a disc under the
//! cursor while the button is held on the screen. A window that lands on another monitor is
//! zoomed out if it does not fit there, and back when it returns to a larger one.

use std::cell::RefCell;
use std::sync::Arc;
use std::sync::atomic::Ordering;

use swiftpeek_engine::{Engine, Input, SessionId};
use swiftpeek_layout::Point;
use swiftpeek_protocol::{Appearance, Command, KeyName, Orientation, PreviewSel, Request};
use swiftpeek_render::{Color, DisplayList, Item, Paint, PathEl, Rect, Shape, Size};
use swiftpeek_runtime::{DynamicTypeSize, Scheme};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    AC_SRC_ALPHA, AC_SRC_OVER, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION,
    CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDC,
    GetMonitorInfoW, HBITMAP, HDC, HGDIOBJ, MONITOR_DEFAULTTONEAREST, MONITOR_DEFAULTTOPRIMARY,
    MONITORINFO, MonitorFromPoint, MonitorFromWindow, ReleaseDC, ScreenToClient, SelectObject,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForMonitor, GetDpiForSystem, GetDpiForWindow,
    MDT_EFFECTIVE_DPI, SetProcessDpiAwarenessContext,
};
use windows_sys::Win32::UI::Input::Ime::{
    CANDIDATEFORM, CFS_EXCLUDE, CFS_POINT, COMPOSITIONFORM, ImmGetContext, ImmReleaseContext,
    ImmSetCandidateWindow, ImmSetCompositionWindow,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, MAPVK_VK_TO_CHAR, MapVirtualKeyW, ReleaseCapture, SetCapture, TME_LEAVE,
    TME_NONCLIENT, TRACKMOUSEEVENT, TrackMouseEvent, VK_BACK, VK_CONTROL, VK_DELETE, VK_END,
    VK_ESCAPE, VK_HOME, VK_LEFT, VK_RETURN, VK_RIGHT,
};
use windows_sys::Win32::UI::Shell::{DragAcceptFiles, DragFinish, DragQueryFileW, HDROP};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu, DestroyWindow,
    DispatchMessageW, GetCursorPos, GetMessageW, GetWindowRect, HTCAPTION, HTCLIENT,
    HWND_NOTOPMOST, HWND_TOPMOST, IDC_ARROW, KillTimer, LoadCursorW, MF_CHECKED, MF_POPUP,
    MF_SEPARATOR, MF_STRING, MSG, PostQuitMessage, RegisterClassExW, SPI_GETWORKAREA,
    SW_SHOWNORMAL, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SetForegroundWindow,
    SetTimer, SetWindowPos, SetWindowTextW, ShowWindow, SystemParametersInfoW, TPM_RETURNCMD,
    TPM_RIGHTBUTTON, TrackPopupMenu, TranslateMessage, ULW_ALPHA, UPDATELAYEREDWINDOWINFO,
    UpdateLayeredWindowIndirect, WM_CAPTURECHANGED, WM_CHAR, WM_CONTEXTMENU, WM_DESTROY,
    WM_DISPLAYCHANGE, WM_DPICHANGED, WM_DROPFILES, WM_ENTERSIZEMOVE, WM_EXITSIZEMOVE,
    WM_IME_STARTCOMPOSITION, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEHWHEEL,
    WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_MOVE, WM_NCHITTEST, WM_NCLBUTTONDBLCLK, WM_NCMOUSELEAVE,
    WM_NCMOUSEMOVE, WM_TIMER, WNDCLASSEXW, WS_EX_LAYERED, WS_EX_TOPMOST, WS_POPUP,
};

use crate::app::{
    App, WM_APP_FRAME, WM_APP_QUIT, WM_APP_SHOW, WM_APP_SHOW_ALL, WM_APP_SYNC, WinShared,
    WindowFrame, absolute, dropped_file, open_request,
};
use crate::clipboard;
use crate::hud::{self, Area, Canvas, Label, Sprite};
use crate::sys::wide;

/// `WM_MOUSELEAVE` (declared with the common controls in `windows-sys`).
const WM_MOUSELEAVE: u32 = 0x02A3;

/// Height of the toolbar strip above the device, in points.
pub(crate) const TOOLBAR: f32 = 48.0;
/// Size of a toolbar button, in points.
const BUTTON: f32 = 32.0;
/// Pixels a press may move and still be a tap.
const TAP_SLOP: i32 = 4;
/// Holding the left button this long without moving is a long press (UIKit's default).
const LONG_PRESS_S: f64 = 0.5;
/// Points scrolled per wheel notch.
const WHEEL_STEP: f32 = 48.0;
/// Zoom limits and step.
const ZOOM_MIN: f32 = 0.35;
const ZOOM_MAX: f32 = 2.0;
const ZOOM_STEP: f32 = 1.12;
/// Top of the labels under the toolbar, in points.
const LABEL_TOP: f32 = 48.0;
/// The timer that takes a message away, and how long the message stays.
const MESSAGE_TIMER: usize = 1;
const MESSAGE_MS: u32 = 1600;

/// A toolbar button.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tool {
    Previews,
    Device,
    Appearance,
    Reset,
    Pin,
    Copy,
    Hig,
    ZoomOut,
    ZoomIn,
    Close,
}

const TOOLS: [Tool; 10] = [
    Tool::Previews,
    Tool::Device,
    Tool::Appearance,
    Tool::Reset,
    Tool::Pin,
    Tool::Copy,
    Tool::Hig,
    Tool::ZoomOut,
    Tool::ZoomIn,
    Tool::Close,
];

impl Tool {
    /// What the button does now, shown when the mouse is on it.
    fn label(self, scheme: Scheme, topmost: bool, hig: bool) -> Label {
        let (text, shortcut) = match self {
            Self::Previews => ("Choose a preview", ""),
            Self::Device => ("Choose a device", ""),
            Self::Appearance if scheme == Scheme::Dark => ("Light appearance", "Ctrl+D"),
            Self::Appearance => ("Dark appearance", "Ctrl+D"),
            Self::Reset => ("Reset state", "Ctrl+R"),
            Self::Pin if topmost => ("Stop keeping on top", "Ctrl+T"),
            Self::Pin => ("Keep on top", "Ctrl+T"),
            Self::Copy => ("Copy screenshot", "Ctrl+C"),
            Self::Hig if hig => ("Hide design checks", "Ctrl+H"),
            Self::Hig => ("Show design checks (HIG)", "Ctrl+H"),
            Self::ZoomOut => ("Zoom out", "Ctrl+\u{2212}"),
            Self::ZoomIn => ("Zoom in", "Ctrl++"),
            Self::Close => ("Close window", "Ctrl+W"),
        };
        Label {
            icon: None,
            text,
            shortcut,
        }
    }
}

/// The message after a copy: done, or why not.
pub(crate) fn copy_message(had_preview: bool, copied: bool) -> Label {
    Label {
        icon: copied.then_some("checkmark.circle.fill"),
        text: match (copied, had_preview) {
            (true, _) => "Screenshot copied",
            (false, true) => "The clipboard is busy, try again",
            (false, false) => "Nothing to copy yet",
        },
        shortcut: "",
    }
}

/// Menu command ids.
pub(crate) mod cmd {
    pub(crate) const PREVIEW: usize = 1000;
    pub(crate) const DEVICE: usize = 1100;
    pub(crate) const DARK: usize = 1200;
    pub(crate) const RESET: usize = 1201;
    pub(crate) const TOPMOST: usize = 1202;
    pub(crate) const COPY: usize = 1203;
    pub(crate) const ZOOM_IN: usize = 1204;
    pub(crate) const ZOOM_OUT: usize = 1205;
    pub(crate) const ZOOM_RESET: usize = 1206;
    pub(crate) const CLOSE: usize = 1207;
    pub(crate) const HIG: usize = 1208;
    pub(crate) const ROTATE: usize = 1209;
    pub(crate) const RTL: usize = 1210;
    pub(crate) const INSPECTOR: usize = 1211;
    pub(crate) const THEME: usize = 1212;
    pub(crate) const NEW_WINDOW: usize = 1213;
    pub(crate) const QUIT: usize = 1214;
    /// Dynamic Type sizes, `TEXT_SIZE + index` in `DynamicTypeSize::ALL`.
    pub(crate) const TEXT_SIZE: usize = 1300;
    /// Locales, `LOCALE + index` in `swiftpeek_runtime::locale::ALL`.
    pub(crate) const LOCALE: usize = 1400;
}

/// Which menu to open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MenuKind {
    All,
    Previews,
    Devices,
}

/// Work done after the UI state is released (these calls can re-enter the window
/// procedure).
enum After {
    Menu(MenuKind, i32, i32),
    Destroy,
    Show,
    Topmost(bool),
    Move(i32, i32),
}

/// The memory DC and 32-bit DIB the layered window is updated from.
///
/// It lives for one update: Windows keeps its own copy of the window's pixels and the last frame
/// is in `Ui::frame`, so a third copy, kept between updates, would only cost memory. The pages of
/// a new DIB are given when they are written: an update of a small area costs that area.
struct Dib {
    dc: HDC,
    bitmap: HBITMAP,
    old: HGDIOBJ,
    bits: *mut u8,
    width: u32,
    height: u32,
}

impl Drop for Dib {
    fn drop(&mut self) {
        // SAFETY: `dc` and `bitmap` were created together by `Dib::new` and are released
        // once, the original object selected back first.
        unsafe {
            SelectObject(self.dc, self.old);
            DeleteObject(self.bitmap);
            DeleteDC(self.dc);
        }
    }
}

impl Dib {
    fn new(width: u32, height: u32) -> Option<Self> {
        // SAFETY: a screen DC is borrowed to create a compatible memory DC, then released.
        let screen = unsafe { GetDC(std::ptr::null_mut()) };
        // SAFETY: `screen` is a valid DC (or null, which `CreateCompatibleDC` accepts).
        let dc = unsafe { CreateCompatibleDC(screen) };
        // SAFETY: releases the DC obtained above.
        unsafe { ReleaseDC(std::ptr::null_mut(), screen) };
        if dc.is_null() {
            return None;
        }
        // SAFETY: zeroed BITMAPINFO is a valid starting point; the header is filled below.
        let mut bmi: BITMAPINFO = unsafe { std::mem::zeroed() };
        bmi.bmiHeader = BITMAPINFOHEADER {
            biSize: u32::try_from(size_of::<BITMAPINFOHEADER>()).unwrap_or(40),
            biWidth: i32::try_from(width).unwrap_or(1),
            biHeight: -i32::try_from(height).unwrap_or(1), // top-down
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            ..bmi.bmiHeader
        };
        let mut bits: *mut core::ffi::c_void = std::ptr::null_mut();
        // SAFETY: `bmi` describes a 32-bit top-down DIB; `bits` receives its memory.
        let bitmap = unsafe {
            CreateDIBSection(
                dc,
                &raw const bmi,
                DIB_RGB_COLORS,
                &raw mut bits,
                std::ptr::null_mut(),
                0,
            )
        };
        if bitmap.is_null() || bits.is_null() {
            // SAFETY: `dc` was created above and is not used elsewhere.
            unsafe { DeleteDC(dc) };
            return None;
        }
        // SAFETY: selects the new bitmap into our own memory DC.
        let old = unsafe { SelectObject(dc, bitmap) };
        Some(Self {
            dc,
            bitmap,
            old,
            bits: bits.cast(),
            width,
            height,
        })
    }

    /// The pixels (BGRA, premultiplied, top-down).
    fn pixels(&mut self) -> &mut [u8] {
        let len = self.width as usize * self.height as usize * 4;
        // SAFETY: the DIB section owns `width × height × 4` bytes at `bits` for its lifetime,
        // and `&mut self` makes this the only view of them.
        unsafe { std::slice::from_raw_parts_mut(self.bits, len) }
    }
}

/// A window's state (UI thread only).
struct Ui {
    hwnd: HWND,
    app: Arc<App>,
    /// What the window shares with the engine hook (its session, frame slot, scale…).
    win: Arc<WinShared>,
    /// The person closed it (its session is closed too; the last one quits the app).
    closed_by_user: bool,
    dpi: u32,
    zoom: f32,
    /// The zoom the person chose (or the window opened with): `zoom` is smaller on a monitor
    /// where that one does not fit.
    wanted_zoom: f32,
    /// The work area the zoom was last fitted to.
    work: Option<RECT>,
    /// The person is dragging the window: it is fitted to its monitor when they let go.
    moving: bool,
    topmost: bool,
    hidden: bool,
    frame: Option<WindowFrame>,
    hover: bool,
    hot: Option<Tool>,
    tracking: bool,
    /// Left button: press position (px) and whether it became a drag.
    down: Option<(i32, i32)>,
    /// When the left button went down (a long press is measured here, in the shell: the
    /// engine gets the duration and stays deterministic).
    down_at: Option<std::time::Instant>,
    dragging: bool,
    last: (i32, i32),
    /// Where the button is held on the screen (window px), and the disc drawn there with the
    /// scale it was made for.
    touch: Option<(i32, i32)>,
    disc: Option<(f32, swiftpeek_render::Frame)>,
    /// A short message under the toolbar.
    message: Option<Label>,
    /// The last screen point of the current drag (where the touch ends).
    touch_last: Option<Point>,
    surrogate: Option<u16>,
    /// The window size last pushed (px).
    size: (u32, u32),
    shown: bool,
}

/// The controller's state (UI thread only).
struct Controller {
    app: Arc<App>,
    hidden: bool,
    /// Sessions whose window the person closed, until the engine has closed them too.
    closing: Vec<SessionId>,
    /// Placement of the first window (computed before the engine started).
    first: Option<Placement>,
}

thread_local! {
    static UI: RefCell<Vec<Ui>> = const { RefCell::new(Vec::new()) };
    static CONTROLLER: RefCell<Option<Controller>> = const { RefCell::new(None) };
}

/// Class names of the device windows and of the controller.
const WINDOW_CLASS: &str = "SwiftPeekWindow";
const CONTROLLER_CLASS: &str = "SwiftPeekController";

/// Makes the process per-monitor DPI aware (before any window exists).
pub(crate) fn init_dpi() {
    // SAFETY: a process-wide setting; failure (already set) is harmless.
    unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
}

fn work_area() -> RECT {
    let mut r = RECT {
        left: 0,
        top: 0,
        right: 1280,
        bottom: 800,
    };
    // SAFETY: SPI_GETWORKAREA writes a RECT to the given pointer.
    unsafe { SystemParametersInfoW(SPI_GETWORKAREA, 0, (&raw mut r).cast(), 0) };
    r
}

/// The work area of the monitor under the mouse (where the user is looking).
/// The work area and effective DPI of the monitor under the mouse.
fn cursor_monitor() -> (RECT, u32) {
    let mut p = POINT { x: 0, y: 0 };
    // SAFETY: writes the cursor position to `p`.
    unsafe { GetCursorPos(&raw mut p) };
    // SAFETY: no preconditions; never null with MONITOR_DEFAULTTOPRIMARY.
    let mon = unsafe { MonitorFromPoint(p, MONITOR_DEFAULTTOPRIMARY) };
    let (mut dx, mut dy) = (0u32, 0u32);
    // SAFETY: `mon` is a valid monitor handle; two valid out pointers.
    let ok = unsafe { GetDpiForMonitor(mon, MDT_EFFECTIVE_DPI, &raw mut dx, &raw mut dy) } == 0;
    let dpi = if ok && dx > 0 {
        dx
    } else {
        // SAFETY: no preconditions.
        unsafe { GetDpiForSystem() }
    };
    (monitor_work(mon).unwrap_or_else(work_area), dpi)
}

/// Where the window opens and at which scale, known before it exists so that the engine
/// can render the first frame while the window is being created (startup budget).
#[derive(Clone, Copy)]
pub(crate) struct Placement {
    work: RECT,
    dpi: u32,
    zoom: f32,
}

impl std::fmt::Debug for Placement {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let w = &self.work;
        f.debug_struct("Placement")
            .field("work", &(w.left, w.top, w.right, w.bottom))
            .field("dpi", &self.dpi)
            .field("zoom", &self.zoom)
            .finish()
    }
}

impl Placement {
    /// Pixels per point.
    pub(crate) fn scale(&self) -> f32 {
        self.dpi as f32 / 96.0 * self.zoom
    }
}

/// The zoom that fits the device and its toolbar in 92 % of the work area's height.
/// The zoom command of Ctrl + a key: by the character the key types in the active layout
/// (`-` is the `6` key on AZERTY, `+` / `=` vary too), or by the key itself (numeric keypad,
/// the `0` key, US `=` / `-`).
pub(crate) fn zoom_shortcut(vk: u16, ch: char) -> Option<usize> {
    match (vk, ch) {
        (0x6B | 0xBB, _) | (_, '+' | '=') => Some(cmd::ZOOM_IN),
        (0x6D | 0xBD, _) | (_, '-') => Some(cmd::ZOOM_OUT),
        (0x30 | 0x60, _) | (_, '0') => Some(cmd::ZOOM_RESET),
        _ => None,
    }
}

/// "Actual size" (Ctrl+0): zoom 1.0, or the largest zoom at which the device and its toolbar
/// fit in the height of the work area (`work_h` pixels) when 1.0 would be taller.
pub(crate) fn actual_size_zoom(work_h: i32, dpi: u32, device_h_pt: f32) -> f32 {
    let full = (device_h_pt + TOOLBAR) * dpi as f32 / 96.0;
    if full <= 0.0 {
        return 1.0;
    }
    (work_h as f32 / full).clamp(ZOOM_MIN, 1.0)
}

/// Client pixel rectangle `(x, y, w, h)` of a caret given in screen points, in a frame whose
/// screen starts at `screen_px` below a toolbar strip of `strip` pixels.
pub(crate) fn caret_px(
    caret: Rect,
    scale: f32,
    screen_px: (u32, u32),
    strip: u32,
) -> (i32, i32, i32, i32) {
    let x = screen_px.0 as f32 + caret.x * scale;
    let y = (strip + screen_px.1) as f32 + caret.y * scale;
    (
        x.round() as i32,
        y.round() as i32,
        (caret.width * scale).round().max(1.0) as i32,
        (caret.height * scale).round().max(1.0) as i32,
    )
}

fn fit_zoom(work: &RECT, dpi: u32) -> f32 {
    let device = swiftpeek_devices::default_device();
    let geo = swiftpeek_runtime::bezel::geometry(device);
    let height_pt = geo.size.height + TOOLBAR;
    let avail = (work.bottom - work.top) as f32 * 0.92;
    (avail / (height_pt * dpi as f32 / 96.0)).clamp(ZOOM_MIN, 1.0)
}

/// The zoom of a window on a monitor with this work area: `wanted`, or the largest zoom at which
/// the device (`size`, in points) and its toolbar fit with some room around.
pub(crate) fn fitted_zoom(wanted: f32, work: &RECT, dpi: u32, size: (f32, f32)) -> f32 {
    let full = |pt: f32| (pt * dpi as f32 / 96.0).max(1.0);
    let room = |from: i32, to: i32| (to - from - 2 * EDGE).max(1) as f32;
    let fit = (room(work.top, work.bottom) / full(size.1 + TOOLBAR))
        .min(room(work.left, work.right) / full(size.0));
    wanted.min(fit).clamp(ZOOM_MIN, ZOOM_MAX)
}

/// The placement on the monitor under the mouse (call after [`init_dpi`]).
pub(crate) fn initial_placement() -> Placement {
    let (work, dpi) = cursor_monitor();
    Placement {
        work,
        dpi,
        zoom: fit_zoom(&work, dpi),
    }
}

/// The work area of the monitor nearest to `hwnd`.
fn window_work_area(hwnd: HWND) -> RECT {
    // SAFETY: `hwnd` is our window; never null with MONITOR_DEFAULTTONEAREST.
    let mon = unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) };
    monitor_work(mon).unwrap_or_else(work_area)
}

fn monitor_work(mon: windows_sys::Win32::Graphics::Gdi::HMONITOR) -> Option<RECT> {
    if mon.is_null() {
        return None;
    }
    let mut info = MONITORINFO {
        cbSize: u32::try_from(size_of::<MONITORINFO>()).unwrap_or(0),
        rcMonitor: RECT {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        },
        rcWork: RECT {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        },
        dwFlags: 0,
    };
    // SAFETY: `info` is a MONITORINFO with its size set.
    (unsafe { GetMonitorInfoW(mon, &raw mut info) } != 0).then_some(info.rcWork)
}

/// Where a `w × h` window whose top-left corner is wanted at `(x, y)` must go to stay
/// inside `work` (it keeps the top-left corner visible when it is larger than `work`).
pub(crate) fn clamp_to_work(x: i32, y: i32, w: i32, h: i32, work: &RECT) -> (i32, i32) {
    let x = x.min(work.right - w).max(work.left);
    let y = y.min(work.bottom - h).max(work.top);
    (x, y)
}

/// Pixels between the window and the edges of the work area when it is first placed.
const EDGE: i32 = 24;

/// Registers a window class with `proc`.
fn register(name: &str, proc: unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT) {
    let class = wide(name);
    // SAFETY: the module handle of this executable.
    let instance = unsafe { GetModuleHandleW(std::ptr::null()) };
    let wc = WNDCLASSEXW {
        cbSize: u32::try_from(size_of::<WNDCLASSEXW>()).unwrap_or(0),
        style: 0,
        lpfnWndProc: Some(proc),
        cbClsExtra: 0,
        cbWndExtra: 0,
        hInstance: instance,
        hIcon: std::ptr::null_mut(),
        // SAFETY: loads a system cursor.
        hCursor: unsafe { LoadCursorW(std::ptr::null_mut(), IDC_ARROW) },
        hbrBackground: std::ptr::null_mut(),
        lpszMenuName: std::ptr::null(),
        lpszClassName: class.as_ptr(),
        hIconSm: std::ptr::null_mut(),
    };
    // SAFETY: `wc` is fully initialised and `class` outlives the registration call.
    unsafe { RegisterClassExW(&raw const wc) };
}

/// Creates the controller, then runs the message loop until the app closes (the person
/// closed the last window, or `swiftpeek quit`).
pub(crate) fn run(app: &Arc<App>, hidden: bool, placement: Placement) -> i32 {
    register(WINDOW_CLASS, wndproc);
    register(CONTROLLER_CLASS, controller_proc);
    let class = wide(CONTROLLER_CLASS);
    // SAFETY: the module handle of this executable.
    let instance = unsafe { GetModuleHandleW(std::ptr::null()) };
    // `HWND_MESSAGE`: a message-only window (never shown, no z-order).
    let message_parent = -3isize as HWND;
    // SAFETY: the class was registered above.
    let controller = unsafe {
        CreateWindowExW(
            0,
            class.as_ptr(),
            class.as_ptr(),
            0,
            0,
            0,
            0,
            0,
            message_parent,
            std::ptr::null_mut(),
            instance,
            std::ptr::null(),
        )
    };
    if controller.is_null() {
        crate::app::log("cannot create the controller window");
        return 2;
    }
    CONTROLLER.with(|c| {
        *c.borrow_mut() = Some(Controller {
            app: Arc::clone(app),
            hidden,
            closing: Vec::new(),
            first: Some(placement),
        });
    });
    app.shared
        .controller
        .store(controller as usize, Ordering::Release);
    // The sessions the engine may already have (the first window's): windows for them now.
    app.shared.post_controller(WM_APP_SYNC);
    // SAFETY: a standard message loop on the thread that owns the windows.
    let mut msg: MSG = unsafe { std::mem::zeroed() };
    loop {
        // SAFETY: `msg` is a valid out pointer.
        let r = unsafe { GetMessageW(&raw mut msg, std::ptr::null_mut(), 0, 0) };
        if r <= 0 {
            break;
        }
        // SAFETY: `msg` was filled by `GetMessageW`.
        unsafe {
            TranslateMessage(&raw const msg);
            DispatchMessageW(&raw const msg);
        }
    }
    app.shared.controller.store(0, Ordering::Release);
    for w in app
        .shared
        .windows
        .lock()
        .map(|w| w.clone())
        .unwrap_or_default()
    {
        w.hwnd.store(0, Ordering::Release);
    }
    UI.with(|c| c.borrow_mut().clear());
    CONTROLLER.with(|c| c.borrow_mut().take());
    0
}

/// Creates the window of `win` (hidden until its first frame) on the work area of
/// `placement`; `false` if Windows refused.
fn create_window(app: &Arc<App>, win: &Arc<WinShared>, hidden: bool, placement: Placement) -> bool {
    let class = wide(WINDOW_CLASS);
    // SAFETY: the module handle of this executable.
    let instance = unsafe { GetModuleHandleW(std::ptr::null()) };
    let work = placement.work;
    let title = wide("SwiftPeek");
    // SAFETY: the class was registered by `run`; a borderless layered popup, initially
    // hidden; its size is set by the first `UpdateLayeredWindow`.
    let hwnd = unsafe {
        CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TOPMOST,
            class.as_ptr(),
            title.as_ptr(),
            WS_POPUP,
            work.right - 560,
            work.top + EDGE,
            1,
            1,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            instance,
            std::ptr::null(),
        )
    };
    if hwnd.is_null() {
        crate::app::log("cannot create a window");
        return false;
    }
    // SAFETY: `hwnd` is our window.
    unsafe { DragAcceptFiles(hwnd, 1) };
    // SAFETY: `hwnd` is valid.
    let dpi = match unsafe { GetDpiForWindow(hwnd) } {
        0 => placement.dpi,
        d => d,
    };
    let zoom = if dpi == placement.dpi {
        placement.zoom
    } else {
        fit_zoom(&work, dpi)
    };
    let ui = Ui {
        hwnd,
        app: Arc::clone(app),
        win: Arc::clone(win),
        closed_by_user: false,
        dpi,
        zoom,
        wanted_zoom: zoom,
        work: None,
        moving: false,
        topmost: true,
        hidden,
        frame: None,
        hover: false,
        hot: None,
        tracking: false,
        down: None,
        dragging: false,
        down_at: None,
        touch: None,
        disc: None,
        message: None,
        touch_last: None,
        last: (0, 0),
        surrogate: None,
        size: (0, 0),
        shown: false,
    };
    // Same as the placement's unless the window landed on a monitor of another DPI (then the
    // engine renders again: the scale is part of its frame key).
    win.set_scale(ui.scale());
    crate::app::timing("window created");
    UI.with(|c| c.borrow_mut().push(ui));
    win.hwnd.store(hwnd as usize, Ordering::Release);
    // The first frame (the empty screen or the opened file): one the engine rendered while the
    // window was being created waits in the slot (nobody could be told); otherwise the engine
    // renders it now and posts it.
    win.post(WM_APP_FRAME);
    let empty_slot = win.frame.lock().map(|f| f.is_none()).unwrap_or(true);
    if empty_slot {
        win.force.store(true, Ordering::Release);
    }
    app.engine.post(|_: &mut Engine| {});
    true
}

/// Matches the windows to the engine's sessions: a window for each new session, closes the
/// windows of sessions that are gone. Without any session (an agent closed the last one) a
/// new empty session is made, so that a window stays.
fn sync_windows() {
    let Some((app, hidden, first)) = CONTROLLER.with(|c| {
        let c = c.try_borrow().ok()?;
        let c = c.as_ref()?;
        Some((Arc::clone(&c.app), c.hidden, c.first))
    }) else {
        return;
    };
    let sessions = app
        .shared
        .sessions
        .lock()
        .map(|s| s.clone())
        .unwrap_or_default();
    let closing = CONTROLLER.with(|c| {
        c.try_borrow_mut()
            .ok()
            .and_then(|mut c| {
                c.as_mut().map(|c| {
                    c.closing.retain(|s| sessions.contains(s));
                    c.closing.clone()
                })
            })
            .unwrap_or_default()
    });
    // Windows of sessions that are gone.
    let gone: Vec<HWND> = UI.with(|c| {
        c.try_borrow()
            .map(|uis| {
                uis.iter()
                    .filter(|u| !sessions.contains(&u.win.session))
                    .map(|u| u.hwnd)
                    .collect()
            })
            .unwrap_or_default()
    });
    for h in gone {
        // SAFETY: destroys our own window (its WM_DESTROY forgets it).
        unsafe { DestroyWindow(h) };
    }
    if sessions.is_empty() {
        // The engine has not made the first session yet, or an agent closed the last one.
        if first.is_none() {
            app.engine.post(|e: &mut Engine| {
                if e.sessions().is_empty() {
                    let _ = e.new_session();
                }
            });
        }
        return;
    }
    for &session in &sessions {
        if closing.contains(&session) {
            continue;
        }
        let shown = UI.with(|c| {
            c.try_borrow()
                .map(|uis| uis.iter().any(|u| u.win.session == session))
                .unwrap_or(true)
        });
        if shown {
            continue;
        }
        let pending = app.shared.window(session);
        let placement = match (&pending, first) {
            (Some(_), Some(p)) => p,
            _ => initial_placement(),
        };
        let win = pending.unwrap_or_else(|| {
            let w = Arc::new(WinShared::new(session, placement.scale()));
            if let Ok(mut ws) = app.shared.windows.lock() {
                ws.push(Arc::clone(&w));
            }
            w
        });
        CONTROLLER.with(|c| {
            if let Ok(mut c) = c.try_borrow_mut()
                && let Some(c) = c.as_mut()
            {
                c.first = None;
            }
        });
        if !create_window(&app, &win, hidden, placement)
            && let Ok(mut ws) = app.shared.windows.lock()
        {
            ws.retain(|w| w.session != session);
        }
    }
}

/// Handles of every device window.
fn all_windows() -> Vec<HWND> {
    UI.with(|c| {
        c.try_borrow()
            .map(|uis| uis.iter().map(|u| u.hwnd).collect())
            .unwrap_or_default()
    })
}

/// The window procedure of the controller.
unsafe extern "system" fn controller_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_APP_SYNC => {
            sync_windows();
            0
        }
        WM_APP_SHOW_ALL => {
            for h in all_windows() {
                // SAFETY: queues a message to our own window.
                unsafe {
                    windows_sys::Win32::UI::WindowsAndMessaging::PostMessageW(h, WM_APP_SHOW, 0, 0)
                };
            }
            0
        }
        WM_APP_QUIT => {
            for h in all_windows() {
                // SAFETY: destroys our own window.
                unsafe { DestroyWindow(h) };
            }
            // SAFETY: ends this thread's message loop.
            unsafe { PostQuitMessage(0) };
            0
        }
        // SAFETY: default processing of a message of our window.
        _ => unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
    }
}

fn loword(v: usize) -> i32 {
    i32::from((v & 0xffff) as u16 as i16)
}

fn hiword(v: usize) -> i32 {
    i32::from(((v >> 16) & 0xffff) as u16 as i16)
}

fn ctrl() -> bool {
    // SAFETY: reads the keyboard state of this thread.
    unsafe { GetKeyState(i32::from(VK_CONTROL)) < 0 }
}

impl Ui {
    fn scale(&self) -> f32 {
        self.dpi as f32 / 96.0 * self.zoom
    }

    fn strip_px(&self, scale: f32) -> u32 {
        (TOOLBAR * scale).round() as u32
    }

    /// The session this window shows.
    fn session(&self) -> SessionId {
        self.win.session
    }

    /// Asks the engine thread for a frame at the current scale.
    fn rescale(&mut self) {
        let s = self.scale();
        self.win.set_scale(s);
        self.win.force.store(true, Ordering::Release);
        self.app.engine.post(|_: &mut Engine| {});
    }

    /// Re-renders this window's frame (an overlay was toggled).
    fn redraw(&self) {
        self.win.force.store(true, Ordering::Release);
        self.app.engine.post(|_: &mut Engine| {});
    }

    fn post_input(&self, input: Input) {
        let session = self.session();
        self.app.engine.post(move |e: &mut Engine| {
            let _ = e.input_to(session, input);
        });
    }

    /// Runs `req` on this window's session.
    fn post_request(&self, req: Request) {
        let req = req.in_session(self.session());
        self.app.engine.post(move |e: &mut Engine| {
            let _ = e.execute(req);
        });
    }

    /// Client pixel → screen point, when it is on the screen.
    fn to_screen(&self, x: i32, y: i32) -> Option<Point> {
        let f = self.frame.as_ref()?;
        let strip = self.strip_px(f.scale) as i32;
        let px = (x - f.screen_px.0 as i32) as f32 / f.scale;
        let py = (y - strip - f.screen_px.1 as i32) as f32 / f.scale;
        let (w, h) = (f.device.screen.width, f.device.screen.height);
        (f.has_preview && px >= 0.0 && py >= 0.0 && px < w && py < h).then(|| Point::new(px, py))
    }

    /// The toolbar buttons (points, window coordinates).
    fn tool_rects(&self) -> Vec<(Tool, Rect)> {
        let Some(f) = &self.frame else {
            return Vec::new();
        };
        let width = f.width as f32 / f.scale;
        let n = TOOLS.len() as f32;
        let total = n * BUTTON + (n - 1.0) * 4.0;
        let x0 = (width - total) / 2.0;
        TOOLS
            .iter()
            .enumerate()
            .map(|(i, &t)| {
                (
                    t,
                    Rect::new(x0 + i as f32 * (BUTTON + 4.0), 8.0, BUTTON, BUTTON),
                )
            })
            .collect()
    }

    fn tool_at(&self, x: i32, y: i32) -> Option<Tool> {
        let s = self.frame.as_ref()?.scale;
        let (px, py) = (x as f32 / s, y as f32 / s);
        self.tool_rects()
            .into_iter()
            .find(|(_, r)| px >= r.x && px < r.x + r.width && py >= r.y && py < r.y + r.height)
            .map(|(t, _)| t)
    }

    /// Composes the window's pixels and pushes them to the layered window.
    fn present(&mut self) {
        let Some(f) = &self.frame else {
            return;
        };
        let (w, h) = (f.width, f.height + self.strip_px(f.scale));
        self.repaint(Area::new(0, 0, w, h));
    }

    /// Composes and pushes the pixels of `area` only, or all of them if the size has changed.
    fn repaint(&mut self, area: Area) {
        let Some(f) = &self.frame else {
            return;
        };
        let strip = self.strip_px(f.scale);
        let (w, h) = (f.width, f.height + strip);
        let whole = Area::new(0, 0, w, h);
        // Windows has the other pixels only if the last update had this size.
        let area = if self.size == (w, h) { area } else { whole };
        let Some(area) = area.intersection(whole) else {
            return;
        };
        let bar = Area::new(0, 0, w, strip);
        let toolbar =
            (self.hover && area.intersection(bar).is_some()).then(|| self.toolbar_pixels());
        let label = self.label();
        let touch = self.touch_area();
        let screen = self.screen_area();
        let (Some(f), Some(mut dib)) = (&self.frame, Dib::new(w, h)) else {
            return;
        };
        let mut canvas = Canvas {
            pixels: dib.pixels(),
            width: w,
            height: h,
        };
        // Hovered: an almost invisible backdrop keeps the whole window under the mouse.
        canvas.clear(area, u8::from(self.hover));
        if let Some(tb) = &toolbar {
            canvas.draw(tb, w, strip, (0, 0), area);
        }
        let below = i32::try_from(strip).unwrap_or(0);
        canvas.draw(&f.rgba, f.width, f.height, (0, below), area);
        if let (Some(at), Some((_, disc)), Some(clip)) =
            (touch, &self.disc, screen.and_then(|s| s.intersection(area)))
        {
            canvas.draw(&disc.rgba, disc.width, disc.height, (at.x0, at.y0), clip);
        }
        if let Some(label) = &label {
            label.draw(&mut canvas, area);
        }
        let size = SIZE {
            cx: i32::try_from(w).unwrap_or(1),
            cy: i32::try_from(h).unwrap_or(1),
        };
        let src = POINT { x: 0, y: 0 };
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        let dirty = RECT {
            left: area.x0,
            top: area.y0,
            right: area.x1,
            bottom: area.y1,
        };
        // Outside `area` the DIB is empty: Windows reads `prcDirty` only.
        // SAFETY: borrows the screen DC for the call; `dib.dc` holds a 32-bit DIB of `size`, and
        // every pointer of `info` is to a local that outlives the call.
        unsafe {
            let screen = GetDC(std::ptr::null_mut());
            let info = UPDATELAYEREDWINDOWINFO {
                cbSize: u32::try_from(size_of::<UPDATELAYEREDWINDOWINFO>()).unwrap_or(0),
                hdcDst: screen,
                pptDst: std::ptr::null(),
                psize: &raw const size,
                hdcSrc: dib.dc,
                pptSrc: &raw const src,
                crKey: 0,
                pblend: &raw const blend,
                dwFlags: ULW_ALPHA,
                prcDirty: &raw const dirty,
            };
            UpdateLayeredWindowIndirect(self.hwnd, &raw const info);
            ReleaseDC(std::ptr::null_mut(), screen);
        }
        self.size = (w, h);
    }

    /// The message, or the name of the button under the mouse.
    fn label(&self) -> Option<Sprite> {
        let f = self.frame.as_ref()?;
        let width = f.width as f32 / f.scale;
        let (label, center) = match (self.message, self.hot.filter(|_| self.hover)) {
            (Some(m), _) => (m, width / 2.0),
            (None, Some(hot)) => {
                let (_, r) = self.tool_rects().into_iter().find(|(t, _)| *t == hot)?;
                let hig = self.win.overlay.load(Ordering::Acquire);
                (hot.label(f.scheme, self.topmost, hig), r.x + r.width / 2.0)
            }
            (None, None) => return None,
        };
        Some(hud::label(
            label, center, LABEL_TOP, width, self.zoom, f.scale,
        ))
    }

    /// Shows `message` under the toolbar for a moment.
    fn show_message(&mut self, message: Label) {
        self.message = Some(message);
        // SAFETY: a timer of our window (restarted if it runs), ended by its first WM_TIMER.
        unsafe { SetTimer(self.hwnd, MESSAGE_TIMER, MESSAGE_MS, None) };
        self.present();
    }

    /// The pixels of the screen in the window.
    fn screen_area(&self) -> Option<Area> {
        let f = self.frame.as_ref()?;
        let px = |pt: f32| (pt * f.scale).ceil() as u32;
        let at = |v: u32| i32::try_from(v).unwrap_or(0);
        Some(Area::new(
            at(f.screen_px.0),
            at(f.screen_px.1 + self.strip_px(f.scale)),
            px(f.device.screen.width),
            px(f.device.screen.height),
        ))
    }

    /// Where the touch disc is drawn (window px).
    fn touch_area(&mut self) -> Option<Area> {
        let at = self.touch?;
        let scale = self.frame.as_ref()?.scale;
        if self.disc.as_ref().is_none_or(|(s, _)| *s != scale) {
            self.disc = Some((scale, hud::touch_disc(scale)));
        }
        self.disc.as_ref().map(|(_, d)| hud::centred(d, at))
    }

    /// Moves the touch disc, or takes it away.
    fn set_touch(&mut self, at: Option<(i32, i32)>) {
        if self.touch == at {
            return;
        }
        let before = self.touch_area();
        self.touch = at;
        let after = self.touch_area();
        if let Some(area) = match (before, after) {
            (Some(a), Some(b)) => Some(a.union(b)),
            (a, b) => a.or(b),
        } {
            self.repaint(area);
        }
    }

    /// Ends the press: the button went up, or something else took the mouse.
    fn end_press(&mut self) -> Option<((i32, i32), f64)> {
        let down = self.down.take()?;
        let held = self
            .down_at
            .take()
            .map_or(0.0, |t| t.elapsed().as_secs_f64());
        if self.dragging
            && let Some(p) = self.touch_last.take()
        {
            self.post_input(Input::TouchEnd(p));
        }
        self.set_touch(None);
        Some((down, held))
    }

    /// Fits the zoom to the monitor the window is now on, whose work area is `work`; `true` if
    /// the zoom changed (the caller asks for a frame).
    fn fit_to(&mut self, work: RECT) -> bool {
        let device = self
            .frame
            .as_ref()
            .map_or(swiftpeek_devices::default_device(), |f| f.device);
        let size = swiftpeek_runtime::bezel::geometry(device).size;
        self.work = Some(work);
        let zoom = fitted_zoom(self.wanted_zoom, &work, self.dpi, (size.width, size.height));
        let changed = (zoom - self.zoom).abs() > f32::EPSILON;
        self.zoom = zoom;
        changed
    }

    /// The window may be on another monitor, or its monitor may have changed.
    fn monitor_check(&mut self) {
        // Before it is placed the window has no monitor of its own; during a drag it waits.
        let Some(old) = self.work.filter(|_| !self.moving) else {
            return;
        };
        let work = window_work_area(self.hwnd);
        let same = (old.left, old.top, old.right, old.bottom)
            == (work.left, work.top, work.right, work.bottom);
        if !same && self.fit_to(work) {
            self.rescale();
        }
    }

    /// The toolbar strip (straight RGBA, `width × strip` px).
    fn toolbar_pixels(&self) -> Vec<u8> {
        let Some(f) = &self.frame else {
            return Vec::new();
        };
        let width = f.width as f32 / f.scale;
        let rects = self.tool_rects();
        let mut items = Vec::new();
        if let (Some((_, first)), Some((_, last))) = (rects.first(), rects.last()) {
            items.push(Item::Fill {
                shape: Shape::RoundedRect {
                    rect: Rect::new(
                        first.x - 6.0,
                        first.y - 4.0,
                        last.x + last.width - first.x + 12.0,
                        BUTTON + 8.0,
                    ),
                    radius: (BUTTON + 8.0) / 2.0,
                    continuous: true,
                },
                paint: Paint::Solid(Color::rgb8(0x1c, 0x1c, 0x1e, 0.92)),
            });
        }
        for (t, r) in &rects {
            let on = match t {
                Tool::Pin => self.topmost,
                Tool::Appearance => f.scheme == Scheme::Dark,
                Tool::Hig => self.win.overlay.load(Ordering::Acquire),
                _ => false,
            };
            if self.hot == Some(*t) || on {
                items.push(Item::Fill {
                    shape: Shape::Ellipse(*r),
                    paint: Paint::Solid(Color::rgb8(
                        0xff,
                        0xff,
                        0xff,
                        if self.hot == Some(*t) { 0.22 } else { 0.1 },
                    )),
                });
            }
            let copied = self.message.is_some_and(|m| m.icon.is_some());
            let name = match t {
                Tool::Copy if copied => "checkmark",
                _ => icon_name(*t, f.scheme, self.topmost),
            };
            let side = 18.0;
            let (dx, dy) = ((r.width - side) / 2.0, (r.height - side) / 2.0);
            let glyph = Rect::new(r.x + dx, r.y + dy, side, side);
            symbol(&mut items, name, glyph, Color::WHITE);
        }
        let list = DisplayList {
            size: Size::new(width, TOOLBAR),
            background: Color::rgb8(0, 0, 0, 0.0),
            items,
        };
        let frame = swiftpeek_render::rasterize(&list, f.scale);
        // The raster may be one pixel off the strip: copy row by row into the exact size.
        let strip = self.strip_px(f.scale) as usize;
        let mut out = vec![0u8; f.width as usize * strip * 4];
        let (src_row, dst_row) = (frame.width as usize * 4, f.width as usize * 4);
        for y in 0..strip.min(frame.height as usize) {
            let n = src_row.min(dst_row);
            if let (Some(d), Some(s)) = (
                out.get_mut(y * dst_row..y * dst_row + n),
                frame.rgba.get(y * src_row..y * src_row + n),
            ) {
                d.copy_from_slice(s);
            }
        }
        out
    }

    fn set_hover(&mut self, on: bool, hot: Option<Tool>) {
        if self.hover != on || self.hot != hot {
            self.hover = on;
            self.hot = hot;
            self.present();
        }
    }

    fn track(&mut self, nonclient: bool) {
        if self.tracking {
            return;
        }
        let mut t = TRACKMOUSEEVENT {
            cbSize: u32::try_from(size_of::<TRACKMOUSEEVENT>()).unwrap_or(0),
            dwFlags: TME_LEAVE | if nonclient { TME_NONCLIENT } else { 0 },
            hwndTrack: self.hwnd,
            dwHoverTime: 0,
        };
        // SAFETY: `t` is initialised for our window.
        unsafe { TrackMouseEvent(&raw mut t) };
        self.tracking = true;
    }

    fn set_zoom(&mut self, z: f32) {
        let z = z.clamp(ZOOM_MIN, ZOOM_MAX);
        self.wanted_zoom = z;
        if (z - self.zoom).abs() > f32::EPSILON {
            self.zoom = z;
            self.rescale();
        }
    }

    fn command(&mut self, id: usize) -> Option<After> {
        let f = self.frame.as_ref();
        match id {
            cmd::DARK => {
                let dark = f.is_none_or(|f| f.scheme == Scheme::Light);
                self.post_request(Request::new(Command::SetEnvironment {
                    device: None,
                    appearance: Some(if dark {
                        Appearance::Dark
                    } else {
                        Appearance::Light
                    }),
                    orientation: None,
                    dynamic_type: None,
                    locale: None,
                    right_to_left: None,
                    theme: None,
                }));
            }
            cmd::RESET => self.post_request(Request::new(Command::ResetState)),
            cmd::ROTATE => {
                let landscape = f.is_some_and(|f| f.device.is_landscape());
                self.post_request(Request::new(Command::SetEnvironment {
                    device: None,
                    appearance: None,
                    orientation: Some(if landscape {
                        Orientation::Portrait
                    } else {
                        Orientation::Landscape
                    }),
                    dynamic_type: None,
                    locale: None,
                    right_to_left: None,
                    theme: None,
                }));
            }
            id if (cmd::TEXT_SIZE..cmd::TEXT_SIZE + DynamicTypeSize::ALL.len()).contains(&id) => {
                if let Some(d) = DynamicTypeSize::ALL.get(id - cmd::TEXT_SIZE) {
                    self.post_request(Request::new(Command::SetEnvironment {
                        device: None,
                        appearance: None,
                        orientation: None,
                        dynamic_type: Some(d.as_str().to_owned()),
                        locale: None,
                        right_to_left: None,
                        theme: None,
                    }));
                }
            }
            cmd::RTL => {
                let rtl = !f.is_some_and(|f| f.right_to_left);
                self.post_request(Request::new(Command::SetEnvironment {
                    device: None,
                    appearance: None,
                    orientation: None,
                    dynamic_type: None,
                    locale: None,
                    right_to_left: Some(rtl),
                    theme: None,
                }));
            }
            cmd::THEME => {
                let ios26 = !f.is_some_and(|f| f.ios26);
                self.post_request(Request::new(Command::SetEnvironment {
                    device: None,
                    appearance: None,
                    orientation: None,
                    dynamic_type: None,
                    locale: None,
                    right_to_left: None,
                    theme: Some(Some(if ios26 { 26 } else { 18 })),
                }));
            }
            id if (cmd::LOCALE..cmd::LOCALE + swiftpeek_runtime::locale::ALL.len())
                .contains(&id) =>
            {
                if let Some(l) = swiftpeek_runtime::locale::ALL.get(id - cmd::LOCALE) {
                    self.post_request(Request::new(Command::SetEnvironment {
                        device: None,
                        appearance: None,
                        orientation: None,
                        dynamic_type: None,
                        locale: Some(l.id.to_owned()),
                        right_to_left: None,
                        theme: None,
                    }));
                }
            }
            cmd::TOPMOST => {
                self.topmost = !self.topmost;
                return Some(After::Topmost(self.topmost));
            }
            cmd::COPY => self.copy_screenshot(),
            cmd::HIG => {
                let on = !self.win.overlay.load(Ordering::Acquire);
                self.win.overlay.store(on, Ordering::Release);
                self.redraw();
            }
            cmd::INSPECTOR => {
                let on = !self.win.inspector.load(Ordering::Acquire);
                self.win.inspector.store(on, Ordering::Release);
                self.redraw();
            }
            cmd::ZOOM_IN => self.set_zoom(self.zoom * ZOOM_STEP),
            cmd::ZOOM_OUT => self.set_zoom(self.zoom / ZOOM_STEP),
            cmd::ZOOM_RESET => {
                let work = window_work_area(self.hwnd);
                let device_h = self
                    .frame
                    .as_ref()
                    .map_or(swiftpeek_devices::default_device(), |f| f.device);
                let h = swiftpeek_runtime::bezel::geometry(device_h).size.height;
                self.set_zoom(actual_size_zoom(work.bottom - work.top, self.dpi, h));
            }
            cmd::CLOSE => {
                self.closed_by_user = true;
                return Some(After::Destroy);
            }
            cmd::QUIT => self.app.shared.post_controller(WM_APP_QUIT),
            cmd::NEW_WINDOW => {
                // The same preview in a new session: its own state and environment.
                if let Some(file) = f.and_then(|f| f.file.clone()) {
                    let req = Request::new(Command::OpenPreview {
                        path: file.display().to_string(),
                        preview: f.and_then(|f| f.preview).map(PreviewSel::Index),
                        view: None,
                        root: None,
                        new_session: true,
                    });
                    self.app.engine.post(move |e: &mut Engine| {
                        let _ = e.execute(req);
                    });
                }
            }
            id if (cmd::PREVIEW..cmd::DEVICE).contains(&id) => {
                if let Some(file) = f.and_then(|f| f.file.clone()) {
                    self.post_request(open_request(
                        &file.display().to_string(),
                        Some(id - cmd::PREVIEW),
                    ));
                }
            }
            id if (cmd::DEVICE..cmd::DARK).contains(&id) => {
                if let Some(d) = swiftpeek_devices::ALL.get(id - cmd::DEVICE) {
                    self.post_request(Request::new(Command::SetEnvironment {
                        device: Some(d.id.to_owned()),
                        appearance: None,
                        orientation: None,
                        dynamic_type: None,
                        locale: None,
                        right_to_left: None,
                        theme: None,
                    }));
                }
            }
            _ => {}
        }
        None
    }

    fn tool(&mut self, t: Tool, x: i32, y: i32) -> Option<After> {
        let mut p = POINT { x, y };
        // SAFETY: converts a client point of our window to screen coordinates.
        unsafe { windows_sys::Win32::Graphics::Gdi::ClientToScreen(self.hwnd, &raw mut p) };
        match t {
            Tool::Previews => Some(After::Menu(MenuKind::Previews, p.x, p.y)),
            Tool::Device => Some(After::Menu(MenuKind::Devices, p.x, p.y)),
            Tool::Appearance => self.command(cmd::DARK),
            Tool::Reset => self.command(cmd::RESET),
            Tool::Pin => self.command(cmd::TOPMOST),
            Tool::Copy => self.command(cmd::COPY),
            Tool::Hig => self.command(cmd::HIG),
            Tool::ZoomOut => self.command(cmd::ZOOM_OUT),
            Tool::ZoomIn => self.command(cmd::ZOOM_IN),
            Tool::Close => self.command(cmd::CLOSE),
        }
    }

    /// Copies a screenshot of the screen at the device's native scale, and says so.
    fn copy_screenshot(&mut self) {
        let req = Request::new(Command::Screenshot {
            appearance: Appearance::Current,
            scale: self.frame.as_ref().map(|f| f32::from(f.device.scale)),
            frame: false,
        })
        .in_session(self.session());
        let out = self.app.engine.call(req);
        let copied = out.images.first().is_some_and(|png| {
            swiftpeek_render::decode_png(&png.bytes).is_ok_and(|img| {
                clipboard::set_image(self.hwnd, &img.rgba, img.width, img.height, &png.bytes)
            })
        });
        self.show_message(copy_message(!out.images.is_empty(), copied));
    }

    fn key(&mut self, vk: u16) -> Option<After> {
        let k = match vk {
            VK_RETURN => Some(KeyName::Return),
            VK_ESCAPE => Some(KeyName::Escape),
            VK_BACK => Some(KeyName::Backspace),
            VK_DELETE => Some(KeyName::Delete),
            VK_LEFT => Some(KeyName::Left),
            VK_RIGHT => Some(KeyName::Right),
            VK_HOME => Some(KeyName::Home),
            VK_END => Some(KeyName::End),
            _ => None,
        };
        if let Some(k) = k {
            if self.frame.as_ref().is_some_and(|f| f.has_preview) {
                self.post_input(Input::Key(k));
            }
            return None;
        }
        if !ctrl() {
            return None;
        }
        match vk {
            0x56 => {
                // Ctrl+V
                if let Some(t) = clipboard::get_text(self.hwnd) {
                    let t = t.replace("\r\n", "\n");
                    if !t.is_empty() {
                        self.post_input(Input::Text(t));
                    }
                }
                None
            }
            0x43 => self.command(cmd::COPY),
            0x44 => self.command(cmd::DARK),
            0x52 => self.command(cmd::RESET),
            0x54 => self.command(cmd::TOPMOST),
            0x48 => self.command(cmd::HIG),
            0x49 => self.command(cmd::INSPECTOR),
            0x4C => self.command(cmd::ROTATE),
            0x4E => self.command(cmd::NEW_WINDOW),
            0x57 => self.command(cmd::CLOSE),
            _ => {
                // SAFETY: a pure lookup in the active keyboard layout.
                let ch = unsafe { MapVirtualKeyW(u32::from(vk), MAPVK_VK_TO_CHAR) };
                zoom_shortcut(vk, char::from_u32(ch & 0xffff).unwrap_or('\0'))
                    .and_then(|id| self.command(id))
            }
        }
    }

    fn char(&mut self, unit: u16) {
        if (0xD800..0xDC00).contains(&unit) {
            self.surrogate = Some(unit);
            return;
        }
        let text = if (0xDC00..0xE000).contains(&unit) {
            match self.surrogate.take() {
                Some(hi) => String::from_utf16_lossy(&[hi, unit]),
                None => return,
            }
        } else {
            self.surrogate = None;
            // Control characters arrive as keys (WM_KEYDOWN).
            if unit < 0x20 || unit == 0x7f {
                return;
            }
            String::from_utf16_lossy(&[unit])
        };
        if self.frame.as_ref().is_some_and(|f| f.has_preview) {
            self.post_input(Input::Text(text));
        }
    }

    fn drop_files(&mut self, hdrop: HDROP) {
        // SAFETY: `hdrop` comes from WM_DROPFILES; index `u32::MAX` asks for the count.
        let count = unsafe { DragQueryFileW(hdrop, u32::MAX, std::ptr::null_mut(), 0) };
        let mut paths = Vec::new();
        for i in 0..count.min(64) {
            let mut buf = [0u16; 1024];
            // SAFETY: `i` < count; the buffer length is passed.
            let n = unsafe { DragQueryFileW(hdrop, i, buf.as_mut_ptr(), 1024) } as usize;
            if n > 0 {
                let p = String::from_utf16_lossy(buf.get(..n).unwrap_or_default());
                paths.push(absolute(std::path::Path::new(&p)));
            }
        }
        // SAFETY: releases the drop handle once.
        unsafe { DragFinish(hdrop) };
        match dropped_file(&paths) {
            Some(file) => self.post_request(open_request(&file.display().to_string(), None)),
            None => crate::app::log(&format!("dropped items hold no Swift file: {paths:?}")),
        }
    }

    /// Puts the IME composition window at the caret of the focused field and keeps the
    /// candidate list from covering it (no-op without a caret or an input context).
    fn place_ime(&self) {
        let Some(f) = &self.frame else {
            return;
        };
        let Some(caret) = f.caret else {
            return;
        };
        let (x, y, w, h) = caret_px(caret, f.scale, f.screen_px, self.strip_px(f.scale));
        // SAFETY: our window; the context is released below.
        let himc = unsafe { ImmGetContext(self.hwnd) };
        if himc.is_null() {
            return;
        }
        let at = POINT { x, y };
        let area = RECT {
            left: x,
            top: y,
            right: x + w,
            bottom: y + h,
        };
        let composition = COMPOSITIONFORM {
            dwStyle: CFS_POINT,
            ptCurrentPos: at,
            rcArea: area,
        };
        let candidates = CANDIDATEFORM {
            dwIndex: 0,
            dwStyle: CFS_EXCLUDE,
            ptCurrentPos: POINT { x, y: y + h },
            rcArea: area,
        };
        // SAFETY: `himc` is our window's input context; the forms are initialised.
        unsafe {
            ImmSetCompositionWindow(himc, &raw const composition);
            ImmSetCandidateWindow(himc, &raw const candidates);
            ImmReleaseContext(self.hwnd, himc);
        }
    }

    fn new_frame(&mut self) -> Option<After> {
        let frame = self.win.frame.lock().ok()?.take()?;
        let title = window_title(
            frame.session,
            frame.key.as_deref(),
            frame.hig,
            frame.voiceover,
        );
        let t = wide(&title);
        // SAFETY: sets our window's title (shown in the taskbar).
        unsafe { SetWindowTextW(self.hwnd, t.as_ptr()) };
        let old = self.size;
        let preview = frame.has_preview;
        self.frame = Some(frame);
        self.present();
        self.place_ime();
        crate::app::timing("first frame presented");
        if preview {
            crate::app::timing("first preview frame presented");
        }
        let mut after = None;
        if !self.shown && !self.hidden {
            self.shown = true;
            after = Some(After::Show);
        } else if old.0 > 0 && old != self.size {
            // Keep the window's top-right corner where it was when the size changes.
            let r = window_rect(self.hwnd);
            let dx = i32::try_from(old.0).unwrap_or(0) - i32::try_from(self.size.0).unwrap_or(0);
            after = Some(After::Move(r.left + dx, r.top));
        }
        after
    }
}

/// The window title: the file and its session (the id agents pass as `session`), the number
/// of HIG findings while the overlay is on and the number of VoiceOver stops while the
/// accessibility inspector is.
pub(crate) fn window_title(
    session: SessionId,
    key: Option<&str>,
    hig: Option<usize>,
    voiceover: Option<usize>,
) -> String {
    let mut t = match key {
        Some(k) => format!("SwiftPeek — {k} [{session}]"),
        None => format!("SwiftPeek [{session}]"),
    };
    if let Some(n) = hig {
        t.push_str(&format!(
            " — HIG: {n} finding{}",
            if n == 1 { "" } else { "s" }
        ));
    }
    if let Some(n) = voiceover {
        t.push_str(&format!(
            " — VoiceOver: {n} stop{}",
            if n == 1 { "" } else { "s" }
        ));
    }
    t
}

fn icon_name(t: Tool, scheme: Scheme, topmost: bool) -> &'static str {
    match t {
        Tool::Previews => "list.bullet",
        Tool::Device => "iphone",
        Tool::Appearance => {
            if scheme == Scheme::Dark {
                "sun.max.fill"
            } else {
                "moon.fill"
            }
        }
        Tool::Reset => "arrow.counterclockwise",
        Tool::Pin => {
            if topmost {
                "pin.fill"
            } else {
                "pin"
            }
        }
        Tool::Copy => "camera",
        Tool::ZoomOut => "minus.magnifyingglass",
        Tool::ZoomIn => "plus.magnifyingglass",
        Tool::Hig => "checklist",
        Tool::Close => "xmark",
    }
}

/// Draws symbol `name` in the square `r`.
pub(crate) fn symbol(items: &mut Vec<Item>, name: &str, r: Rect, color: Color) {
    let Some(sym) = swiftpeek_symbols::resolve(name, false) else {
        return;
    };
    let p = |x: f32, y: f32| Point::new(r.x + x * r.width, r.y + y * r.height);
    let path: Vec<PathEl> = sym
        .glyph
        .elements()
        .map(|e| match e {
            swiftpeek_symbols::El::MoveTo(x, y) => PathEl::MoveTo(p(x, y)),
            swiftpeek_symbols::El::LineTo(x, y) => PathEl::LineTo(p(x, y)),
            swiftpeek_symbols::El::QuadTo(a, b, x, y) => PathEl::QuadTo(p(a, b), p(x, y)),
            swiftpeek_symbols::El::CurveTo(a, b, c, d, x, y) => {
                PathEl::CurveTo(p(a, b), p(c, d), p(x, y))
            }
            swiftpeek_symbols::El::Close => PathEl::Close,
        })
        .collect();
    items.push(Item::Fill {
        shape: Shape::Path(path),
        paint: Paint::Solid(color),
    });
}

/// Builds and runs a popup menu; returns the chosen command.
fn run_menu(
    hwnd: HWND,
    kind: MenuKind,
    x: i32,
    y: i32,
    frame: Option<&WindowFrame>,
    topmost: bool,
) -> usize {
    // SAFETY: creates menus owned by this function and destroyed below (submenus are
    // destroyed with their parent).
    let menu = unsafe { CreatePopupMenu() };
    if menu.is_null() {
        return 0;
    }
    let add = |m, flags: u32, id: usize, text: &str| {
        let t = wide(text);
        // SAFETY: `m` is a menu we created; `t` is NUL-terminated and copied by the call.
        unsafe { AppendMenuW(m, flags, id, t.as_ptr()) };
    };
    let previews = |m| {
        match frame {
            Some(f) if !f.previews.is_empty() => {
                for (i, p) in f.previews.iter().enumerate() {
                    let checked = if f.preview == Some(i) { MF_CHECKED } else { 0 };
                    add(m, MF_STRING | checked, cmd::PREVIEW + i, p);
                }
            }
            _ => add(m, MF_STRING | 0x1, 0, "(no previews)"), // MF_GRAYED
        }
    };
    let devices = |m| {
        for (i, d) in swiftpeek_devices::ALL.iter().enumerate() {
            let checked = if frame.is_some_and(|f| f.device.id == d.id) {
                MF_CHECKED
            } else {
                0
            };
            add(m, MF_STRING | checked, cmd::DEVICE + i, d.name);
        }
    };
    match kind {
        MenuKind::Previews => previews(menu),
        MenuKind::Devices => devices(menu),
        MenuKind::All => {
            // SAFETY: submenus attached to `menu` with MF_POPUP are owned by it.
            let pm = unsafe { CreatePopupMenu() };
            // SAFETY: as above.
            let dm = unsafe { CreatePopupMenu() };
            if !pm.is_null() {
                previews(pm);
                add(menu, MF_POPUP, pm as usize, "Preview");
            }
            if !dm.is_null() {
                devices(dm);
                add(menu, MF_POPUP, dm as usize, "Device");
            }
            let landscape = frame.is_some_and(|f| f.device.is_landscape());
            add(
                menu,
                MF_STRING | if landscape { MF_CHECKED } else { 0 },
                cmd::ROTATE,
                "Landscape\tCtrl+L",
            );
            // SAFETY: as above.
            let tm = unsafe { CreatePopupMenu() };
            if !tm.is_null() {
                for (i, d) in DynamicTypeSize::ALL.iter().enumerate() {
                    let checked = if frame.is_some_and(|f| f.dynamic_type == *d) {
                        MF_CHECKED
                    } else {
                        0
                    };
                    add(tm, MF_STRING | checked, cmd::TEXT_SIZE + i, d.as_str());
                }
                add(menu, MF_POPUP, tm as usize, "Text size (Dynamic Type)");
            }
            // SAFETY: as above.
            let lm = unsafe { CreatePopupMenu() };
            if !lm.is_null() {
                for (i, l) in swiftpeek_runtime::locale::ALL.iter().enumerate() {
                    let checked = if frame.is_some_and(|f| f.locale.id == l.id) {
                        MF_CHECKED
                    } else {
                        0
                    };
                    add(lm, MF_STRING | checked, cmd::LOCALE + i, l.name);
                }
                add(menu, MF_POPUP, lm as usize, "Language (locale)");
            }
            let rtl = frame.is_some_and(|f| f.right_to_left);
            add(
                menu,
                MF_STRING | if rtl { MF_CHECKED } else { 0 },
                cmd::RTL,
                "Right to left",
            );
            let ios26 = frame.is_some_and(|f| f.ios26);
            add(
                menu,
                MF_STRING | if ios26 { MF_CHECKED } else { 0 },
                cmd::THEME,
                "iOS 26 look (Liquid Glass)",
            );
            add(menu, MF_SEPARATOR, 0, "");
            let dark = frame.is_some_and(|f| f.scheme == Scheme::Dark);
            add(
                menu,
                MF_STRING | if dark { MF_CHECKED } else { 0 },
                cmd::DARK,
                "Dark appearance\tCtrl+D",
            );
            add(menu, MF_STRING, cmd::RESET, "Reset state\tCtrl+R");
            add(
                menu,
                MF_STRING | if topmost { MF_CHECKED } else { 0 },
                cmd::TOPMOST,
                "Always on top\tCtrl+T",
            );
            add(menu, MF_STRING, cmd::COPY, "Copy screenshot\tCtrl+C");
            let hig = frame.is_some_and(|f| f.hig.is_some());
            add(
                menu,
                MF_STRING | if hig { MF_CHECKED } else { 0 },
                cmd::HIG,
                "HIG overlay\tCtrl+H",
            );
            let inspector = frame.is_some_and(|f| f.voiceover.is_some());
            add(
                menu,
                MF_STRING | if inspector { MF_CHECKED } else { 0 },
                cmd::INSPECTOR,
                "Accessibility inspector\tCtrl+I",
            );
            add(menu, MF_SEPARATOR, 0, "");
            add(menu, MF_STRING, cmd::ZOOM_IN, "Zoom in\tCtrl++");
            add(menu, MF_STRING, cmd::ZOOM_OUT, "Zoom out\tCtrl+-");
            add(
                menu,
                MF_STRING,
                cmd::ZOOM_RESET,
                "Actual size (fits the screen)\tCtrl+0",
            );
            add(menu, MF_SEPARATOR, 0, "");
            let has_file = frame.is_some_and(|f| f.file.is_some());
            add(
                menu,
                MF_STRING | if has_file { 0 } else { 0x1 }, // MF_GRAYED
                cmd::NEW_WINDOW,
                "New window with this preview\tCtrl+N",
            );
            add(menu, MF_STRING, cmd::CLOSE, "Close window\tCtrl+W");
            add(menu, MF_STRING, cmd::QUIT, "Quit SwiftPeek (all windows)");
        }
    }
    // SAFETY: the window must be foreground for the menu to close properly.
    unsafe { SetForegroundWindow(hwnd) };
    // SAFETY: shows the menu modally and returns the chosen id (TPM_RETURNCMD).
    let id = unsafe {
        TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_RIGHTBUTTON,
            x,
            y,
            0,
            hwnd,
            std::ptr::null(),
        )
    };
    // SAFETY: destroys the menu created above (and its submenus).
    unsafe { DestroyMenu(menu) };
    usize::try_from(id).unwrap_or(0)
}

/// Runs `f` on the state of window `hwnd`; `None` when it is not available (being used by
/// an outer call of the window procedure, or gone).
fn with_ui<R>(hwnd: HWND, f: impl FnOnce(&mut Ui) -> R) -> Option<R> {
    UI.with(|c| {
        c.try_borrow_mut()
            .ok()
            .and_then(|mut uis| uis.iter_mut().find(|u| u.hwnd == hwnd).map(f))
    })
}

/// The rectangles of the other device windows (a new window opens beside them).
fn other_window_rects(hwnd: HWND) -> Vec<RECT> {
    UI.with(|c| {
        c.try_borrow()
            .map(|uis| {
                uis.iter()
                    .filter(|u| u.hwnd != hwnd && u.shown)
                    .map(|u| window_rect(u.hwnd))
                    .collect()
            })
            .unwrap_or_default()
    })
}

fn window_rect(hwnd: HWND) -> RECT {
    let mut r = RECT {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    // SAFETY: reads our window's rectangle.
    unsafe { GetWindowRect(hwnd, &raw mut r) };
    r
}

fn move_window(hwnd: HWND, x: i32, y: i32) {
    // SAFETY: moves our window.
    unsafe {
        SetWindowPos(
            hwnd,
            std::ptr::null_mut(),
            x,
            y,
            0,
            0,
            SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
        )
    };
}

/// First placement: top-right corner of the work area of the window's monitor, left of the
/// other SwiftPeek windows there, zoomed out if the device does not fit its height.
fn place(hwnd: HWND) {
    let work = window_work_area(hwnd);
    let r = window_rect(hwnd);
    let (w, h) = (r.right - r.left, r.bottom - r.top);
    let avail = work.bottom - work.top - 2 * EDGE;
    if h > avail && h > 0 {
        // The next frame (smaller) keeps the top-right corner and is clamped on arrival.
        let ratio = avail as f32 / h as f32;
        with_ui(hwnd, |u| u.set_zoom(u.zoom * ratio));
    }
    with_ui(hwnd, |u| u.work = Some(work));
    let (x, y) = free_spot(w, h, &work, &other_window_rects(hwnd));
    move_window(hwnd, x, y);
}

/// Where a new `w × h` window goes: the top-right corner of `work`, moved left past every
/// window of `others` it would overlap; when the row is full, cascaded 32 px from the last
/// window instead.
pub(crate) fn free_spot(w: i32, h: i32, work: &RECT, others: &[RECT]) -> (i32, i32) {
    let overlaps =
        |x: i32, y: i32, o: &RECT| x < o.right && x + w > o.left && y < o.bottom && y + h > o.top;
    let y = work.top + EDGE;
    let mut x = work.right - w - EDGE;
    let mut guard = 0;
    while let Some(o) = others.iter().find(|o| overlaps(x, y, o)) {
        x = o.left - w - EDGE / 2;
        guard += 1;
        if x < work.left || guard > 64 {
            let last = others
                .last()
                .map_or((work.left, work.top), |o| (o.left, o.top));
            return clamp_to_work(last.0 + 32, last.1 + 32, w, h, work);
        }
    }
    clamp_to_work(x, y, w, h, work)
}

fn do_after(hwnd: HWND, after: Option<After>) {
    match after {
        None => {}
        Some(After::Destroy) => {
            // SAFETY: destroys our own window (WM_DESTROY ends the loop).
            unsafe { DestroyWindow(hwnd) };
        }
        Some(After::Show) => {
            place(hwnd);
            // SAFETY: shows and activates our window.
            unsafe {
                ShowWindow(hwnd, SW_SHOWNORMAL);
                SetForegroundWindow(hwnd);
            }
        }
        Some(After::Topmost(on)) => {
            let z = if on { HWND_TOPMOST } else { HWND_NOTOPMOST };
            // SAFETY: changes the z-order of our window only.
            unsafe {
                SetWindowPos(
                    hwnd,
                    z,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                )
            };
            with_ui(hwnd, Ui::present);
        }
        Some(After::Move(x, y)) => {
            let r = window_rect(hwnd);
            // On the monitor it was fitted to: a window between two monitors that shrinks could
            // be nearer to the other one.
            let work = with_ui(hwnd, |u| u.work.filter(|_| !u.moving))
                .flatten()
                .unwrap_or_else(|| window_work_area(hwnd));
            let (x, y) = clamp_to_work(x, y, r.right - r.left, r.bottom - r.top, &work);
            move_window(hwnd, x, y);
        }
        Some(After::Menu(kind, x, y)) => {
            let state = with_ui(hwnd, |u| (u.frame.clone(), u.topmost));
            let Some((frame, topmost)) = state else {
                return;
            };
            let id = run_menu(hwnd, kind, x, y, frame.as_ref(), topmost);
            if id != 0 {
                let next = with_ui(hwnd, |u| u.command(id)).flatten();
                do_after(hwnd, next);
            }
        }
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let lpu = lp as usize;
    let handled: Option<(LRESULT, Option<After>)> = match msg {
        WM_APP_FRAME => with_ui(hwnd, |u| (0, u.new_frame())),
        WM_APP_SHOW => with_ui(hwnd, |u| {
            u.shown = true;
            (0, Some(After::Show))
        }),
        WM_APP_QUIT => Some((0, Some(After::Destroy))),
        WM_NCHITTEST => with_ui(hwnd, |u| {
            let mut p = POINT {
                x: loword(lpu),
                y: hiword(lpu),
            };
            // SAFETY: converts a screen point to our client coordinates.
            unsafe { ScreenToClient(hwnd, &raw mut p) };
            let strip = u.frame.as_ref().map_or(0, |f| u.strip_px(f.scale)) as i32;
            let hit = if p.y < strip || u.to_screen(p.x, p.y).is_some() {
                HTCLIENT
            } else if u.frame.as_ref().is_some_and(|f| !f.has_preview) && p.y >= strip {
                // The empty screen moves the window too.
                HTCAPTION
            } else {
                HTCAPTION
            };
            (hit as LRESULT, None)
        }),
        WM_NCLBUTTONDBLCLK => Some((0, None)),
        WM_MOUSEMOVE | WM_NCMOUSEMOVE => with_ui(hwnd, |u| {
            let nc = msg == WM_NCMOUSEMOVE;
            let (mut x, mut y) = (loword(lpu), hiword(lpu));
            if nc {
                let mut p = POINT { x, y };
                // SAFETY: converts a screen point to our client coordinates.
                unsafe { ScreenToClient(hwnd, &raw mut p) };
                (x, y) = (p.x, p.y);
            }
            u.track(nc);
            let hot = u.tool_at(x, y).filter(|_| u.down.is_none());
            u.set_hover(true, hot);
            if let Some((dx0, dy0)) = u.down {
                if !u.dragging && ((x - dx0).abs() > TAP_SLOP || (y - dy0).abs() > TAP_SLOP) {
                    u.dragging = true;
                    if let Some(p) = u.to_screen(dx0, dy0) {
                        u.touch_last = Some(p);
                        let held = u.down_at.map_or(0.0, |t| t.elapsed().as_secs_f64());
                        u.post_input(Input::TouchBegin { at: p, held });
                    }
                }
                if u.dragging
                    && let Some(p) = u.to_screen(x, y)
                {
                    u.touch_last = Some(p);
                }
                u.set_touch(Some((x, y)));
                if u.dragging {
                    let s = u.frame.as_ref().map_or(1.0, |f| f.scale);
                    let from = Point::new(u.last.0 as f32 / s, u.last.1 as f32 / s);
                    let to = Point::new(x as f32 / s, y as f32 / s);
                    u.last = (x, y);
                    queue_drag(&u.app, &u.win, from, to);
                }
            }
            (0, None)
        }),
        WM_MOUSELEAVE | WM_NCMOUSELEAVE => with_ui(hwnd, |u| {
            u.tracking = false;
            let mut p = POINT { x: 0, y: 0 };
            // SAFETY: reads the cursor position and asks which window is under it.
            let over = unsafe {
                GetCursorPos(&raw mut p);
                windows_sys::Win32::UI::WindowsAndMessaging::WindowFromPoint(p) == hwnd
            };
            if !over {
                u.set_hover(false, None);
            }
            (0, None)
        }),
        WM_LBUTTONDOWN => with_ui(hwnd, |u| {
            let (x, y) = (loword(lpu), hiword(lpu));
            if let Some(t) = u.tool_at(x, y).filter(|_| u.hover) {
                return (0, u.tool(t, x, y));
            }
            if u.to_screen(x, y).is_some() {
                u.down = Some((x, y));
                u.down_at = Some(std::time::Instant::now());
                u.dragging = false;
                u.last = (x, y);
                // SAFETY: captures the mouse for our window during the press.
                unsafe { SetCapture(hwnd) };
                u.set_touch(Some((x, y)));
            }
            (0, None)
        }),
        WM_LBUTTONUP => with_ui(hwnd, |u| {
            let dragged = u.dragging;
            if let Some(((x, y), held)) = u.end_press() {
                // SAFETY: releases the capture taken on button down.
                unsafe { ReleaseCapture() };
                if !dragged && let Some(p) = u.to_screen(x, y) {
                    u.post_input(if held >= LONG_PRESS_S {
                        Input::LongPress {
                            at: p,
                            seconds: held,
                        }
                    } else {
                        Input::Tap(p)
                    });
                }
                u.dragging = false;
            }
            (0, None)
        }),
        // The mouse was taken away during a press (Alt+Tab, a menu, another app): the touch
        // ends where it was. Our own `ReleaseCapture` comes after `end_press`.
        WM_CAPTURECHANGED => with_ui(hwnd, |u| {
            u.end_press();
            u.dragging = false;
            (0, None)
        }),
        WM_TIMER if wp == MESSAGE_TIMER => with_ui(hwnd, |u| {
            // SAFETY: ends the timer of `show_message`.
            unsafe { KillTimer(hwnd, MESSAGE_TIMER) };
            u.message = None;
            u.present();
            (0, None)
        }),
        WM_ENTERSIZEMOVE => with_ui(hwnd, |u| {
            u.moving = true;
            (0, None)
        }),
        WM_EXITSIZEMOVE => with_ui(hwnd, |u| {
            u.moving = false;
            u.monitor_check();
            (0, None)
        }),
        // Moved without a drag (Win+Shift+arrow, a monitor unplugged), or a monitor changed.
        WM_MOVE | WM_DISPLAYCHANGE => with_ui(hwnd, |u| {
            u.monitor_check();
            (0, None)
        }),
        WM_MOUSEWHEEL | WM_MOUSEHWHEEL => with_ui(hwnd, |u| {
            let delta = hiword(wp) as f32 / 120.0;
            // `MK_CONTROL` in the message: the modifier state when the wheel turned (the
            // thread's key state can lag behind injected or remote input).
            const MK_CONTROL: usize = 0x0008;
            if msg == WM_MOUSEWHEEL && (wp & MK_CONTROL != 0 || ctrl()) {
                let z = if delta > 0.0 {
                    u.zoom * ZOOM_STEP
                } else {
                    u.zoom / ZOOM_STEP
                };
                u.set_zoom(z);
                return (0, None);
            }
            let mut p = POINT {
                x: loword(lpu),
                y: hiword(lpu),
            };
            // SAFETY: wheel positions are in screen coordinates; converts to client.
            unsafe { ScreenToClient(hwnd, &raw mut p) };
            if let Some(at) = u.to_screen(p.x, p.y) {
                let (dx, dy) = if msg == WM_MOUSEWHEEL {
                    (0.0, -delta * WHEEL_STEP)
                } else {
                    (delta * WHEEL_STEP, 0.0)
                };
                u.post_input(Input::Wheel { at, dx, dy });
            }
            (0, None)
        }),
        WM_KEYDOWN => with_ui(hwnd, |u| (0, u.key(u16::try_from(wp).unwrap_or(0)))),
        WM_IME_STARTCOMPOSITION => {
            with_ui(hwnd, |u| u.place_ime());
            // Default processing opens the composition window where `place_ime` put it.
            None
        }
        WM_CHAR => with_ui(hwnd, |u| {
            u.char(u16::try_from(wp & 0xffff).unwrap_or(0));
            (0, None)
        }),
        WM_CONTEXTMENU => {
            let (mut x, mut y) = (loword(lpu), hiword(lpu));
            if x == -1 && y == -1 {
                let mut p = POINT { x: 0, y: 0 };
                // SAFETY: reads the cursor position.
                unsafe { GetCursorPos(&raw mut p) };
                (x, y) = (p.x, p.y);
            }
            Some((0, Some(After::Menu(MenuKind::All, x, y))))
        }
        WM_DROPFILES => with_ui(hwnd, |u| {
            u.drop_files(wp as HDROP);
            (0, None)
        }),
        WM_DPICHANGED => with_ui(hwnd, |u| {
            u.dpi = u32::try_from(wp & 0xffff).unwrap_or(96).max(48);
            // SAFETY: WM_DPICHANGED's lParam points to the suggested window RECT.
            let r = unsafe { *(lp as *const RECT) };
            if u.work.is_some() && !u.moving {
                u.fit_to(window_work_area(hwnd));
            }
            u.rescale();
            (0, Some(After::Move(r.left, r.top)))
        }),
        WM_DESTROY => {
            window_destroyed(hwnd);
            Some((0, None))
        }
        _ => None,
    };
    match handled {
        Some((r, after)) => {
            do_after(hwnd, after);
            r
        }
        // SAFETY: default processing of a message of our window.
        None => unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
    }
}

/// A device window is gone: forgets it; when the person closed it, its session is closed
/// too and the last such window quits the app.
fn window_destroyed(hwnd: HWND) {
    let Some(ui) = UI.with(|c| {
        let mut uis = c.try_borrow_mut().ok()?;
        let i = uis.iter().position(|u| u.hwnd == hwnd)?;
        Some(uis.remove(i))
    }) else {
        return;
    };
    let session = ui.win.session;
    ui.win.hwnd.store(0, Ordering::Release);
    if let Ok(mut ws) = ui.app.shared.windows.lock() {
        ws.retain(|w| w.session != session);
    }
    if !ui.closed_by_user {
        return;
    }
    let left = UI.with(|c| c.try_borrow().map_or(1, |uis| uis.len()));
    if left == 0 {
        // SAFETY: ends this thread's message loop.
        unsafe { PostQuitMessage(0) };
        return;
    }
    CONTROLLER.with(|c| {
        if let Ok(mut c) = c.try_borrow_mut()
            && let Some(c) = c.as_mut()
        {
            c.closing.push(session);
        }
    });
    ui.app.engine.post(move |e: &mut Engine| {
        e.close_session(session);
    });
}

/// Queues a drag, merged with the one not yet applied.
fn queue_drag(app: &Arc<App>, win: &Arc<WinShared>, from: Point, to: Point) {
    let Ok(mut slot) = win.drag.lock() else {
        return;
    };
    let pending = slot.is_some();
    *slot = Some(match *slot {
        Some((f, _)) => (f, to),
        None => (from, to),
    });
    drop(slot);
    if pending {
        return;
    }
    let win = Arc::clone(win);
    app.engine.post(move |e: &mut Engine| {
        let d = win.drag.lock().ok().and_then(|mut s| s.take());
        if let Some((from, to)) = d {
            // Window pixels → screen points happen on the UI side; here `from` / `to` are
            // window points, converted with the screen origin of the current frame.
            let origin = screen_origin(e, win.session);
            let _ = e.input_to(
                win.session,
                Input::Drag {
                    from: Point::new(from.x - origin.x, from.y - origin.y),
                    to: Point::new(to.x - origin.x, to.y - origin.y),
                },
            );
        }
    });
}

/// The screen's origin in window points (device frame plus toolbar strip) of `session`'s
/// window.
fn screen_origin(e: &Engine, session: SessionId) -> Point {
    let device = e
        .view_of(session)
        .map_or_else(swiftpeek_devices::default_device, |v| v.device);
    let g = swiftpeek_runtime::bezel::geometry(device);
    Point::new(g.screen.x, g.screen.y + TOOLBAR)
}
