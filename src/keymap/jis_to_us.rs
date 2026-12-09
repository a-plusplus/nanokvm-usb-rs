use super::us::UsKeymap;
use super::{KeyMapping, Keymap, ShiftAction};
use crate::protocol::{Keycode, Modifiers};

/// Reverse keymap translation for JIS host keyboard -> US target OS.
/// Maps JIS physical key positions (with host Shift state) into the corresponding
/// US target keycodes and Shift actions.
pub struct JisToUsKeymap;

impl Keymap for JisToUsKeymap {
    fn name(&self) -> &'static str {
        "US (JIS->US converted)"
    }

    fn map_key(&self, host_key: Keycode, host_shift: bool) -> KeyMapping {
        if host_shift {
            // JIS Shifted physical keys -> US layout
            match host_key {
                // JIS Shift+2 = '"' -> US: Shift + Quote
                Keycode::Num2 => KeyMapping::new(Keycode::Quote, ShiftAction::ForceShift),
                // JIS Shift+6 = '&' -> US: Shift + Num7
                Keycode::Num6 => KeyMapping::new(Keycode::Num7, ShiftAction::ForceShift),
                // JIS Shift+7 = ''' -> US: Quote (Shift OFF)
                Keycode::Num7 => KeyMapping::new(Keycode::Quote, ShiftAction::SuppressShift),
                // JIS Shift+8 = '(' -> US: Shift + Num9
                Keycode::Num8 => KeyMapping::new(Keycode::Num9, ShiftAction::ForceShift),
                // JIS Shift+9 = ')' -> US: Shift + Num0
                Keycode::Num9 => KeyMapping::new(Keycode::Num0, ShiftAction::ForceShift),
                // JIS Shift+- = '=' -> US: Equal (Shift OFF)
                Keycode::Minus => KeyMapping::new(Keycode::Equal, ShiftAction::SuppressShift),
                // JIS Shift+^ (Equal) = '~' -> US: Shift + Grave
                Keycode::Equal => KeyMapping::new(Keycode::Grave, ShiftAction::ForceShift),
                // JIS Shift+@ (LeftBracket) = '`' -> US: Grave (Shift OFF)
                Keycode::LeftBracket => KeyMapping::new(Keycode::Grave, ShiftAction::SuppressShift),
                // JIS Shift+[ (RightBracket) = '{' -> US: Shift + LeftBracket
                Keycode::RightBracket => {
                    KeyMapping::new(Keycode::LeftBracket, ShiftAction::ForceShift)
                }
                // JIS Shift+] (NonUsHash / Backslash) = '}' -> US: Shift + RightBracket
                Keycode::NonUsHash | Keycode::Backslash => {
                    KeyMapping::new(Keycode::RightBracket, ShiftAction::ForceShift)
                }
                // JIS Shift+; = '+' -> US: Shift + Equal
                Keycode::Semicolon => KeyMapping::new(Keycode::Equal, ShiftAction::ForceShift),
                // JIS Shift+: (Quote) = '*' -> US: Shift + Num8
                Keycode::Quote => KeyMapping::new(Keycode::Num8, ShiftAction::ForceShift),
                // JIS Shift+\ (Intl1Ro) = '_' -> US: Shift + Minus
                Keycode::Intl1Ro => KeyMapping::new(Keycode::Minus, ShiftAction::ForceShift),
                // JIS Shift+¥ (Intl3Yen) = '|' -> US: Shift + Backslash
                Keycode::Intl3Yen => KeyMapping::new(Keycode::Backslash, ShiftAction::ForceShift),
                _ => KeyMapping::passthrough(host_key),
            }
        } else {
            // JIS Unshifted physical keys -> US layout
            match host_key {
                // JIS '^' (Equal) -> US: Shift + Num6
                Keycode::Equal => KeyMapping::new(Keycode::Num6, ShiftAction::ForceShift),
                // JIS '@' (LeftBracket) -> US: Shift + Num2
                Keycode::LeftBracket => KeyMapping::new(Keycode::Num2, ShiftAction::ForceShift),
                // JIS '[' (RightBracket) -> US: LeftBracket (Shift OFF)
                Keycode::RightBracket => {
                    KeyMapping::new(Keycode::LeftBracket, ShiftAction::SuppressShift)
                }
                // JIS ']' (NonUsHash / Backslash) -> US: RightBracket (Shift OFF)
                Keycode::NonUsHash | Keycode::Backslash => {
                    KeyMapping::new(Keycode::RightBracket, ShiftAction::SuppressShift)
                }
                // JIS ':' (Quote) -> US: Shift + Semicolon
                Keycode::Quote => KeyMapping::new(Keycode::Semicolon, ShiftAction::ForceShift),
                // JIS '\' (Intl1Ro / Intl3Yen) -> US: Backslash (Shift OFF)
                Keycode::Intl1Ro | Keycode::Intl3Yen => {
                    KeyMapping::new(Keycode::Backslash, ShiftAction::SuppressShift)
                }
                _ => KeyMapping::passthrough(host_key),
            }
        }
    }

    fn char_to_report(&self, ch: char) -> Option<(Keycode, Modifiers)> {
        // Target OS is US, so clipboard paste uses US character mapping
        UsKeymap.char_to_report(ch)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_jis_to_us_symbol_mapping() {
        let km = JisToUsKeymap;

        // Unshifted JIS symbols -> US
        assert_eq!(
            km.map_key(Keycode::LeftBracket, false), // JIS '@'
            KeyMapping::new(Keycode::Num2, ShiftAction::ForceShift)
        );
        assert_eq!(
            km.map_key(Keycode::Equal, false), // JIS '^'
            KeyMapping::new(Keycode::Num6, ShiftAction::ForceShift)
        );
        assert_eq!(
            km.map_key(Keycode::Quote, false), // JIS ':'
            KeyMapping::new(Keycode::Semicolon, ShiftAction::ForceShift)
        );
        assert_eq!(
            km.map_key(Keycode::RightBracket, false), // JIS '['
            KeyMapping::new(Keycode::LeftBracket, ShiftAction::SuppressShift)
        );
        assert_eq!(
            km.map_key(Keycode::NonUsHash, false), // JIS ']'
            KeyMapping::new(Keycode::RightBracket, ShiftAction::SuppressShift)
        );
        assert_eq!(
            km.map_key(Keycode::Intl3Yen, false), // JIS '\'
            KeyMapping::new(Keycode::Backslash, ShiftAction::SuppressShift)
        );

        // Shifted JIS symbols -> US
        assert_eq!(
            km.map_key(Keycode::Num2, true), // JIS '"'
            KeyMapping::new(Keycode::Quote, ShiftAction::ForceShift)
        );
        assert_eq!(
            km.map_key(Keycode::Num7, true), // JIS '''
            KeyMapping::new(Keycode::Quote, ShiftAction::SuppressShift)
        );
        assert_eq!(
            km.map_key(Keycode::Minus, true), // JIS '='
            KeyMapping::new(Keycode::Equal, ShiftAction::SuppressShift)
        );
        assert_eq!(
            km.map_key(Keycode::LeftBracket, true), // JIS '`'
            KeyMapping::new(Keycode::Grave, ShiftAction::SuppressShift)
        );
        assert_eq!(
            km.map_key(Keycode::Semicolon, true), // JIS '+'
            KeyMapping::new(Keycode::Equal, ShiftAction::ForceShift)
        );
        assert_eq!(
            km.map_key(Keycode::Quote, true), // JIS '*'
            KeyMapping::new(Keycode::Num8, ShiftAction::ForceShift)
        );
        assert_eq!(
            km.map_key(Keycode::Intl1Ro, true), // JIS '_'
            KeyMapping::new(Keycode::Minus, ShiftAction::ForceShift)
        );
        assert_eq!(
            km.map_key(Keycode::Intl3Yen, true), // JIS '|'
            KeyMapping::new(Keycode::Backslash, ShiftAction::ForceShift)
        );
    }
}
