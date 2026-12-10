//! Real pointer and key events for an automated browser that runs on a
//! display of its own (headless mode, which is an X server).
//!
//! The events go through the X Test extension, so the engine receives
//! them as it receives a person's: pages see trusted events, `:hover`
//! applies and a click counts as a user gesture. The libraries are loaded
//! at run time; where they are missing, or the display is not X11, the
//! browser falls back to events made by a script in the page.
//!
//! This moves the display's one pointer. It is used only on a display
//! that nobody else uses.

use gtk4::prelude::*;
use std::ffi::{CString, c_char, c_int, c_uint, c_ulong, c_void};

type Display = *mut c_void;
type Window = c_ulong;

/// The functions of libX11 and libXtst that are used.
struct Functions {
    close_display: unsafe extern "C" fn(Display) -> c_int,
    default_root_window: unsafe extern "C" fn(Display) -> Window,
    translate_coordinates: unsafe extern "C" fn(
        Display,
        Window,
        Window,
        c_int,
        c_int,
        *mut c_int,
        *mut c_int,
        *mut Window,
    ) -> c_int,
    set_input_focus: unsafe extern "C" fn(Display, Window, c_int, c_ulong) -> c_int,
    string_to_keysym: unsafe extern "C" fn(*const c_char) -> c_ulong,
    keysym_to_keycode: unsafe extern "C" fn(Display, c_ulong) -> u8,
    keycode_to_keysym: unsafe extern "C" fn(Display, u8, c_int, c_int) -> c_ulong,
    sync: unsafe extern "C" fn(Display, c_int) -> c_int,
    fake_motion: unsafe extern "C" fn(Display, c_int, c_int, c_int, c_ulong) -> c_int,
    fake_button: unsafe extern "C" fn(Display, c_uint, c_int, c_ulong) -> c_int,
    fake_key: unsafe extern "C" fn(Display, c_uint, c_int, c_ulong) -> c_int,
    display_keycodes: unsafe extern "C" fn(Display, *mut c_int, *mut c_int) -> c_int,
    get_keyboard_mapping: unsafe extern "C" fn(Display, u8, c_int, *mut c_int) -> *mut c_ulong,
    change_keyboard_mapping:
        unsafe extern "C" fn(Display, c_int, c_int, *const c_ulong, c_int) -> c_int,
    free: unsafe extern "C" fn(*mut c_void) -> c_int,
}

/// A connection to the X server for sending input.
pub struct XInput {
    display: Display,
    functions: Functions,
    /// A key code the keyboard leaves free, for a character it has no key
    /// for: the code gets that character for one key press. None when
    /// every code is taken; looked for once.
    spare: std::cell::OnceCell<Option<u8>>,
}

/// Looks a function up in a loaded library.
///
/// # Safety
///
/// `T` must be the function pointer type of the C function `name`.
unsafe fn symbol<T: Copy>(library: *mut c_void, name: &str) -> Option<T> {
    let name = CString::new(name).ok()?;
    // SAFETY: `library` is a handle from `dlopen` and `name` is a C string.
    let pointer = unsafe { libc::dlsym(library, name.as_ptr()) };
    if pointer.is_null() {
        return None;
    }
    // SAFETY: a non-null symbol address is a function pointer, and the
    // caller names its type.
    Some(unsafe { std::mem::transmute_copy::<*mut c_void, T>(&pointer) })
}

fn library(name: &str) -> Option<*mut c_void> {
    let name = CString::new(name).ok()?;
    // SAFETY: `name` is a C string; the libraries are the system's own.
    let handle = unsafe { libc::dlopen(name.as_ptr(), libc::RTLD_NOW | libc::RTLD_GLOBAL) };
    (!handle.is_null()).then_some(handle)
}

impl XInput {
    /// Connects to the X display GTK uses. `None` when the display is not
    /// X11 or the libraries are missing.
    pub fn open() -> Option<Self> {
        let is_x11 = gtk4::gdk::Display::default()
            .is_some_and(|display| display.type_().name() == "GdkX11Display");
        if !is_x11 {
            return None;
        }
        let (x11, xtst) = (library("libX11.so.6")?, library("libXtst.so.6")?);
        // SAFETY: each name is looked up with the type of its C declaration
        // in Xlib.h and XTest.h.
        let (open_display, functions) = unsafe {
            (
                symbol::<unsafe extern "C" fn(*const c_char) -> Display>(x11, "XOpenDisplay")?,
                Functions {
                    close_display: symbol(x11, "XCloseDisplay")?,
                    default_root_window: symbol(x11, "XDefaultRootWindow")?,
                    translate_coordinates: symbol(x11, "XTranslateCoordinates")?,
                    set_input_focus: symbol(x11, "XSetInputFocus")?,
                    string_to_keysym: symbol(x11, "XStringToKeysym")?,
                    keysym_to_keycode: symbol(x11, "XKeysymToKeycode")?,
                    keycode_to_keysym: symbol(x11, "XkbKeycodeToKeysym")?,
                    sync: symbol(x11, "XSync")?,
                    fake_motion: symbol(xtst, "XTestFakeMotionEvent")?,
                    fake_button: symbol(xtst, "XTestFakeButtonEvent")?,
                    fake_key: symbol(xtst, "XTestFakeKeyEvent")?,
                    display_keycodes: symbol(x11, "XDisplayKeycodes")?,
                    get_keyboard_mapping: symbol(x11, "XGetKeyboardMapping")?,
                    change_keyboard_mapping: symbol(x11, "XChangeKeyboardMapping")?,
                    free: symbol(x11, "XFree")?,
                },
            )
        };
        // SAFETY: a null name means the display of the environment.
        let display = unsafe { open_display(std::ptr::null()) };
        (!display.is_null()).then_some(Self {
            display,
            functions,
            spare: std::cell::OnceCell::new(),
        })
    }

    fn sync(&self) {
        // SAFETY: `display` is open until `self` is dropped.
        unsafe { (self.functions.sync)(self.display, 0) };
    }

    /// Moves the pointer to a place on the screen.
    pub fn move_to(&self, x: i32, y: i32) {
        // SAFETY: as above; screen -1 is the pointer's own screen.
        unsafe { (self.functions.fake_motion)(self.display, -1, x, y, 0) };
        self.sync();
    }

    /// Presses or releases a pointer button (1 is the main one).
    pub fn button(&self, button: u32, press: bool) {
        // SAFETY: as above.
        unsafe { (self.functions.fake_button)(self.display, button, c_int::from(press), 0) };
        self.sync();
    }

    /// Gives the keyboard to the window at a place on the screen.
    pub fn focus_at(&self, x: i32, y: i32) {
        let (mut child, mut dx, mut dy) = (0, 0, 0);
        // SAFETY: every out pointer is a valid local.
        unsafe {
            let root = (self.functions.default_root_window)(self.display);
            let found = (self.functions.translate_coordinates)(
                self.display,
                root,
                root,
                x,
                y,
                &mut dx,
                &mut dy,
                &mut child,
            );
            if found != 0 && child != 0 {
                // RevertToParent, CurrentTime.
                (self.functions.set_input_focus)(self.display, child, 2, 0);
            }
        }
        self.sync();
    }

    /// Whether the keyboard has a key with this X name.
    pub fn has_key(&self, name: &str) -> bool {
        self.keycode(name).is_some()
    }

    /// Whether a key with this X name can be typed: the keyboard has it,
    /// or a free key code can be given it.
    pub fn can_type(&self, name: &str) -> bool {
        self.has_key(name) || (self.keysym(name).is_some() && self.spare_code().is_some())
    }

    fn keysym(&self, name: &str) -> Option<c_ulong> {
        let name = CString::new(name).ok()?;
        // SAFETY: `name` is a C string.
        let keysym = unsafe { (self.functions.string_to_keysym)(name.as_ptr()) };
        (keysym != 0).then_some(keysym)
    }

    /// A key code with no symbol on it, the highest one.
    fn spare_code(&self) -> Option<u8> {
        *self.spare.get_or_init(|| {
            let (mut low, mut high) = (0, 0);
            // SAFETY: `display` is open and the out pointers are locals.
            unsafe { (self.functions.display_keycodes)(self.display, &mut low, &mut high) };
            for code in (low.max(8)..=high.min(255)).rev() {
                let mut per_code = 0;
                // SAFETY: as above; the mapping is freed below.
                let symbols = unsafe {
                    (self.functions.get_keyboard_mapping)(
                        self.display,
                        code as u8,
                        1,
                        &mut per_code,
                    )
                };
                if symbols.is_null() {
                    continue;
                }
                // SAFETY: the server returned `per_code` symbols.
                let free =
                    (0..per_code.max(0) as usize).all(|index| unsafe { *symbols.add(index) } == 0);
                // SAFETY: `symbols` came from Xlib.
                unsafe { (self.functions.free)(symbols.cast()) };
                if free {
                    return Some(code as u8);
                }
            }
            None
        })
    }

    /// Gives the free key code the symbol of a key the keyboard has no
    /// key for, or takes it away again with `None`. The application must
    /// see the new mapping before the key is pressed: let its main loop
    /// run in between.
    pub fn map_spare(&self, name: Option<&str>) -> bool {
        let Some(code) = self.spare_code() else {
            return false;
        };
        let keysym = match name {
            Some(name) => match self.keysym(name) {
                Some(keysym) => keysym,
                None => return false,
            },
            None => 0,
        };
        // SAFETY: `display` is open; one symbol for one key code.
        unsafe {
            (self.functions.change_keyboard_mapping)(self.display, c_int::from(code), 1, &keysym, 1)
        };
        self.sync();
        true
    }

    /// Presses and releases the free key code.
    pub fn press_spare(&self) {
        let Some(code) = self.spare_code() else {
            return;
        };
        // SAFETY: `display` is open.
        unsafe {
            (self.functions.fake_key)(self.display, c_uint::from(code), 1, 0);
            (self.functions.fake_key)(self.display, c_uint::from(code), 0, 0);
        }
        self.sync();
    }

    /// The key code of an X key name such as `Return` or `a`, and whether
    /// Shift must be held to get it.
    fn keycode(&self, name: &str) -> Option<(u32, bool)> {
        let name = CString::new(name).ok()?;
        // SAFETY: `name` is a C string and `display` is open.
        unsafe {
            let keysym = (self.functions.string_to_keysym)(name.as_ptr());
            if keysym == 0 {
                return None;
            }
            let code = (self.functions.keysym_to_keycode)(self.display, keysym);
            if code == 0 {
                return None;
            }
            let plain = (self.functions.keycode_to_keysym)(self.display, code, 0, 0);
            let shifted = (self.functions.keycode_to_keysym)(self.display, code, 0, 1);
            Some((u32::from(code), plain != keysym && shifted == keysym))
        }
    }

    /// Presses and releases a key with modifiers held. The names are X
    /// key names. Returns false when the keyboard has no such key.
    pub fn key(&self, name: &str, modifiers: &[&str]) -> bool {
        let Some((code, shift)) = self.keycode(name) else {
            return false;
        };
        let mut held: Vec<u32> = Vec::new();
        for modifier in modifiers.iter().copied().chain(shift.then_some("Shift_L")) {
            match self.keycode(modifier) {
                Some((code, _)) if !held.contains(&code) => held.push(code),
                Some(_) => {}
                None => return false,
            }
        }
        // SAFETY: `display` is open.
        unsafe {
            for modifier in &held {
                (self.functions.fake_key)(self.display, *modifier, 1, 0);
            }
            (self.functions.fake_key)(self.display, code, 1, 0);
            (self.functions.fake_key)(self.display, code, 0, 0);
            for modifier in held.iter().rev() {
                (self.functions.fake_key)(self.display, *modifier, 0, 0);
            }
        }
        self.sync();
        true
    }
}

impl Drop for XInput {
    fn drop(&mut self) {
        // SAFETY: `display` was opened by `open` and is closed once.
        unsafe { (self.functions.close_display)(self.display) };
    }
}

/// The X key name for a key as `KeyboardEvent.key` names it.
pub fn x_key_name(key: &str) -> Option<String> {
    let named = match key {
        "Enter" => "Return",
        "Tab" => "Tab",
        "Escape" => "Escape",
        "Backspace" => "BackSpace",
        "Delete" => "Delete",
        "ArrowLeft" => "Left",
        "ArrowRight" => "Right",
        "ArrowUp" => "Up",
        "ArrowDown" => "Down",
        "Home" => "Home",
        "End" => "End",
        "PageUp" => "Prior",
        "PageDown" => "Next",
        " " => "space",
        "Control" => "Control_L",
        "Shift" => "Shift_L",
        "Alt" => "Alt_L",
        "Meta" => "Super_L",
        _ => "",
    };
    if !named.is_empty() {
        return Some(named.to_owned());
    }
    let mut chars = key.chars();
    match (chars.next(), chars.next()) {
        // Letters and digits are named by themselves; other characters of
        // Latin-1 by their code point.
        (Some(c), None) if c.is_ascii_alphanumeric() => Some(c.to_string()),
        (Some(c), None) if (' '..='\u{ff}').contains(&c) && !c.is_control() => {
            Some(format!("0x{:x}", c as u32))
        }
        // Any other character by its Unicode keysym name, such as U20AC.
        (Some(c), None) if !c.is_control() => Some(format!("U{:04X}", c as u32)),
        _ if key.len() >= 2
            && key.starts_with('F')
            && key[1..].parse::<u8>().is_ok_and(|n| (1..=12).contains(&n)) =>
        {
            Some(key.to_owned())
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn web_key_names_map_to_x_key_names() {
        for (key, expected) in [
            ("Enter", Some("Return")),
            ("ArrowDown", Some("Down")),
            ("PageUp", Some("Prior")),
            (" ", Some("space")),
            ("a", Some("a")),
            ("Z", Some("Z")),
            ("7", Some("7")),
            ("!", Some("0x21")),
            ("é", Some("0xe9")),
            ("F5", Some("F5")),
            ("Shift", Some("Shift_L")),
            ("F13", None),
            ("Launch", None),
            ("€", Some("U20AC")),
            ("ç", Some("0xe7")),
            ("\u{7}", None),
            ("", None),
        ] {
            assert_eq!(x_key_name(key).as_deref(), expected, "{key}");
        }
    }
}
