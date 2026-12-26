//! Puts the toolbar where the title bar was. Windows still handles dragging, resizing, snapping and
//! the system menu; the caption buttons are drawn by `toolbar` in their usual places.

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

use rust_glass::{Rect, Vec2, vec2};
use windows::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
    Graphics::Gdi::{
        ClientToScreen, GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow,
        ScreenToClient,
    },
    System::LibraryLoader::GetModuleHandleW,
    UI::{
        Controls::WM_MOUSELEAVE,
        HiDpi::{GetDpiForWindow, GetSystemMetricsForDpi},
        Input::KeyboardAndMouse::{TME_LEAVE, TME_NONCLIENT, TRACKMOUSEEVENT, TrackMouseEvent},
        Shell::{DefSubclassProc, SetWindowSubclass},
        WindowsAndMessaging::{
            GWL_STYLE, GetClientRect, GetWindowLongW, GetWindowPlacement, GetWindowRect, HTCAPTION,
            HTCLIENT, HTCLOSE, HTMAXBUTTON, HTMINBUTTON, HTTOP, ICON_BIG, ICON_SMALL, IMAGE_ICON,
            IsZoomed, LR_DEFAULTCOLOR, LoadImageW, NCCALCSIZE_PARAMS, PostMessageW, SC_CLOSE,
            SC_MAXIMIZE, SC_MINIMIZE, SC_RESTORE, SM_CXICON, SM_CXPADDEDBORDER, SM_CXSMICON,
            SM_CYSIZEFRAME, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER,
            SendMessageW, SetWindowLongW, SetWindowPlacement, SetWindowPos, WINDOWPLACEMENT,
            WM_DWMCOLORIZATIONCOLORCHANGED, WM_MBUTTONUP, WM_MOUSEMOVE, WM_NCACTIVATE,
            WM_NCCALCSIZE, WM_NCDESTROY, WM_NCHITTEST, WM_NCLBUTTONDBLCLK, WM_NCLBUTTONDOWN,
            WM_NCLBUTTONUP, WM_NCMOUSELEAVE, WM_NCMOUSEMOVE, WM_NCRBUTTONUP, WM_SETICON,
            WM_SETTINGCHANGE, WM_SYSCOLORCHANGE, WM_SYSCOMMAND, WS_MAXIMIZE, WS_OVERLAPPEDWINDOW,
        },
    },
};
use windows::core::PCWSTR;

use crate::toolbar::{BAR, CAPTION_BUTTON};

/// What the caption buttons look like now. Buttons count from the left.
#[derive(Clone, Copy, Default, PartialEq)]
pub struct Caption {
    pub hovered: Option<usize>,
    pub pressed: Option<usize>,
    pub active: bool,
    pub maximized: bool,
    pub full_screen: bool,
}

pub struct Titlebar {
    caption: Cell<Caption>,
    /// Where the toolbar reacts to clicks, in points. The rest of it moves the window.
    pub targets: RefCell<Vec<Rect>>,
    /// Set when the theme, accent or another system setting changed.
    pub settings_changed: Cell<bool>,
    /// Where the middle button was clicked, in points. The window itself does not report it.
    pub middle_click: Cell<Option<Vec2>>,
    /// Empty space was pressed (`false`) or right-clicked (`true`).
    pub chrome_click: Cell<Option<bool>>,
    /// The style and place of the window from before full screen.
    windowed: Cell<Option<(i32, WINDOWPLACEMENT)>>,
    window: HWND,
    wake: Box<dyn Fn()>,
}

/// Shows the icon of the program in the task bar and when switching windows.
fn show_icon(window: HWND) {
    // SAFETY: the icon is never freed, and the program has only this window.
    unsafe {
        let program = GetModuleHandleW(None).unwrap_or_default().into();
        let dpi = GetDpiForWindow(window);
        for (kind, size) in [(ICON_SMALL, SM_CXSMICON), (ICON_BIG, SM_CXICON)] {
            let size = GetSystemMetricsForDpi(size, dpi);
            // `build.rs` gives it the number 1.
            let name = PCWSTR(1 as _);
            match LoadImageW(Some(program), name, IMAGE_ICON, size, size, LR_DEFAULTCOLOR) {
                Ok(icon) => {
                    let (kind, icon) = (WPARAM(kind as usize), LPARAM(icon.0 as isize));
                    SendMessageW(window, WM_SETICON, Some(kind), Some(icon));
                }
                Err(error) => eprintln!("{error}"),
            }
        }
    }
}

impl Titlebar {
    pub fn attach(window: HWND, wake: impl Fn() + 'static) -> Rc<Self> {
        let titlebar = Rc::new(Self {
            caption: Cell::default(),
            targets: RefCell::default(),
            settings_changed: Cell::new(false),
            middle_click: Cell::default(),
            chrome_click: Cell::default(),
            windowed: Cell::default(),
            window,
            wake: Box::new(wake),
        });
        let state = Rc::into_raw(titlebar.clone()) as usize;
        // SAFETY: the reference given here is released with the last message of the window.
        unsafe {
            if !SetWindowSubclass(window, Some(on_message), 2, state).as_bool() {
                eprintln!("the toolbar cannot replace the title bar");
            }
            // Makes Windows ask for the size of the title bar again. The window gets that much
            // lower, as drawing at another size would mean to set up the graphics twice.
            let (mut outer, mut client) = (RECT::default(), POINT::default());
            let _ = GetWindowRect(window, &mut outer);
            let _ = ClientToScreen(window, &mut client);
            let (width, height) = (outer.right - outer.left, outer.bottom - client.y);
            let flags = SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE;
            let _ = SetWindowPos(window, None, 0, 0, width, height, flags);
        }
        show_icon(window);
        titlebar
    }

    pub fn caption(&self) -> Caption {
        let full_screen = self.full_screen();
        Caption {
            maximized: full_screen || unsafe { IsZoomed(self.window) }.as_bool(),
            full_screen,
            ..self.caption.get()
        }
    }

    pub fn full_screen(&self) -> bool {
        self.windowed.get().is_some()
    }

    pub fn toggle_full_screen(&self) {
        let window = self.window;
        // A failure leaves the window as it is, which the user sees.
        unsafe {
            if let Some((style, place)) = self.windowed.take() {
                // Placing the window maximizes it again if it was.
                SetWindowLongW(window, GWL_STYLE, style & !(WS_MAXIMIZE.0 as i32));
                let _ = SetWindowPlacement(window, &place);
                let keep = SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_FRAMECHANGED;
                let _ = SetWindowPos(window, None, 0, 0, 0, 0, keep);
                return;
            }
            let mut place = WINDOWPLACEMENT {
                length: size_of::<WINDOWPLACEMENT>() as u32,
                ..Default::default()
            };
            let mut monitor = MONITORINFO {
                cbSize: size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            let on = MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST);
            if GetWindowPlacement(window, &mut place).is_err()
                || !GetMonitorInfoW(on, &mut monitor).as_bool()
            {
                return;
            }
            let style = GetWindowLongW(window, GWL_STYLE);
            self.windowed.set(Some((style, place)));
            let frame = (WS_OVERLAPPEDWINDOW | WS_MAXIMIZE).0 as i32;
            SetWindowLongW(window, GWL_STYLE, style & !frame);
            let r = monitor.rcMonitor;
            let (width, height) = (r.right - r.left, r.bottom - r.top);
            let flags = SWP_NOZORDER | SWP_FRAMECHANGED;
            let _ = SetWindowPos(window, None, r.left, r.top, width, height, flags);
        }
    }

    fn change(&self, change: impl FnOnce(&mut Caption)) {
        let mut caption = self.caption.get();
        change(&mut caption);
        if caption != self.caption.replace(caption) {
            (self.wake)();
        }
    }

    fn points(&self, pixels: i32) -> f32 {
        pixels as f32 * 96.0 / unsafe { GetDpiForWindow(self.window) } as f32
    }

    fn hit(&self, screen: LPARAM) -> u32 {
        let mut at = POINT {
            x: screen.0 as i16 as i32,
            y: (screen.0 >> 16) as i16 as i32,
        };
        let mut client = Default::default();
        unsafe {
            let _ = ScreenToClient(self.window, &mut at);
            let _ = GetClientRect(self.window, &mut client);
        }
        let points = |pixels| self.points(pixels);
        let (x, y) = (points(at.x), points(at.y));
        if y >= BAR {
            return HTCLIENT;
        }
        if y < 4.0 && !self.full_screen() && !unsafe { IsZoomed(self.window) }.as_bool() {
            return HTTOP;
        }
        let button = ((points(client.right) - x) / CAPTION_BUTTON).floor();
        match button as i32 {
            0 => HTCLOSE,
            1 => HTMAXBUTTON,
            2 => HTMINBUTTON,
            _ if self.targets.borrow().iter().any(|r| r.contains(vec2(x, y))) => HTCLIENT,
            _ if self.full_screen() => HTCLIENT,
            _ => HTCAPTION,
        }
    }
}

fn button(hit: WPARAM) -> Option<usize> {
    [HTMINBUTTON, HTMAXBUTTON, HTCLOSE]
        .iter()
        .position(|b| *b as usize == hit.0)
}

unsafe extern "system" fn on_message(
    window: HWND,
    message: u32,
    w: WPARAM,
    l: LPARAM,
    _: usize,
    state: usize,
) -> LRESULT {
    let state = state as *const Titlebar;
    // SAFETY: released only below, with the last message of the window.
    let titlebar = unsafe { &*state };
    let default = || unsafe { DefSubclassProc(window, message, w, l) };
    match message {
        WM_NCCALCSIZE if w.0 != 0 => {
            // SAFETY: Windows passes this structure when `w` is set.
            let area = unsafe { &mut (*(l.0 as *mut NCCALCSIZE_PARAMS)).rgrc[0] };
            let top = area.top;
            let result = default();
            area.top = top;
            // The border of a maximized window lies outside the screen.
            if unsafe { IsZoomed(window) }.as_bool() {
                let dpi = unsafe { GetDpiForWindow(window) };
                area.top += [SM_CYSIZEFRAME, SM_CXPADDEDBORDER]
                    .map(|metric| unsafe { GetSystemMetricsForDpi(metric, dpi) })
                    .iter()
                    .sum::<i32>();
            }
            return result;
        }
        WM_NCHITTEST => {
            let hit = default();
            return if hit.0 == HTCLIENT as isize {
                LRESULT(titlebar.hit(l) as isize)
            } else {
                hit
            };
        }
        WM_NCACTIVATE => titlebar.change(|c| c.active = w.0 != 0),
        WM_NCMOUSEMOVE => {
            let mut track = TRACKMOUSEEVENT {
                cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE | TME_NONCLIENT,
                hwndTrack: window,
                dwHoverTime: 0,
            };
            let _ = unsafe { TrackMouseEvent(&mut track) };
            titlebar.change(|c| c.hovered = button(w));
        }
        WM_NCMOUSELEAVE | WM_MOUSEMOVE | WM_MOUSELEAVE => titlebar.change(|c| {
            c.hovered = None;
            c.pressed = None;
        }),
        // Windows would draw its own buttons for these.
        WM_NCLBUTTONDOWN | WM_NCLBUTTONDBLCLK if button(w).is_some() => {
            titlebar.change(|c| c.pressed = button(w));
            return LRESULT(0);
        }
        WM_NCLBUTTONUP if button(w).is_some() => {
            let caption = titlebar.caption();
            titlebar.change(|c| c.pressed = None);
            if caption.pressed == button(w) {
                if button(w) == Some(1) && caption.full_screen {
                    titlebar.toggle_full_screen();
                    return LRESULT(0);
                }
                let command = match button(w) {
                    Some(0) => SC_MINIMIZE,
                    Some(1) if caption.maximized => SC_RESTORE,
                    Some(1) => SC_MAXIMIZE,
                    _ => SC_CLOSE,
                };
                let command = WPARAM(command as usize);
                let _ = unsafe { PostMessageW(Some(window), WM_SYSCOMMAND, command, l) };
            }
            return LRESULT(0);
        }
        WM_NCLBUTTONDOWN => {
            titlebar.chrome_click.set(Some(false));
            (titlebar.wake)();
        }
        // The browser menu instead of the system menu, which Alt+Space opens.
        WM_NCRBUTTONUP if w.0 == HTCAPTION as usize => {
            titlebar.chrome_click.set(Some(true));
            (titlebar.wake)();
            return LRESULT(0);
        }
        WM_MBUTTONUP => {
            let [x, y] = [l.0, l.0 >> 16].map(|v| titlebar.points(v as i16 as i32));
            titlebar.middle_click.set(Some(vec2(x, y)));
            (titlebar.wake)();
        }
        WM_SETTINGCHANGE | WM_SYSCOLORCHANGE | WM_DWMCOLORIZATIONCOLORCHANGED => {
            titlebar.settings_changed.set(true);
            (titlebar.wake)();
        }
        WM_NCDESTROY => {
            let result = default();
            drop(unsafe { Rc::from_raw(state) });
            return result;
        }
        _ => {}
    }
    default()
}
