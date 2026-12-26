//! Keyboard shortcuts. The page has the keyboard most of the time and the toolbar the rest, so
//! `engine` asks here before a page gets a key, and `watch` does the same for the window.

use windows::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, WPARAM},
    UI::{
        Input::KeyboardAndMouse::{
            GetKeyState, VIRTUAL_KEY, VK_0, VK_A, VK_ADD, VK_APPS, VK_CONTROL, VK_D, VK_F, VK_F3,
            VK_F5, VK_F6, VK_F9, VK_F10, VK_F11, VK_F12, VK_H, VK_HOME, VK_I, VK_J, VK_L, VK_LEFT,
            VK_MENU, VK_N, VK_NUMPAD0, VK_O, VK_OEM_MINUS, VK_OEM_PLUS, VK_P, VK_R, VK_RIGHT, VK_S,
            VK_SHIFT, VK_SUBTRACT, VK_T, VK_TAB, VK_W,
        },
        Shell::{DefSubclassProc, SetWindowSubclass},
        WindowsAndMessaging::{
            SC_KEYMENU, WM_KEYDOWN, WM_NCDESTROY, WM_SYSCHAR, WM_SYSCOMMAND, WM_SYSKEYDOWN,
        },
    },
};

use crate::{address::HOME, toolbar::Command};

type Run = Box<dyn Fn(Command)>;

/// Runs the shortcut for a key that went down. Returns whether there is one, and so nobody else
/// should get the key.
pub fn press(key: u32, repeat: bool, run: &dyn Fn(Command)) -> bool {
    let down = |key: VIRTUAL_KEY| unsafe { GetKeyState(key.0.into()) } < 0;
    let command = find(
        VIRTUAL_KEY(key as u16),
        down(VK_CONTROL),
        down(VK_SHIFT),
        down(VK_MENU),
    );
    let found = command.is_some();
    // Holding Ctrl+W must not close every tab.
    if let Some(command) = command.filter(|_| !repeat) {
        run(command);
    }
    found
}

fn find(key: VIRTUAL_KEY, ctrl: bool, shift: bool, alt: bool) -> Option<Command> {
    // Ctrl and Alt together are AltGr, which types characters.
    Some(match (key, ctrl, shift, alt) {
        (VK_T, true, false, false) => Command::NewTab,
        (VK_W, true, false, false) => Command::CloseActive,
        (VK_L, true, false, false) => Command::EditAddress,
        (VK_TAB, true, false, false) => Command::NextTab,
        (VK_TAB, true, true, false) => Command::PreviousTab,
        (VK_R, true, false, false) | (VK_F5, false, false, false) => Command::Reload,
        (VK_F6, false, false, false) => Command::NextPart,
        (VK_T, true, true, false) => Command::Reopen,
        (VK_N, true, false, false) => Command::NewWindow,
        (VK_N, true, true, false) => Command::NewPrivateWindow,
        (VK_A, true, true, false) => Command::OpenTabs,
        (VK_D, true, false, false) => Command::Bookmark,
        (VK_O, true, true, false) => Command::Library("bookmarks"),
        (VK_H, true, false, false) => Command::Library("history"),
        (VK_J, true, false, false) => Command::Library("downloads"),
        (VK_HOME, false, false, true) => Command::Open(HOME.into()),
        (VK_F, false, false, true) => Command::Menu,
        (VK_F, true, false, false) => Command::Find,
        (VK_F3, false, _, false) => Command::FindNext(!shift),
        // Plus needs Shift on some keyboards.
        (VK_OEM_PLUS | VK_ADD, true, _, false) => Command::Zoom(1),
        (VK_OEM_MINUS | VK_SUBTRACT, true, false, false) => Command::Zoom(-1),
        (VK_0 | VK_NUMPAD0, true, false, false) => Command::Zoom(0),
        (VK_S, true, false, false) => Command::Save,
        (VK_P, true, false, false) => Command::Print,
        (VK_F9, false, false, false) => Command::Reader,
        (VK_F11, false, false, false) => Command::FullScreen,
        (VK_F12, false, false, false) | (VK_I, true, true, false) => Command::DeveloperTools,
        (VK_LEFT, false, false, true) => Command::Back,
        (VK_RIGHT, false, false, true) => Command::Forward,
        _ => return None,
    })
}

/// Catches shortcuts pressed while the window itself has the keyboard.
pub fn watch(window: HWND, run: impl Fn(Command) + 'static) {
    let run: *mut Run = Box::into_raw(Box::new(Box::new(run)));
    // SAFETY: `run` lives until the window is destroyed.
    if !unsafe { SetWindowSubclass(window, Some(on_message), 1, run as usize) }.as_bool() {
        eprintln!("shortcuts will not work in the toolbar");
    }
}

unsafe extern "system" fn on_message(
    window: HWND,
    message: u32,
    w: WPARAM,
    l: LPARAM,
    _: usize,
    run: usize,
) -> LRESULT {
    let run = run as *mut Run;
    if matches!(message, WM_KEYDOWN | WM_SYSKEYDOWN) {
        let repeat = l.0 & (1 << 30) != 0;
        // Only here, as pages have a menu of their own.
        let shift = unsafe { GetKeyState(VK_SHIFT.0.into()) } < 0;
        let key = VIRTUAL_KEY(w.0 as u16);
        if key == VK_APPS || key == VK_F10 && shift {
            // SAFETY: freed only below, with the last message of the window.
            (unsafe { &*run })(Command::ContextMenu);
            return LRESULT(0);
        }
        // SAFETY: freed only below, with the last message of the window.
        if press(w.0 as u32, repeat, unsafe { &*run }) {
            return LRESULT(0);
        }
    }
    // Alt with a letter would beep, and releasing Alt after a shortcut would open the system menu.
    // Alt+Space still does.
    let space = b' ' as usize;
    if message == WM_SYSCHAR && w.0 != space
        || message == WM_SYSCOMMAND && w.0 as u32 & 0xFFF0 == SC_KEYMENU && l.0 == 0
    {
        return LRESULT(0);
    }
    let result = unsafe { DefSubclassProc(window, message, w, l) };
    if message == WM_NCDESTROY {
        drop(unsafe { Box::from_raw(run) });
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn modifiers_must_match() {
        assert_eq!(find(VK_T, true, false, false), Some(Command::NewTab));
        assert_eq!(find(VK_T, false, false, false), None, "typing a t");
        assert_eq!(find(VK_T, true, false, true), None, "AltGr+T");
        assert_eq!(find(VK_TAB, false, false, false), None);
        assert_eq!(find(VK_TAB, true, true, false), Some(Command::PreviousTab));
        assert_eq!(find(VK_LEFT, true, false, false), None, "moves by a word");
        assert_eq!(find(VK_LEFT, false, false, true), Some(Command::Back));
        assert_eq!(find(VK_T, true, true, false), Some(Command::Reopen));
        assert_eq!(find(VK_F, false, false, false), None, "typing an f");
        let previous = Some(Command::FindNext(false));
        assert_eq!(find(VK_F3, false, true, false), previous);
    }
}
