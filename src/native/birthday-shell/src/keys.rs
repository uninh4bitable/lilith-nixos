//! The keyboard: libxkbcommon, which the compositor brings anyway.
use std::ffi::{c_char, c_int, c_void};
use std::os::fd::OwnedFd;

#[link(name = "xkbcommon")]
unsafe extern "C" {
    fn xkb_context_new(flags: c_int) -> *mut c_void;
    fn xkb_keymap_new_from_buffer(
        ctx: *mut c_void,
        text: *const c_char,
        len: usize,
        format: c_int,
        flags: c_int,
    ) -> *mut c_void;
    fn xkb_keymap_unref(map: *mut c_void);
    fn xkb_state_new(map: *mut c_void) -> *mut c_void;
    fn xkb_state_unref(state: *mut c_void);
    fn xkb_state_update_mask(
        state: *mut c_void,
        d: u32,
        la: u32,
        lo: u32,
        a: u32,
        b: u32,
        group: u32,
    ) -> c_int;
    fn xkb_state_key_get_one_sym(state: *mut c_void, key: u32) -> u32;
    fn xkb_state_key_get_utf32(state: *mut c_void, key: u32) -> u32;
    fn xkb_compose_table_new_from_locale(
        ctx: *mut c_void,
        locale: *const c_char,
        flags: c_int,
    ) -> *mut c_void;
    fn xkb_compose_state_new(table: *mut c_void, flags: c_int) -> *mut c_void;
    fn xkb_compose_state_feed(state: *mut c_void, sym: u32) -> c_int;
    fn xkb_compose_state_get_status(state: *mut c_void) -> c_int;
    fn xkb_compose_state_get_utf8(state: *mut c_void, text: *mut c_char, size: usize) -> c_int;
    fn xkb_state_mod_name_is_active(state: *mut c_void, name: *const c_char, kind: c_int) -> c_int;
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Key {
    Char(char),
    Escape,
    Enter,
    Tab,
    BackTab,
    Backspace,
    Delete,
    Up,
    Down,
    Left,
    Right,
    PageUp,
    PageDown,
    Home,
    End,
}

#[derive(Clone, Copy, Default)]
pub struct Mods {
    pub ctrl: bool,
    pub caps: bool,
}

pub struct Keys {
    ctx: *mut c_void,
    map: *mut c_void,
    state: *mut c_void,
    /// What an accent and a letter make. Read when the first accent is typed: most never are.
    compose: *mut c_void,
}

/// An accent that waits for its letter, or the Compose key.
fn waits(sym: u32) -> bool {
    matches!(sym, 0xfe50..=0xfe93 | 0xff20)
}

impl Keys {
    pub fn new() -> Self {
        // SAFETY: takes no pointer; a null result is checked where it is used.
        Self {
            ctx: unsafe { xkb_context_new(0) },
            map: std::ptr::null_mut(),
            state: std::ptr::null_mut(),
            compose: std::ptr::null_mut(),
        }
    }

    pub fn load(&mut self, fd: OwnedFd, size: usize) {
        use std::os::unix::fs::FileExt;
        let mut text = vec![0u8; size];
        if std::fs::File::from(fd).read_exact_at(&mut text, 0).is_err() || self.ctx.is_null() {
            return;
        }
        let len = text.iter().position(|b| *b == 0).unwrap_or(size);
        // SAFETY: the buffer outlives the call, and the old objects are dropped once, here.
        unsafe {
            let map = xkb_keymap_new_from_buffer(self.ctx, text.as_ptr().cast(), len, 1, 0);
            if map.is_null() {
                return;
            }
            if !self.state.is_null() {
                xkb_state_unref(self.state);
                xkb_keymap_unref(self.map);
            }
            self.map = map;
            self.state = xkb_state_new(map);
        }
    }

    pub fn mask(&mut self, depressed: u32, latched: u32, locked: u32, group: u32) {
        if !self.state.is_null() {
            // SAFETY: the state is live.
            unsafe { xkb_state_update_mask(self.state, depressed, latched, locked, 0, 0, group) };
        }
    }

    pub fn mods(&self) -> Mods {
        // SAFETY: the state is live, and the names end in a null.
        let on = |name: &std::ffi::CStr| {
            !self.state.is_null()
                && unsafe { xkb_state_mod_name_is_active(self.state, name.as_ptr(), 8) } > 0
        };
        Mods {
            ctrl: on(c"Control"),
            caps: on(c"Lock"),
        }
    }

    /// Whether it types again while it is held down.
    pub fn repeats(&self, code: u32) -> bool {
        // SAFETY: the state is live.
        !self.state.is_null() && !waits(unsafe { xkb_state_key_get_one_sym(self.state, code + 8) })
    }

    /// What the accents typed so far make of it. `Err`: nothing yet.
    fn composed(&mut self, sym: u32) -> Result<Option<char>, ()> {
        if self.compose.is_null() {
            if !waits(sym) || self.ctx.is_null() {
                return Ok(None);
            }
            let locale = ["LC_ALL", "LC_CTYPE", "LANG"]
                .iter()
                .filter_map(|v| std::env::var(v).ok())
                .find(|v| !v.is_empty());
            let locale =
                std::ffi::CString::new(locale.unwrap_or_else(|| "C".into())).unwrap_or_default();
            // SAFETY: the context is live and the name ends in a null. The table lives as long as this.
            unsafe {
                let table = xkb_compose_table_new_from_locale(self.ctx, locale.as_ptr(), 0);
                if table.is_null() {
                    return Ok(None);
                }
                self.compose = xkb_compose_state_new(table, 0);
            }
        }
        // SAFETY: the state is live, and is told how long the buffer is.
        unsafe {
            xkb_compose_state_feed(self.compose, sym);
            match xkb_compose_state_get_status(self.compose) {
                0 => Ok(None),
                2 => {
                    let mut text = [0u8; 16];
                    let n = xkb_compose_state_get_utf8(
                        self.compose,
                        text.as_mut_ptr().cast(),
                        text.len(),
                    )
                    .clamp(0, 15) as usize;
                    std::str::from_utf8(&text[..n])
                        .ok()
                        .and_then(|t| t.chars().next())
                        .map(Some)
                        .ok_or(())
                }
                _ => Err(()),
            }
        }
    }

    pub fn read(&mut self, code: u32) -> Option<Key> {
        if self.state.is_null() {
            return None;
        }
        // SAFETY: the state is live; evdev codes are eight below those of xkb.
        let (sym, c) = unsafe {
            (
                xkb_state_key_get_one_sym(self.state, code + 8),
                xkb_state_key_get_utf32(self.state, code + 8),
            )
        };
        if let Some(c) = self.composed(sym).ok()? {
            return Some(Key::Char(c));
        }
        Some(match sym {
            0xff1b => Key::Escape,
            0xff0d | 0xff8d => Key::Enter,
            0xff09 => Key::Tab,
            0xfe20 => Key::BackTab,
            0xff08 => Key::Backspace,
            0xffff | 0xff9f => Key::Delete,
            0xff52 | 0xff97 => Key::Up,
            0xff54 | 0xff99 => Key::Down,
            0xff51 | 0xff96 => Key::Left,
            0xff53 | 0xff98 => Key::Right,
            0xff55 | 0xff9a => Key::PageUp,
            0xff56 | 0xff9b => Key::PageDown,
            0xff50 | 0xff95 => Key::Home,
            0xff57 | 0xff9c => Key::End,
            _ if self.mods().ctrl => Key::Char(char::from_u32(sym).filter(char::is_ascii_graphic)?),
            _ => Key::Char(char::from_u32(c).filter(|c| !c.is_control())?),
        })
    }
}
