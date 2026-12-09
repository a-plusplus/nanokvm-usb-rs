use super::{KeyMapping, Keymap};
use crate::protocol::{Keycode, Modifiers};

/// Passthrough US Keymap
pub struct UsKeymap;

impl Keymap for UsKeymap {
    fn name(&self) -> &'static str {
        "US"
    }

    fn map_key(&self, host_key: Keycode, _host_shift: bool) -> KeyMapping {
        KeyMapping::passthrough(host_key)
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
            '@' => Some((Keycode::Num2, Modifiers::LEFT_SHIFT)),
            '#' => Some((Keycode::Num3, Modifiers::LEFT_SHIFT)),
            '$' => Some((Keycode::Num4, Modifiers::LEFT_SHIFT)),
            '%' => Some((Keycode::Num5, Modifiers::LEFT_SHIFT)),
            '^' => Some((Keycode::Num6, Modifiers::LEFT_SHIFT)),
            '&' => Some((Keycode::Num7, Modifiers::LEFT_SHIFT)),
            '*' => Some((Keycode::Num8, Modifiers::LEFT_SHIFT)),
            '(' => Some((Keycode::Num9, Modifiers::LEFT_SHIFT)),
            ')' => Some((Keycode::Num0, Modifiers::LEFT_SHIFT)),
            ' ' => Some((Keycode::Space, Modifiers::NONE)),
            '\n' | '\r' => Some((Keycode::Enter, Modifiers::NONE)),
            '\t' => Some((Keycode::Tab, Modifiers::NONE)),
            '-' => Some((Keycode::Minus, Modifiers::NONE)),
            '_' => Some((Keycode::Minus, Modifiers::LEFT_SHIFT)),
            '=' => Some((Keycode::Equal, Modifiers::NONE)),
            '+' => Some((Keycode::Equal, Modifiers::LEFT_SHIFT)),
            '[' => Some((Keycode::LeftBracket, Modifiers::NONE)),
            '{' => Some((Keycode::LeftBracket, Modifiers::LEFT_SHIFT)),
            ']' => Some((Keycode::RightBracket, Modifiers::NONE)),
            '}' => Some((Keycode::RightBracket, Modifiers::LEFT_SHIFT)),
            '\\' => Some((Keycode::Backslash, Modifiers::NONE)),
            '|' => Some((Keycode::Backslash, Modifiers::LEFT_SHIFT)),
            ';' => Some((Keycode::Semicolon, Modifiers::NONE)),
            ':' => Some((Keycode::Semicolon, Modifiers::LEFT_SHIFT)),
            '\'' => Some((Keycode::Quote, Modifiers::NONE)),
            '"' => Some((Keycode::Quote, Modifiers::LEFT_SHIFT)),
            '`' => Some((Keycode::Grave, Modifiers::NONE)),
            '~' => Some((Keycode::Grave, Modifiers::LEFT_SHIFT)),
            ',' => Some((Keycode::Comma, Modifiers::NONE)),
            '<' => Some((Keycode::Comma, Modifiers::LEFT_SHIFT)),
            '.' => Some((Keycode::Dot, Modifiers::NONE)),
            '>' => Some((Keycode::Dot, Modifiers::LEFT_SHIFT)),
            '/' => Some((Keycode::Slash, Modifiers::NONE)),
            '?' => Some((Keycode::Slash, Modifiers::LEFT_SHIFT)),
            _ => None,
        }
    }
}
