use super::packet::{CH9329Command, Packet};

/// Mouse button flags
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct MouseButton(pub u8);

impl MouseButton {
    pub const NONE: Self = Self(0);
    pub const LEFT: Self = Self(1 << 0);
    pub const RIGHT: Self = Self(1 << 1);
    pub const MIDDLE: Self = Self(1 << 2);

    pub fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }
}

/// Relative Mouse Report for CH9329 (Cmd: 0x05, Length: 5)
///
/// Byte 0: Mode (0x01 = relative)
/// Byte 1: Buttons bitmask (Left, Right, Middle)
/// Byte 2: X-axis movement (-127..127)
/// Byte 3: Y-axis movement (-127..127)
/// Byte 4: Wheel movement (-127..127)
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct RelativeMouseReport {
    pub buttons: MouseButton,
    pub x: i8,
    pub y: i8,
    pub wheel: i8,
}

impl RelativeMouseReport {
    pub fn new(buttons: MouseButton, x: i8, y: i8, wheel: i8) -> Self {
        Self { buttons, x, y, wheel }
    }

    pub fn to_payload(&self) -> [u8; 5] {
        [
            0x01, // Relative mode
            self.buttons.0,
            self.x as u8,
            self.y as u8,
            self.wheel as u8,
        ]
    }

    pub fn to_packet(&self) -> Vec<u8> {
        Packet::build(CH9329Command::SendRelativeMouse, &self.to_payload())
    }
}

/// Absolute Mouse Report for CH9329 (Cmd: 0x04, Length: 7)
///
/// Byte 0: Mode (0x02 = absolute)
/// Byte 1: Buttons bitmask
/// Bytes 2..3: X coordinate (0..4095, Little-Endian)
/// Bytes 4..5: Y coordinate (0..4095, Little-Endian)
/// Byte 6: Wheel movement
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct AbsoluteMouseReport {
    pub buttons: MouseButton,
    pub x: u16,
    pub y: u16,
    pub wheel: i8,
}

impl AbsoluteMouseReport {
    pub fn new(buttons: MouseButton, x: u16, y: u16, wheel: i8) -> Self {
        Self {
            buttons,
            x: x.min(4095),
            y: y.min(4095),
            wheel,
        }
    }

    pub fn to_payload(&self) -> [u8; 7] {
        let x_bytes = self.x.to_le_bytes();
        let y_bytes = self.y.to_le_bytes();
        [
            0x02, // Absolute mode
            self.buttons.0,
            x_bytes[0],
            x_bytes[1],
            y_bytes[0],
            y_bytes[1],
            self.wheel as u8,
        ]
    }

    pub fn to_packet(&self) -> Vec<u8> {
        Packet::build(CH9329Command::SendAbsoluteMouse, &self.to_payload())
    }
}
