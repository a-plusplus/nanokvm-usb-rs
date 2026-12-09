use super::{KeyMapping, Keymap, ShiftAction};
use crate::protocol::{Keycode, Modifiers};

/// JIS Keymap translation for US input
/// References keyboard-quantizer-config-generator rules:
/// - Handles Shift suppression and addition for special characters
pub struct JisKeymap;

impl Keymap for JisKeymap {
    fn name(&self) -> &'static str {
        "JIS (US->JIS converted)"
    }

    fn map_key(&self, host_key: Keycode, host_shift: bool) -> KeyMapping {
        if host_shift {
            // US Shifted keys -> JIS layout
            match host_key {
                // US Shift+2 = '@' -> JIS: keycode LeftBracket (0x2F), Shift OFF
                Keycode::Num2 => KeyMapping::new(Keycode::LeftBracket, ShiftAction::SuppressShift),
                // US Shift+6 = '^' -> JIS: keycode Equal (0x2E), Shift OFF
                Keycode::Num6 => KeyMapping::new(Keycode::Equal, ShiftAction::SuppressShift),
                // US Shift+7 = '&' -> JIS: keycode Num6 (0x23), Shift ON
                Keycode::Num7 => KeyMapping::new(Keycode::Num6, ShiftAction::ForceShift),
                // US Shift+8 = '*' -> JIS: keycode Quote (0x34), Shift ON
                Keycode::Num8 => KeyMapping::new(Keycode::Quote, ShiftAction::ForceShift),
                // US Shift+9 = '(' -> JIS: keycode Num8 (0x25), Shift ON
                Keycode::Num9 => KeyMapping::new(Keycode::Num8, ShiftAction::ForceShift),
                // US Shift+0 = ')' -> JIS: keycode Num9 (0x26), Shift ON
                Keycode::Num0 => KeyMapping::new(Keycode::Num9, ShiftAction::ForceShift),
                // US Shift+- = '_' -> JIS: keycode Intl1Ro (0x87), Shift ON
                Keycode::Minus => KeyMapping::new(Keycode::Intl1Ro, ShiftAction::ForceShift),
                // US Shift+= = '+' -> JIS: keycode Semicolon (0x33), Shift ON
                Keycode::Equal => KeyMapping::new(Keycode::Semicolon, ShiftAction::ForceShift),
                // US Shift+` = '~' -> JIS: keycode Equal (0x2E), Shift ON
                Keycode::Grave => KeyMapping::new(Keycode::Equal, ShiftAction::ForceShift),
                // US Shift+; = ':' -> JIS: keycode Quote (0x34), Shift OFF
                Keycode::Semicolon => KeyMapping::new(Keycode::Quote, ShiftAction::SuppressShift),
                // US Shift+' = '"' -> JIS: keycode Num2 (0x1F), Shift ON
                Keycode::Quote => KeyMapping::new(Keycode::Num2, ShiftAction::ForceShift),
                // US Shift+[ = '{' -> JIS: keycode RightBracket (0x30), Shift ON
                Keycode::LeftBracket => KeyMapping::new(Keycode::RightBracket, ShiftAction::ForceShift),
                // US Shift+] = '}' -> JIS: keycode NonUsHash (0x32), Shift ON
                Keycode::RightBracket => KeyMapping::new(Keycode::NonUsHash, ShiftAction::ForceShift),
                // US Shift+\ = '|' -> JIS: keycode Intl3Yen (0x89), Shift ON
                Keycode::Backslash => KeyMapping::new(Keycode::Intl3Yen, ShiftAction::ForceShift),
                _ => KeyMapping::passthrough(host_key),
            }
        } else {
            // US Unshifted keys -> JIS layout
            match host_key {
                // US '=' -> JIS: keycode Minus (0x2D), Shift ON
                Keycode::Equal => KeyMapping::new(Keycode::Minus, ShiftAction::ForceShift),
                // US '`' -> JIS: keycode LeftBracket (0x2F), Shift ON
                Keycode::Grave => KeyMapping::new(Keycode::LeftBracket, ShiftAction::ForceShift),
                // US '[' -> JIS: keycode RightBracket (0x30), Shift OFF
                Keycode::LeftBracket => KeyMapping::new(Keycode::RightBracket, ShiftAction::SuppressShift),
                // US ']' -> JIS: keycode NonUsHash (0x32), Shift OFF
                Keycode::RightBracket => KeyMapping::new(Keycode::NonUsHash, ShiftAction::SuppressShift),
                // US '\' -> JIS: keycode Intl3Yen (0x89), Shift OFF
                Keycode::Backslash => KeyMapping::new(Keycode::Intl3Yen, ShiftAction::SuppressShift),
                // US ''' -> JIS: keycode Num7 (0x24), Shift ON
                Keycode::Quote => KeyMapping::new(Keycode::Num7, ShiftAction::ForceShift),
                _ => KeyMapping::passthrough(host_key),
            }
        }
    }

    fn char_to_report(&self, ch: char) -> Option<(Keycode, Modifiers)> {
        match ch {
            'a'..='z' => {
                let offset = (ch as u8) - b'a';
                Some((unsafe { std::mem::transmute(Keycode::A as u8 + offset) }, Modifiers::NONE))
            }
            'A'..='Z' => {
                let offset = (ch as u8) - b'A';
                Some((unsafe { std::mem::transmute(Keycode::A as u8 + offset) }, Modifiers::LEFT_SHIFT))
            }
            '1' => Some((Keycode::Num1, Modifiers::NONE)),
            '2' => Some((Keycode::Num2, Modifiers::NONE)),
            '3' => Some((Keycode::Num3, Modifiers::NONE)),
            '4' => Some((Keycode::Num4, Modifiers::NONE)),
            '5' => Some((Keycode::Num5, Modifiers::NONE)),
            '6' => Some((Keycode::Num6, Modifiers::NONE)),
            '7' => Some((Keycode::Num7, Modifiers::NONE)),
            '8' => Some((Keycode::Num8, Modifiers::NONE)),
            '9' => Some((Keycode::Num9, Modifiers::NONE)),
            '0' => Some((Keycode::Num0, Modifiers::NONE)),
            '!' => Some((Keycode::Num1, Modifiers::LEFT_SHIFT)),
            '"' => Some((Keycode::Num2, Modifiers::LEFT_SHIFT)),
            '#' => Some((Keycode::Num3, Modifiers::LEFT_SHIFT)),
            '$' => Some((Keycode::Num4, Modifiers::LEFT_SHIFT)),
            '%' => Some((Keycode::Num5, Modifiers::LEFT_SHIFT)),
            '&' => Some((Keycode::Num6, Modifiers::LEFT_SHIFT)),
            '\'' => Some((Keycode::Num7, Modifiers::LEFT_SHIFT)),
            '(' => Some((Keycode::Num8, Modifiers::LEFT_SHIFT)),
            ')' => Some((Keycode::Num9, Modifiers::LEFT_SHIFT)),
            '=' => Some((Keycode::Minus, Modifiers::LEFT_SHIFT)),
            '~' => Some((Keycode::Equal, Modifiers::LEFT_SHIFT)),
            '^' => Some((Keycode::Equal, Modifiers::NONE)),
            '@' => Some((Keycode::LeftBracket, Modifiers::NONE)),
            '`' => Some((Keycode::LeftBracket, Modifiers::LEFT_SHIFT)),
            '[' => Some((Keycode::RightBracket, Modifiers::NONE)),
            '{' => Some((Keycode::RightBracket, Modifiers::LEFT_SHIFT)),
            ']' => Some((Keycode::NonUsHash, Modifiers::NONE)),
            '}' => Some((Keycode::NonUsHash, Modifiers::LEFT_SHIFT)),
            ':' => Some((Keycode::Quote, Modifiers::NONE)),
            '*' => Some((Keycode::Quote, Modifiers::LEFT_SHIFT)),
            ';' => Some((Keycode::Semicolon, Modifiers::NONE)),
            '+' => Some((Keycode::Semicolon, Modifiers::LEFT_SHIFT)),
            ',' => Some((Keycode::Comma, Modifiers::NONE)),
            '<' => Some((Keycode::Comma, Modifiers::LEFT_SHIFT)),
            '.' => Some((Keycode::Dot, Modifiers::NONE)),
            '>' => Some((Keycode::Dot, Modifiers::LEFT_SHIFT)),
            '/' => Some((Keycode::Slash, Modifiers::NONE)),
            '?' => Some((Keycode::Slash, Modifiers::LEFT_SHIFT)),
            '\\' => Some((Keycode::Intl3Yen, Modifiers::NONE)),
            '|' => Some((Keycode::Intl3Yen, Modifiers::LEFT_SHIFT)),
            '_' => Some((Keycode::Intl1Ro, Modifiers::LEFT_SHIFT)),
            ' ' => Some((Keycode::Space, Modifiers::NONE)),
            '\n' | '\r' => Some((Keycode::Enter, Modifiers::NONE)),
            '\t' => Some((Keycode::Tab, Modifiers::NONE)),
            '-' => Some((Keycode::Minus, Modifiers::NONE)),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_jis_mapping() {
        let jis = JisKeymap;

        // Test '@': US Shift+2 -> JIS LeftBracket, SuppressShift
        let map_at = jis.map_key(Keycode::Num2, true);
        assert_eq!(map_at.keycode, Keycode::LeftBracket);
        assert_eq!(map_at.shift_action, ShiftAction::SuppressShift);

        // Test applying modifiers
        let mods = map_at.apply_modifiers(Modifiers::LEFT_SHIFT);
        assert!(!mods.contains(Modifiers::LEFT_SHIFT));

        // Test char_to_report for '@'
        let (key, m) = jis.char_to_report('@').unwrap();
        assert_eq!(key, Keycode::LeftBracket);
        assert_eq!(m, Modifiers::NONE);
    }
}
