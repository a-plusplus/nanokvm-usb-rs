/// CH9329 Protocol Packet Definitions
///
/// Packet Format:
/// [0..2]: Header (0x57, 0xAB)
/// [2]:    Address (0x00)
/// [3]:    Command ID
/// [4]:    Data Length (N)
/// [5..5+N]: Payload
/// [5+N]:  Checksum (Sum of bytes 0..(5+N-1) & 0xFF)

pub const PACKET_HEADER: [u8; 2] = [0x57, 0xAB];
pub const DEFAULT_ADDRESS: u8 = 0x00;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum CH9329Command {
    GetInfo = 0x01,
    SendKeyboard = 0x02,
    SendMedia = 0x03,
    SendAbsoluteMouse = 0x04,
    SendRelativeMouse = 0x05,
    SendCustomHid = 0x06,
}

impl CH9329Command {
    pub const fn as_u8(self) -> u8 {
        self as u8
    }
}

pub struct Packet;

impl Packet {
    /// Calculate the 8-bit checksum for the packet.
    /// Checksum is the sum of all bytes in the packet modulo 256.
    pub fn calculate_checksum(bytes: &[u8]) -> u8 {
        bytes.iter().fold(0u8, |acc, &b| acc.wrapping_add(b))
    }

    /// Build a complete binary packet ready to be sent over the serial port.
    pub fn build(cmd: CH9329Command, payload: &[u8]) -> Vec<u8> {
        let length = payload.len() as u8;
        let mut packet = Vec::with_capacity(5 + payload.len() + 1);

        packet.extend_from_slice(&PACKET_HEADER);
        packet.push(DEFAULT_ADDRESS);
        packet.push(cmd.as_u8());
        packet.push(length);
        packet.extend_from_slice(payload);

        let checksum = Self::calculate_checksum(&packet);
        packet.push(checksum);

        packet
    }

    /// Verify whether a received response packet is valid.
    pub fn verify_response(bytes: &[u8]) -> bool {
        if bytes.len() < 6 {
            return false;
        }
        if bytes[0..2] != PACKET_HEADER {
            return false;
        }
        let length = bytes[4] as usize;
        if bytes.len() < 5 + length + 1 {
            return false;
        }
        let expected_checksum = Self::calculate_checksum(&bytes[..5 + length]);
        bytes[5 + length] == expected_checksum
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_packet_building_and_checksum() {
        // Test key 'a' press payload (modifiers: 0x00, reserved: 0x00, key: 0x04, remaining: 0)
        let payload = [0x00, 0x00, 0x04, 0x00, 0x00, 0x00, 0x00, 0x00];
        let packet = Packet::build(CH9329Command::SendKeyboard, &payload);

        assert_eq!(&packet[0..2], &PACKET_HEADER);
        assert_eq!(packet[2], 0x00);
        assert_eq!(packet[3], 0x02);
        assert_eq!(packet[4], 0x08);
        assert_eq!(&packet[5..13], &payload);

        // Sum: 0x57 + 0xAB + 0x00 + 0x02 + 0x08 + 0x00 + 0x00 + 0x04 = 0x110 -> 0x10
        assert_eq!(packet[13], 0x10);
        assert!(Packet::verify_response(&packet));
    }
}
