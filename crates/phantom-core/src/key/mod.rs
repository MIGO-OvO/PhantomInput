mod table;

use serde::{Deserialize, Serialize};
use table::{KEY_TABLE, RAZER_EXTRA_TABLE};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum MouseButton {
    Left,
    Right,
    Middle,
    X1,
    X2,
}

impl MouseButton {
    pub fn display_name(&self) -> &'static str {
        match self {
            Self::Left => "鼠标左键",
            Self::Right => "鼠标右键",
            Self::Middle => "鼠标中键",
            Self::X1 => "鼠标侧键4 (X1)",
            Self::X2 => "鼠标侧键5 (X2)",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CanonicalKey {
    KeyA, KeyB, KeyC, KeyD, KeyE, KeyF, KeyG, KeyH, KeyI, KeyJ, KeyK, KeyL, KeyM,
    KeyN, KeyO, KeyP, KeyQ, KeyR, KeyS, KeyT, KeyU, KeyV, KeyW, KeyX, KeyY, KeyZ,
    Digit1, Digit2, Digit3, Digit4, Digit5, Digit6, Digit7, Digit8, Digit9, Digit0,
    F1, F2, F3, F4, F5, F6, F7, F8, F9, F10, F11, F12,
    Enter, Escape, Backspace, Tab, Space, CapsLock,
    Minus, Equal, BracketLeft, BracketRight, Backslash,
    Semicolon, Quote, Backquote, Comma, Period, Slash,
    Insert, Delete, Home, End, PageUp, PageDown,
    ArrowUp, ArrowDown, ArrowLeft, ArrowRight,
    Numpad0, Numpad1, Numpad2, Numpad3, Numpad4,
    Numpad5, Numpad6, Numpad7, Numpad8, Numpad9,
    NumpadEnter,
    LControl, RControl, LShift, RShift, LAlt, RAlt, LWin, RWin,
    Pause, ScrollLock, PrintScreen,
}

impl CanonicalKey {
    fn entry(&self) -> &'static table::KeySpec {
        KEY_TABLE
            .iter()
            .find(|item| item.key == *self)
            .expect("all CanonicalKey variants exist in KEY_TABLE")
    }

    pub fn to_hid_usage(&self) -> u8 {
        self.entry().hid
    }

    pub fn to_scancode(&self) -> (u16, bool) {
        let e = self.entry();
        (e.scancode, e.extended)
    }

    pub fn to_vk(&self) -> u16 {
        self.entry().vk
    }

    pub fn display_name(&self) -> &'static str {
        self.entry().label
    }

    pub fn from_hid_usage(hid: u8) -> Option<Self> {
        KEY_TABLE.iter().find(|e| e.hid == hid).map(|e| e.key)
    }

    pub fn from_scancode(code: u16, extended: bool) -> Option<Self> {
        KEY_TABLE
            .iter()
            .find(|e| e.scancode == code && e.extended == extended)
            .map(|e| e.key)
    }

    pub fn from_vk(vk: u16) -> Option<Self> {
        KEY_TABLE.iter().find(|e| e.vk == vk).map(|e| e.key)
    }

    pub fn from_ghub_name(name: &str) -> Option<Self> {
        let upper = name.trim().to_ascii_uppercase();
        KEY_TABLE
            .iter()
            .find(|e| e.ghub == upper || e.lua == name.trim().to_ascii_lowercase())
            .map(|e| e.key)
    }

    pub fn from_razer_makecode(code: u32, extended: bool) -> Option<Self> {
        if let Some(k) = Self::from_scancode(code as u16, extended) {
            return Some(k);
        }
        RAZER_EXTRA_TABLE
            .iter()
            .find(|(rc, _)| *rc == code)
            .map(|(_, k)| *k)
    }

    pub fn all_variants() -> Vec<Self> {
        KEY_TABLE.iter().map(|e| e.key).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn canonical_key_roundtrip_mappings() {
        for key in CanonicalKey::all_variants() {
            let hid = key.to_hid_usage();
            assert_eq!(CanonicalKey::from_hid_usage(hid), Some(key));

            let (sc, ext) = key.to_scancode();
            assert_eq!(CanonicalKey::from_scancode(sc, ext), Some(key));

            let vk = key.to_vk();
            assert!(vk > 0);
        }
        assert_eq!(CanonicalKey::from_ghub_name("KEY_LEFT_SHIFT"), Some(CanonicalKey::LShift));
        assert_eq!(CanonicalKey::from_ghub_name("spacebar"), Some(CanonicalKey::Space));
        assert_eq!(CanonicalKey::from_razer_makecode(16, false), Some(CanonicalKey::KeyQ));
        assert_eq!(CanonicalKey::from_razer_makecode(72, true), Some(CanonicalKey::ArrowUp));
        assert_eq!(CanonicalKey::from_razer_makecode(28, true), Some(CanonicalKey::NumpadEnter));
    }
}
