use crate::keymap::Keymap;
use crate::protocol::{
    AbsoluteMouseReport, CH9329Command, KeyboardReport, Keycode, Modifiers, Packet,
    RelativeMouseReport,
};
use anyhow::{Context, Result};
use std::collections::VecDeque;
use std::io::{Read, Write};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

pub const CH340_VID: u16 = 0x1A86;
pub const CH340_PID: u16 = 0x7523;

#[derive(Debug, Clone)]
pub struct SerialPortDescriptor {
    pub port_name: String,
    pub port_type: String,
    pub is_ch340: bool,
}

impl SerialPortDescriptor {
    pub fn display_label(&self) -> String {
        if self.is_ch340 {
            format!("{} [CH340 / NanoKVM-USB]", self.port_name)
        } else {
            format!("{} [{}]", self.port_name, self.port_type)
        }
    }
}

/// Enumerate all available serial ports on the system
pub fn list_serial_ports() -> Result<Vec<SerialPortDescriptor>> {
    let ports = serialport::available_ports().context("Failed to query available serial ports")?;

    let descriptors = ports
        .into_iter()
        .map(|p| {
            let mut is_ch340 = false;
            let port_type = match p.port_type {
                serialport::SerialPortType::UsbPort(info) => {
                    if info.vid == CH340_VID && info.pid == CH340_PID {
                        is_ch340 = true;
                    }
                    format!(
                        "USB (VID:{:04X} PID:{:04X} Mfr:{} Prod:{})",
                        info.vid,
                        info.pid,
                        info.manufacturer.unwrap_or_default(),
                        info.product.unwrap_or_default()
                    )
                }
                serialport::SerialPortType::PciPort => "PCI".to_string(),
                serialport::SerialPortType::BluetoothPort => "Bluetooth".to_string(),
                serialport::SerialPortType::Unknown => "Unknown".to_string(),
            };
            SerialPortDescriptor {
                port_name: p.port_name,
                port_type,
                is_ch340,
            }
        })
        .collect();

    Ok(descriptors)
}

/// NanoKVM Serial Connection Manager
pub struct NanoKvmSerial {
    port: Box<dyn serialport::SerialPort>,
    port_name: String,
    baud_rate: u32,
}

impl NanoKvmSerial {
    /// Open a serial port with the specified baud rate (default: 57600 for NanoKVM-USB / CH9329)
    pub fn open(port_name: &str, baud_rate: u32) -> Result<Self> {
        let port = serialport::new(port_name, baud_rate)
            .timeout(Duration::from_millis(50))
            .open()
            .with_context(|| {
                format!("Failed to open serial port '{port_name}' at {baud_rate} baud")
            })?;

        Ok(Self {
            port,
            port_name: port_name.to_string(),
            baud_rate,
        })
    }

    pub fn port_name(&self) -> &str {
        &self.port_name
    }

    pub fn baud_rate(&self) -> u32 {
        self.baud_rate
    }

    /// Send raw packet bytes and flush OS buffers
    pub fn send_raw(&mut self, packet: &[u8]) -> Result<()> {
        tracing::debug!("TX: {:02X?}", packet);
        self.port
            .write_all(packet)
            .context("Failed to write packet to serial port")?;
        self.port.flush().context("Failed to flush serial port")?;
        Ok(())
    }

    /// Send raw packet bytes without blocking on OS FlushFileBuffers (for low-latency interactive HID)
    pub fn send_raw_no_flush(&mut self, packet: &[u8]) -> Result<()> {
        tracing::debug!("TX (fast): {:02X?}", packet);
        self.port
            .write_all(packet)
            .context("Failed to write packet to serial port")?;
        Ok(())
    }

    /// Send a keyboard report packet without waiting for ACK (for low-latency interactive input)
    pub fn send_keyboard_report_fast(&mut self, report: &KeyboardReport) -> Result<()> {
        let packet = report.to_packet();
        self.send_raw(&packet)
    }

    /// Send an absolute mouse report without waiting for ACK (for low-latency pointer tracking)
    pub fn send_absolute_mouse_fast(&mut self, report: &AbsoluteMouseReport) -> Result<()> {
        let packet = report.to_packet();
        self.send_raw(&packet)
    }

    /// Send a keyboard report packet and read chip ACK
    pub fn send_keyboard_report(&mut self, report: &KeyboardReport) -> Result<Option<u8>> {
        let packet = report.to_packet();
        tracing::info!("TX Keyboard Packet: {:02X?}", packet);
        self.send_raw(&packet)?;

        // Short sleep to allow CH9329 to process and respond
        std::thread::sleep(Duration::from_millis(10));

        let mut buf = [0u8; 16];
        match self.port.read(&mut buf) {
            Ok(n) if n > 0 => {
                tracing::info!("RX Response ({} bytes): {:02X?}", n, &buf[..n]);
                if n >= 6 {
                    Ok(Some(buf[5]))
                } else {
                    Ok(None)
                }
            }
            Ok(_) => {
                tracing::debug!("RX: No bytes");
                Ok(None)
            }
            Err(ref e) if e.kind() == std::io::ErrorKind::TimedOut => {
                tracing::debug!("RX Timed out");
                Ok(None)
            }
            Err(e) => {
                tracing::warn!("RX Error: {e}");
                Ok(None)
            }
        }
    }

    /// Send relative mouse report
    pub fn send_relative_mouse(&mut self, report: &RelativeMouseReport) -> Result<Option<u8>> {
        let packet = report.to_packet();
        tracing::info!("TX Relative Mouse Packet: {:02X?}", packet);
        self.send_raw(&packet)?;

        std::thread::sleep(Duration::from_millis(10));

        let mut buf = [0u8; 16];
        match self.port.read(&mut buf) {
            Ok(n) if n >= 6 => {
                tracing::info!("RX Mouse Response ({} bytes): {:02X?}", n, &buf[..n]);
                Ok(Some(buf[5]))
            }
            _ => Ok(None),
        }
    }

    /// Simulate a single key tap (press then release with a delay)
    pub fn tap_key(&mut self, keycode: Keycode, modifiers: Modifiers, hold_ms: u64) -> Result<()> {
        let press_report = KeyboardReport::single_key(keycode, modifiers);
        self.send_keyboard_report(&press_report)?;

        std::thread::sleep(Duration::from_millis(hold_ms.max(50)));

        let release_report = KeyboardReport::release_all();
        self.send_keyboard_report(&release_report)?;
        Ok(())
    }

    /// Send a sequence of ASCII characters using the specified keymap
    pub fn send_text(&mut self, text: &str, keymap: &dyn Keymap) -> Result<usize> {
        let mut sent_count = 0;
        let normalized = text.replace("\r\n", "\n");
        for ch in normalized.chars() {
            if let Some((keycode, mods)) = keymap.char_to_report(ch) {
                self.tap_key(keycode, mods, 30)?;
                std::thread::sleep(Duration::from_millis(20));
                sent_count += 1;
            } else {
                tracing::warn!("Skipping unmappable character: '{}'", ch);
            }
        }
        Ok(sent_count)
    }

    /// Flush any remaining bytes in the serial read buffer
    pub fn drain_input(&mut self) -> Result<()> {
        let mut buf = [0u8; 64];
        while let Ok(n) = self.port.read(&mut buf) {
            if n == 0 {
                break;
            }
        }
        Ok(())
    }

    /// Query CH9329 chip info and parse status
    pub fn query_chip_info(&mut self) -> Result<Option<Vec<u8>>> {
        self.drain_input()?;

        let packet = Packet::build(CH9329Command::GetInfo, &[]);
        tracing::info!("TX GetInfo Packet: {:02X?}", packet);
        self.send_raw(&packet)?;

        std::thread::sleep(Duration::from_millis(20));

        let mut buf = [0u8; 64];
        match self.port.read(&mut buf) {
            Ok(n) if n > 0 => {
                let response = &buf[..n];
                tracing::info!("RX GetInfo Response ({} bytes): {:02X?}", n, response);
                if n >= 7 && response[0..2] == [0x57, 0xAB] && response[3] == 0x81 {
                    let version = response[5];
                    let usb_status = response[6];
                    let led_status = if n >= 8 { response[7] } else { 0 };
                    tracing::info!(
                        "-> Chip Version: 0x{:02X}, USB Connection Status: {} (0x{:02X}), Keyboard LEDs: 0x{:02X}",
                        version,
                        if usb_status == 0x01 { "CONNECTED" } else { "NOT CONNECTED" },
                        usb_status,
                        led_status
                    );
                }
                Ok(Some(response.to_vec()))
            }
            Ok(_) => Ok(None),
            Err(ref e) if e.kind() == std::io::ErrorKind::TimedOut => Ok(None),
            Err(e) => Err(anyhow::anyhow!("Serial read error: {e}")),
        }
    }
}

/// Priority commands sent over the async HID worker (never coalesced/dropped)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HidCommand {
    Keyboard(KeyboardReport),
    KeyboardTap {
        report: KeyboardReport,
        hold: Duration,
    },
    AbsoluteMouseEvent(AbsoluteMouseReport),
    RelativeMouse(RelativeMouseReport),
}

#[derive(Debug, PartialEq, Eq)]
enum HidWorkItem {
    Packet(Vec<u8>),
    KeyTap {
        press_packet: Vec<u8>,
        release_packet: Vec<u8>,
        hold: Duration,
    },
}

#[derive(Default)]
struct HidQueueState {
    commands: VecDeque<HidCommand>,
    latest_mouse_move: Option<AbsoluteMouseReport>,
    shutdown: bool,
}

impl HidQueueState {
    /// Pop next work item to transmit: discrete commands (keys/clicks/wheel/taps) first,
    /// then the latest coalesced mouse move position.
    fn pop_next_item(&mut self) -> Option<HidWorkItem> {
        if let Some(cmd) = self.commands.pop_front() {
            return Some(match cmd {
                HidCommand::Keyboard(r) => HidWorkItem::Packet(r.to_packet()),
                HidCommand::KeyboardTap { report, hold } => HidWorkItem::KeyTap {
                    press_packet: report.to_packet(),
                    release_packet: KeyboardReport::release_all().to_packet(),
                    hold,
                },
                HidCommand::AbsoluteMouseEvent(r) => HidWorkItem::Packet(r.to_packet()),
                HidCommand::RelativeMouse(r) => HidWorkItem::Packet(r.to_packet()),
            });
        }
        self.latest_mouse_move
            .take()
            .map(|r| HidWorkItem::Packet(r.to_packet()))
    }
}

/// Non-blocking HID sender that offloads serial I/O to a dedicated worker thread.
/// Pure mouse motion updates overwrite a single latest-position slot to avoid queue lag,
/// while keyboard events, button clicks, and scroll wheel events are sent in FIFO order.
pub struct AsyncHidSender {
    state: Arc<(Mutex<HidQueueState>, Condvar)>,
    last_error: Arc<Mutex<Option<String>>>,
    worker: Option<JoinHandle<()>>,
}

impl AsyncHidSender {
    pub fn spawn(mut serial: NanoKvmSerial) -> Result<Self> {
        let state = Arc::new((Mutex::new(HidQueueState::default()), Condvar::new()));
        let last_error = Arc::new(Mutex::new(None));

        let worker_state = Arc::clone(&state);
        let worker_err = Arc::clone(&last_error);

        let handle = thread::Builder::new()
            .name("nanokvm-hid-sender".to_string())
            .spawn(move || {
                let (lock, cvar) = &*worker_state;
                loop {
                    let item = {
                        let mut guard = match lock.lock() {
                            Ok(g) => g,
                            Err(_) => break,
                        };
                        while guard.commands.is_empty()
                            && guard.latest_mouse_move.is_none()
                            && !guard.shutdown
                        {
                            guard = match cvar.wait(guard) {
                                Ok(g) => g,
                                Err(_) => return,
                            };
                        }
                        if guard.shutdown && guard.commands.is_empty() {
                            break;
                        }
                        guard.pop_next_item()
                    };

                    if let Some(work) = item {
                        let send_res = match work {
                            HidWorkItem::Packet(bytes) => serial.send_raw_no_flush(&bytes),
                            HidWorkItem::KeyTap {
                                press_packet,
                                release_packet,
                                hold,
                            } => serial.send_raw_no_flush(&press_packet).and_then(|_| {
                                thread::sleep(hold);
                                serial.send_raw_no_flush(&release_packet)
                            }),
                        };
                        if let Err(e) = send_res {
                            let msg = format!("HID send error: {e}");
                            tracing::error!("{msg}");
                            if let Ok(mut err_slot) = worker_err.lock() {
                                *err_slot = Some(msg);
                            }
                        }
                    }
                }
                tracing::info!("HID sender thread stopped.");
            })
            .context("Failed to spawn HID sender thread")?;

        Ok(Self {
            state,
            last_error,
            worker: Some(handle),
        })
    }

    pub fn send_keyboard(&self, report: KeyboardReport) {
        let (lock, cvar) = &*self.state;
        if let Ok(mut guard) = lock.lock() {
            guard.commands.push_back(HidCommand::Keyboard(report));
            cvar.notify_one();
        }
    }

    /// Press a key combination, hold for `hold` on the worker thread, then release all keys
    pub fn send_keyboard_tap(&self, report: KeyboardReport, hold: Duration) {
        let (lock, cvar) = &*self.state;
        if let Ok(mut guard) = lock.lock() {
            guard
                .commands
                .push_back(HidCommand::KeyboardTap { report, hold });
            cvar.notify_one();
        }
    }

    /// Queue a button click / release / scroll wheel event (guaranteed delivery, clears stale move)
    pub fn send_absolute_mouse_event(&self, report: AbsoluteMouseReport) {
        let (lock, cvar) = &*self.state;
        if let Ok(mut guard) = lock.lock() {
            guard.latest_mouse_move = None;
            guard
                .commands
                .push_back(HidCommand::AbsoluteMouseEvent(report));
            cvar.notify_one();
        }
    }

    /// Coalesce a pure mouse movement update into the latest-position slot
    pub fn send_absolute_mouse_move(&self, report: AbsoluteMouseReport) {
        let (lock, cvar) = &*self.state;
        if let Ok(mut guard) = lock.lock() {
            guard.latest_mouse_move = Some(report);
            cvar.notify_one();
        }
    }

    pub fn send_relative_mouse(&self, report: RelativeMouseReport) {
        let (lock, cvar) = &*self.state;
        if let Ok(mut guard) = lock.lock() {
            guard.commands.push_back(HidCommand::RelativeMouse(report));
            cvar.notify_one();
        }
    }

    pub fn take_last_error(&self) -> Option<String> {
        self.last_error.lock().ok().and_then(|mut g| g.take())
    }
}

impl Drop for AsyncHidSender {
    fn drop(&mut self) {
        let (lock, cvar) = &*self.state;
        if let Ok(mut guard) = lock.lock() {
            guard.shutdown = true;
            cvar.notify_all();
        }
        if let Some(handle) = self.worker.take() {
            let _ = handle.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::MouseButton;

    #[test]
    fn test_hid_queue_priority_and_coalescing() {
        let mut q = HidQueueState::default();
        let m1 = AbsoluteMouseReport::new(MouseButton::NONE, 100, 100, 0);
        let m2 = AbsoluteMouseReport::new(MouseButton::NONE, 500, 600, 0);
        let k1 = KeyboardReport::single_key(Keycode::A, Modifiers::NONE);

        // Coalesce mouse moves: only m2 should remain
        q.latest_mouse_move = Some(m1);
        q.latest_mouse_move = Some(m2);
        // Discrete keyboard command should take priority over mouse move
        q.commands.push_back(HidCommand::Keyboard(k1));

        assert_eq!(q.pop_next_item(), Some(HidWorkItem::Packet(k1.to_packet())));
        assert_eq!(q.pop_next_item(), Some(HidWorkItem::Packet(m2.to_packet())));
        assert_eq!(q.pop_next_item(), None);
    }
}
