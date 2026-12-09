pub mod jis;
pub mod jis_to_us;
pub mod us;

use crate::protocol::{Keycode, Modifiers};

/// Physical/OS keyboard layout selection
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyboardLayout {
    Us,
    Jis,
}

impl KeyboardLayout {
    pub fn as_str(self) -> &'static str {
        match self {
            KeyboardLayout::Us => "us",
            KeyboardLayout::Jis => "jis",
        }
    }

    pub fn from_str_lossy(s: &str, default: Self) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "us" => KeyboardLayout::Us,
            "jis" => KeyboardLayout::Jis,
            _ => default,
        }
    }
}

/// Passthrough keymap for JIS host -> JIS target (passes physical keys as-is,
/// while using JIS character mapping for clipboard paste)
pub struct JisPassthroughKeymap;

impl Keymap for JisPassthroughKeymap {
    fn name(&self) -> &'static str {
        "JIS (Passthrough)"
    }

    fn map_key(&self, host_key: Keycode, _host_shift: bool) -> KeyMapping {
        KeyMapping::passthrough(host_key)
    }

    fn char_to_report(&self, ch: char) -> Option<(Keycode, Modifiers)> {
        jis::JisKeymap.char_to_report(ch)
    }
}

/// Resolve the active `Keymap` implementation for a `(host, target)` layout pair
pub fn resolve_keymap(host: KeyboardLayout, target: KeyboardLayout) -> Box<dyn Keymap> {
    match (host, target) {
        (KeyboardLayout::Us, KeyboardLayout::Us) => Box::new(us::UsKeymap),
        (KeyboardLayout::Jis, KeyboardLayout::Jis) => Box::new(JisPassthroughKeymap),
        (KeyboardLayout::Us, KeyboardLayout::Jis) => Box::new(jis::JisKeymap),
        (KeyboardLayout::Jis, KeyboardLayout::Us) => Box::new(jis_to_us::JisToUsKeymap),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShiftAction {
    /// Keep the shift modifier as provided by the host
    Passthrough,
    /// Force Shift ON on the target side regardless of host state
    ForceShift,
    /// Suppress (force OFF) Shift on the target side regardless of host state
    SuppressShift,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeyMapping {
    pub keycode: Keycode,
    pub shift_action: ShiftAction,
}

impl KeyMapping {
    pub const fn new(keycode: Keycode, shift_action: ShiftAction) -> Self {
        Self { keycode, shift_action }
    }

    pub const fn passthrough(keycode: Keycode) -> Self {
        Self {
            keycode,
            shift_action: ShiftAction::Passthrough,
        }
    }

    pub fn apply_modifiers(&self, mut base_modifiers: Modifiers) -> Modifiers {
        match self.shift_action {
            ShiftAction::Passthrough => {}
            ShiftAction::ForceShift => {
                base_modifiers.insert(Modifiers::LEFT_SHIFT);
            }
            ShiftAction::SuppressShift => {
                base_modifiers.remove(Modifiers::LEFT_SHIFT);
                base_modifiers.remove(Modifiers::RIGHT_SHIFT);
            }
        }
        base_modifiers
    }
}

pub trait Keymap: Send + Sync {
    /// Name of the keymap layout (e.g., "US", "JIS")
    fn name(&self) -> &'static str;

    /// Translate a host key event (with host modifiers) to target keycode and modifiers
    fn map_key(&self, host_key: Keycode, host_shift: bool) -> KeyMapping;

    /// Translate an ASCII character (e.g. for clipboard paste) into keycode and modifiers
    fn char_to_report(&self, ch: char) -> Option<(Keycode, Modifiers)>;
}
