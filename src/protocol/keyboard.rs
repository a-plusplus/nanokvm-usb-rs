use super::packet::{CH9329Command, Packet};

/// USB HID Keyboard Modifier flags
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Modifiers(pub u8);

impl Modifiers {
    pub const NONE: Self = Self(0);
    pub const LEFT_CTRL: Self = Self(1 << 0);
    pub const LEFT_SHIFT: Self = Self(1 << 1);
    pub const LEFT_ALT: Self = Self(1 << 2);
    pub const LEFT_GUI: Self = Self(1 << 3);
    pub const RIGHT_CTRL: Self = Self(1 << 4);
    pub const RIGHT_SHIFT: Self = Self(1 << 5);
    pub const RIGHT_ALT: Self = Self(1 << 6);
    pub const RIGHT_GUI: Self = Self(1 << 7);

    pub fn contains(self, other: Self) -> bool {
        (self.0 & other.0) == other.0
    }

    pub fn insert(&mut self, other: Self) {
        self.0 |= other.0;
    }

    pub fn remove(&mut self, other: Self) {
        self.0 &= !other.0;
    }

    pub fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    /// Parse modifier name (case-insensitive) for config shortcuts
    pub fn from_name(name: &str) -> Option<Self> {
        match name.trim().to_ascii_lowercase().as_str() {
            "ctrl" | "control" | "lctrl" | "left_ctrl" => Some(Self::LEFT_CTRL),
            "rctrl" | "right_ctrl" => Some(Self::RIGHT_CTRL),
            "shift" | "lshift" | "left_shift" => Some(Self::LEFT_SHIFT),
            "rshift" | "right_shift" => Some(Self::RIGHT_SHIFT),
            "alt" | "lalt" | "left_alt" => Some(Self::LEFT_ALT),
            "ralt" | "right_alt" => Some(Self::RIGHT_ALT),
            "win" | "super" | "gui" | "meta" | "cmd" | "lwin" | "left_gui" => Some(Self::LEFT_GUI),
            "rwin" | "right_gui" => Some(Self::RIGHT_GUI),
            _ => None,
        }
    }
}

/// Standard USB HID Keycodes
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Keycode {
    None = 0x00,
    A = 0x04,
    B = 0x05,
    C = 0x06,
    D = 0x07,
    E = 0x08,
    F = 0x09,
    G = 0x0A,
    H = 0x0B,
    I = 0x0C,
    J = 0x0D,
    K = 0x0E,
    L = 0x0F,
    M = 0x10,
    N = 0x11,
    O = 0x12,
    P = 0x13,
    Q = 0x14,
    R = 0x15,
    S = 0x16,
    T = 0x17,
    U = 0x18,
    V = 0x19,
    W = 0x1A,
    X = 0x1B,
    Y = 0x1C,
    Z = 0x1D,
    Num1 = 0x1E,
    Num2 = 0x1F,
    Num3 = 0x20,
    Num4 = 0x21,
    Num5 = 0x22,
    Num6 = 0x23,
    Num7 = 0x24,
    Num8 = 0x25,
    Num9 = 0x26,
    Num0 = 0x27,
    Enter = 0x28,
    Escape = 0x29,
    Backspace = 0x2A,
    Tab = 0x2B,
    Space = 0x2C,
    Minus = 0x2D,        // '-' and '_'
    Equal = 0x2E,        // '=' and '+'
    LeftBracket = 0x2F,  // '[' and '{'
    RightBracket = 0x30, // ']' and '}'
    Backslash = 0x31,    // '\' and '|'
    NonUsHash = 0x32,    // Non-US # and ~
    Semicolon = 0x33,    // ';' and ':'
    Quote = 0x34,        // ''' and '"'
    Grave = 0x35,        // '`' and '~'
    Comma = 0x36,        // ',' and '<'
    Dot = 0x37,          // '.' and '>'
    Slash = 0x38,        // '/' and '?'
    CapsLock = 0x39,
    F1 = 0x3A,
    F2 = 0x3B,
    F3 = 0x3C,
    F4 = 0x3D,
    F5 = 0x3E,
    F6 = 0x3F,
    F7 = 0x40,
    F8 = 0x41,
    F9 = 0x42,
    F10 = 0x43,
    F11 = 0x44,
    F12 = 0x45,
    PrintScreen = 0x46,
    ScrollLock = 0x47,
    Pause = 0x48,
    Insert = 0x49,
    Home = 0x4A,
    PageUp = 0x4B,
    Delete = 0x4C,
    End = 0x4D,
    PageDown = 0x4E,
    RightArrow = 0x4F,
    LeftArrow = 0x50,
    DownArrow = 0x51,
    UpArrow = 0x52,

    // Japanese keyboard specific keys
    Intl1Ro = 0x87,         // JIS '\' (Ro / _)
    Intl2Katakana = 0x88,   // Katakana / Hiragana
    Intl3Yen = 0x89,        // JIS '\' (Yen / |)
    Intl4Henkan = 0x8A,     // Henkan (Convert)
    Intl5Muhenkan = 0x8B,   // Muhenkan (No-Convert / NonConvert)
    Lang1 = 0x90,           // Kana / Hangul (macOS かな)
    Lang2 = 0x91,           // Eisu / Hanja (macOS 英数)
}

impl Keycode {
    pub const fn as_u8(self) -> u8 {
        self as u8
    }

    /// Parse key name (case-insensitive) for config shortcuts
    pub fn from_name(name: &str) -> Option<Self> {
        match name.trim().to_ascii_lowercase().as_str() {
            "" | "none" => Some(Self::None),
            "a" => Some(Self::A),
            "b" => Some(Self::B),
            "c" => Some(Self::C),
            "d" => Some(Self::D),
            "e" => Some(Self::E),
            "f" => Some(Self::F),
            "g" => Some(Self::G),
            "h" => Some(Self::H),
            "i" => Some(Self::I),
            "j" => Some(Self::J),
            "k" => Some(Self::K),
            "l" => Some(Self::L),
            "m" => Some(Self::M),
            "n" => Some(Self::N),
            "o" => Some(Self::O),
            "p" => Some(Self::P),
            "q" => Some(Self::Q),
            "r" => Some(Self::R),
            "s" => Some(Self::S),
            "t" => Some(Self::T),
            "u" => Some(Self::U),
            "v" => Some(Self::V),
            "w" => Some(Self::W),
            "x" => Some(Self::X),
            "y" => Some(Self::Y),
            "z" => Some(Self::Z),
            "1" | "num1" => Some(Self::Num1),
            "2" | "num2" => Some(Self::Num2),
            "3" | "num3" => Some(Self::Num3),
            "4" | "num4" => Some(Self::Num4),
            "5" | "num5" => Some(Self::Num5),
            "6" | "num6" => Some(Self::Num6),
            "7" | "num7" => Some(Self::Num7),
            "8" | "num8" => Some(Self::Num8),
            "9" | "num9" => Some(Self::Num9),
            "0" | "num0" => Some(Self::Num0),
            "enter" | "return" => Some(Self::Enter),
            "esc" | "escape" => Some(Self::Escape),
            "backspace" | "bs" => Some(Self::Backspace),
            "tab" => Some(Self::Tab),
            "space" => Some(Self::Space),
            "minus" | "-" => Some(Self::Minus),
            "equal" | "=" => Some(Self::Equal),
            "capslock" | "caps" => Some(Self::CapsLock),
            "f1" => Some(Self::F1),
            "f2" => Some(Self::F2),
            "f3" => Some(Self::F3),
            "f4" => Some(Self::F4),
            "f5" => Some(Self::F5),
            "f6" => Some(Self::F6),
            "f7" => Some(Self::F7),
            "f8" => Some(Self::F8),
            "f9" => Some(Self::F9),
            "f10" => Some(Self::F10),
            "f11" => Some(Self::F11),
            "f12" => Some(Self::F12),
            "printscreen" | "prtsc" | "prtscn" => Some(Self::PrintScreen),
            "scrolllock" => Some(Self::ScrollLock),
            "pause" => Some(Self::Pause),
            "insert" | "ins" => Some(Self::Insert),
            "home" => Some(Self::Home),
            "pageup" | "pgup" => Some(Self::PageUp),
            "delete" | "del" => Some(Self::Delete),
            "end" => Some(Self::End),
            "pagedown" | "pgdn" => Some(Self::PageDown),
            "right" | "rightarrow" => Some(Self::RightArrow),
            "left" | "leftarrow" => Some(Self::LeftArrow),
            "down" | "downarrow" => Some(Self::DownArrow),
            "up" | "uparrow" => Some(Self::UpArrow),
            "grave" | "backquote" | "zenkaku" | "hankaku" => Some(Self::Grave),
            "nonconvert" | "muhenkan" => Some(Self::Intl5Muhenkan),
            "convert" | "henkan" => Some(Self::Intl4Henkan),
            "lang1" | "kana" => Some(Self::Lang1),
            "lang2" | "eisu" => Some(Self::Lang2),
            _ => None,
        }
    }
}

/// Standard 8-byte Keyboard HID Report for CH9329
///
/// Byte 0: Modifier keys bitmask
/// Byte 1: Reserved (0x00)
/// Bytes 2..8: Up to 6 simultaneous keycodes
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct KeyboardReport {
    pub modifiers: Modifiers,
    pub keys: [u8; 6],
}

impl KeyboardReport {
    pub const fn new() -> Self {
        Self {
            modifiers: Modifiers::NONE,
            keys: [0; 6],
        }
    }

    /// Create report with a single key pressed
    pub fn single_key(keycode: Keycode, modifiers: Modifiers) -> Self {
        Self {
            modifiers,
            keys: [keycode.as_u8(), 0, 0, 0, 0, 0],
        }
    }

    /// Create report with up to 6 simultaneous pressed keys (USB HID 6KRO)
    pub fn from_keys(pressed: &[Keycode], modifiers: Modifiers) -> Self {
        let mut keys = [0u8; 6];
        let mut idx = 0;
        for &kc in pressed {
            let code = kc.as_u8();
            if code != 0 && !keys[..idx].contains(&code) {
                keys[idx] = code;
                idx += 1;
                if idx == 6 {
                    break;
                }
            }
        }
        Self { modifiers, keys }
    }

    /// Create empty report (all keys released)
    pub fn release_all() -> Self {
        Self::new()
    }

    /// Convert to 8-byte payload
    pub fn to_payload(&self) -> [u8; 8] {
        [
            self.modifiers.0,
            0x00,
            self.keys[0],
            self.keys[1],
            self.keys[2],
            self.keys[3],
            self.keys[4],
            self.keys[5],
        ]
    }

    /// Build binary packet ready to send over serial
    pub fn to_packet(&self) -> Vec<u8> {
        Packet::build(CH9329Command::SendKeyboard, &self.to_payload())
    }
}
