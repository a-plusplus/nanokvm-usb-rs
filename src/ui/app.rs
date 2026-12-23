use crate::config::{AppConfig, ShortcutConfig};
use crate::device::{
    create_default_camera, list_serial_ports, AsyncHidSender, CameraDescriptor, CameraDevice,
    NanoKvmSerial, SerialPortDescriptor,
};
use crate::keymap::{resolve_keymap, KeyboardLayout, Keymap};
#[cfg(feature = "gui")]
use crate::protocol::AbsoluteMouseReport;
use crate::protocol::{KeyboardReport, Keycode, Modifiers, MouseButton, RelativeMouseReport};
use std::time::{Duration, Instant};

#[derive(Debug, Clone)]
struct PasteJob {
    prefix_keys: Vec<Keycode>,
    prefix_index: usize,
    chars: Vec<char>,
    index: usize,
    key_down: bool,
    next_step_at: Instant,
    sent_count: usize,
}

/// Tracks up to 6 simultaneous pressed keys (6KRO) and live modifier state,
/// emitting a new `KeyboardReport` only when the HID state actually changes.
#[derive(Debug, Default)]
pub struct KeyboardStateTracker {
    /// Pairs of (host_keycode, mapped_target_keycode)
    pressed: Vec<(Keycode, Keycode)>,
    last_sent: KeyboardReport,
}

impl KeyboardStateTracker {
    pub fn is_host_key_pressed(&self, host_key: Keycode) -> bool {
        self.pressed.iter().any(|(h, _)| *h == host_key)
    }

    pub fn on_key_event(
        &mut self,
        host_key: Keycode,
        is_pressed: bool,
        host_mods: Modifiers,
        keymap: &dyn Keymap,
    ) -> Option<KeyboardReport> {
        let shift_held =
            host_mods.contains(Modifiers::LEFT_SHIFT) || host_mods.contains(Modifiers::RIGHT_SHIFT);
        let non_shift_mod = host_mods.contains(Modifiers::LEFT_CTRL)
            || host_mods.contains(Modifiers::RIGHT_CTRL)
            || host_mods.contains(Modifiers::LEFT_ALT)
            || host_mods.contains(Modifiers::RIGHT_ALT)
            || host_mods.contains(Modifiers::LEFT_GUI)
            || host_mods.contains(Modifiers::RIGHT_GUI);

        let effective_mods = if is_pressed {
            let (target_key, mods) = if non_shift_mod {
                // Bypass character-level layout remapping for Ctrl/Alt/Win shortcuts (e.g. Alt+` for IME)
                (host_key, host_mods)
            } else {
                let mapping = keymap.map_key(host_key, shift_held);
                (mapping.keycode, mapping.apply_modifiers(host_mods))
            };
            if let Some(entry) = self.pressed.iter_mut().find(|(h, _)| *h == host_key) {
                entry.1 = target_key;
            } else if self.pressed.len() < 6 {
                self.pressed.push((host_key, target_key));
            }
            mods
        } else {
            self.pressed.retain(|(h, _)| *h != host_key);
            host_mods
        };

        self.emit_if_changed(effective_mods)
    }

    /// Synchronize modifier-only changes (e.g. holding Ctrl/Shift/Alt for Ctrl+Click or Ctrl+Scroll)
    pub fn sync_modifiers(&mut self, host_mods: Modifiers) -> Option<KeyboardReport> {
        // Only emit modifier-only transitions when no normal keys are currently overriding Shift
        if self.pressed.is_empty() {
            self.emit_if_changed(host_mods)
        } else {
            None
        }
    }

    /// Release all tracked keys and emit an empty report if anything was held
    pub fn release_all(&mut self) -> Option<KeyboardReport> {
        self.pressed.clear();
        let empty = KeyboardReport::release_all();
        if self.last_sent != empty {
            self.last_sent = empty;
            Some(empty)
        } else {
            None
        }
    }

    fn emit_if_changed(&mut self, mods: Modifiers) -> Option<KeyboardReport> {
        let mapped_keys: Vec<Keycode> = self.pressed.iter().map(|(_, m)| *m).collect();
        let report = KeyboardReport::from_keys(&mapped_keys, mods);
        if report != self.last_sent {
            self.last_sent = report;
            Some(report)
        } else {
            None
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VideoResolutionPreset {
    Fhd1080p,
    Hd720p,
    Sd480p,
}

impl VideoResolutionPreset {
    pub fn dimensions(self) -> (u32, u32) {
        match self {
            VideoResolutionPreset::Fhd1080p => (1920, 1080),
            VideoResolutionPreset::Hd720p => (1280, 720),
            VideoResolutionPreset::Sd480p => (640, 480),
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            VideoResolutionPreset::Fhd1080p => "1920x1080",
            VideoResolutionPreset::Hd720p => "1280x720",
            VideoResolutionPreset::Sd480p => "640x480",
        }
    }

    pub fn from_label(s: &str) -> Self {
        match s {
            "1280x720" => VideoResolutionPreset::Hd720p,
            "640x480" => VideoResolutionPreset::Sd480p,
            _ => VideoResolutionPreset::Fhd1080p,
        }
    }
}

/// NanoKVM-USB Desktop Application State
pub struct NanoKvmApp {
    pub selected_port: Option<String>,
    pub baud_rate: u32,
    pub hid: Option<AsyncHidSender>,
    pub available_ports: Vec<SerialPortDescriptor>,
    pub host_layout: KeyboardLayout,
    pub target_layout: KeyboardLayout,
    pub status_message: String,
    pub capture_keyboard: bool,
    pub capture_mouse: bool,
    pub auto_capture_on_connect: bool,
    pub paste_ime_off: bool,
    pub delay_3s: bool,
    pub test_text: String,
    pub custom_shortcuts: Vec<ShortcutConfig>,
    keyboard_tracker: KeyboardStateTracker,
    paste_job: Option<PasteJob>,
    #[cfg(feature = "gui")]
    last_mouse_report: Option<AbsoluteMouseReport>,
    #[cfg(feature = "gui")]
    last_mouse_sent_at: Instant,

    // Mouse jiggler state
    pub jiggler_enabled: bool,
    pub jiggler_interval_secs: u64,
    last_hid_activity_at: Instant,
    jiggler_step_positive: bool,

    // UI layout state
    pub show_settings: bool,
    pub toolbar_collapsed: bool,

    // Persistent config tracking
    window_width: Option<u32>,
    window_height: Option<u32>,
    #[cfg(feature = "gui")]
    pending_window_save_at: Option<Instant>,
    last_saved_config: AppConfig,
    config_path_display: String,

    // Video capture state
    pub camera: Box<dyn CameraDevice>,
    pub available_cameras: Vec<CameraDescriptor>,
    pub selected_camera: Option<usize>,
    pub selected_resolution: VideoResolutionPreset,
    pub target_fps: u32,
    pub video_resolution: Option<(u32, u32)>,
    pub current_fps: f32,
    fps_frames: u32,
    fps_last_tick: Instant,
    #[cfg(feature = "gui")]
    video_texture: Option<egui::TextureHandle>,
    #[cfg(feature = "gui")]
    camera_notify_registered: bool,
    #[cfg(feature = "gui")]
    theme_applied: bool,
}

impl NanoKvmApp {
    pub fn new() -> Self {
        let cfg = AppConfig::load_or_default();
        let config_path_display = AppConfig::default_path().display().to_string();

        let available_ports = list_serial_ports().unwrap_or_default();
        let saved_port = cfg.port_name.as_ref().and_then(|saved| {
            available_ports
                .iter()
                .find(|p| &p.port_name == saved)
                .map(|p| p.port_name.clone())
        });
        let default_port = saved_port.or_else(|| {
            available_ports
                .iter()
                .find(|p| p.is_ch340)
                .or_else(|| available_ports.first())
                .map(|p| p.port_name.clone())
        });

        let camera = create_default_camera();
        let available_cameras = camera.list_cameras().unwrap_or_default();
        let saved_camera = cfg.camera_name.as_ref().and_then(|saved| {
            available_cameras
                .iter()
                .find(|c| &c.name == saved)
                .map(|c| c.index)
        });
        let default_camera = saved_camera.or_else(|| {
            available_cameras
                .iter()
                .find(|c| c.is_likely_capture_card())
                .or_else(|| available_cameras.first())
                .map(|c| c.index)
        });

        let host_layout = KeyboardLayout::from_str_lossy(&cfg.host_keymap, KeyboardLayout::Us);
        let target_layout = KeyboardLayout::from_str_lossy(&cfg.keymap, KeyboardLayout::Jis);
        let selected_resolution = VideoResolutionPreset::from_label(&cfg.resolution);
        let target_fps = match cfg.target_fps {
            60 | 30 | 15 => cfg.target_fps,
            _ => 30,
        };
        let jiggler_interval_secs = match cfg.jiggler_interval_secs {
            30 | 60 | 120 | 300 => cfg.jiggler_interval_secs,
            _ => 60,
        };

        let mut app = Self {
            selected_port: default_port,
            baud_rate: cfg.baud_rate,
            hid: None,
            available_ports,
            host_layout,
            target_layout,
            status_message: "Ready. Click Connect and Start Video to begin.".to_string(),
            capture_keyboard: false,
            capture_mouse: false,
            auto_capture_on_connect: cfg.auto_capture_on_connect,
            paste_ime_off: cfg.paste_ime_off,
            delay_3s: cfg.delay_3s,
            test_text: "Hello, NanoKVM!".to_string(),
            custom_shortcuts: cfg.shortcuts.clone(),
            keyboard_tracker: KeyboardStateTracker::default(),
            paste_job: None,
            #[cfg(feature = "gui")]
            last_mouse_report: None,
            #[cfg(feature = "gui")]
            last_mouse_sent_at: Instant::now(),
            jiggler_enabled: cfg.jiggler_enabled,
            jiggler_interval_secs,
            last_hid_activity_at: Instant::now(),
            jiggler_step_positive: true,
            show_settings: false,
            toolbar_collapsed: false,
            window_width: cfg.window_width,
            window_height: cfg.window_height,
            #[cfg(feature = "gui")]
            pending_window_save_at: None,
            last_saved_config: cfg,
            config_path_display,
            camera,
            available_cameras,
            selected_camera: default_camera,
            selected_resolution,
            target_fps,
            video_resolution: None,
            current_fps: 0.0,
            fps_frames: 0,
            fps_last_tick: Instant::now(),
            #[cfg(feature = "gui")]
            video_texture: None,
            #[cfg(feature = "gui")]
            camera_notify_registered: false,
            #[cfg(feature = "gui")]
            theme_applied: false,
        };
        // Snapshot initial resolved state so startup doesn't unnecessarily rewrite config
        app.last_saved_config = app.to_config();
        app
    }

    pub fn to_config(&self) -> AppConfig {
        let camera_name = self.selected_camera.and_then(|idx| {
            self.available_cameras
                .iter()
                .find(|c| c.index == idx)
                .map(|c| c.name.clone())
        });
        AppConfig {
            port_name: self.selected_port.clone(),
            baud_rate: self.baud_rate,
            camera_name,
            resolution: self.selected_resolution.label().to_string(),
            target_fps: self.target_fps,
            host_keymap: self.host_layout.as_str().to_string(),
            keymap: self.target_layout.as_str().to_string(),
            auto_capture_on_connect: self.auto_capture_on_connect,
            paste_ime_off: self.paste_ime_off,
            jiggler_enabled: self.jiggler_enabled,
            jiggler_interval_secs: self.jiggler_interval_secs,
            delay_3s: self.delay_3s,
            window_width: self.window_width,
            window_height: self.window_height,
            shortcuts: self.custom_shortcuts.clone(),
        }
    }

    pub fn save_config_if_changed(&mut self) {
        let current = self.to_config();
        if current != self.last_saved_config {
            match current.save() {
                Ok(_) => {
                    tracing::debug!("Saved config to {}", self.config_path_display);
                    self.last_saved_config = current;
                }
                Err(e) => {
                    tracing::warn!("Failed to save config: {e}");
                }
            }
        }
    }

    fn active_keymap(&self) -> Box<dyn Keymap> {
        resolve_keymap(self.host_layout, self.target_layout)
    }

    pub fn refresh_ports(&mut self) {
        match list_serial_ports() {
            Ok(ports) => {
                self.available_ports = ports;
                if self.selected_port.is_none()
                    || !self
                        .available_ports
                        .iter()
                        .any(|p| Some(&p.port_name) == self.selected_port.as_ref())
                {
                    self.selected_port = self
                        .available_ports
                        .iter()
                        .find(|p| p.is_ch340)
                        .or_else(|| self.available_ports.first())
                        .map(|p| p.port_name.clone());
                }
                self.status_message =
                    format!("Found {} serial port(s).", self.available_ports.len());
            }
            Err(e) => {
                self.status_message = format!("Error listing ports: {e}");
            }
        }
    }

    pub fn refresh_cameras(&mut self) {
        match self.camera.list_cameras() {
            Ok(cams) => {
                self.available_cameras = cams;
                if self.selected_camera.is_none()
                    || !self
                        .available_cameras
                        .iter()
                        .any(|c| Some(c.index) == self.selected_camera)
                {
                    self.selected_camera = self
                        .available_cameras
                        .iter()
                        .find(|c| c.is_likely_capture_card())
                        .or_else(|| self.available_cameras.first())
                        .map(|c| c.index);
                }
                self.status_message = format!("Found {} camera(s).", self.available_cameras.len());
            }
            Err(e) => {
                self.status_message = format!("Error listing cameras: {e}");
            }
        }
    }

    pub fn start_camera(&mut self) {
        let Some(index) = self.selected_camera else {
            self.status_message = "No camera selected.".to_string();
            return;
        };
        let (width, height) = self.selected_resolution.dimensions();
        let fps = self.target_fps;
        match self.camera.start_capture(index, width, height, fps) {
            Ok(_) => {
                self.fps_frames = 0;
                self.fps_last_tick = Instant::now();
                self.current_fps = 0.0;
                self.status_message =
                    format!("Camera [{index}] started (requested {width}x{height} @ {fps} FPS).");
            }
            Err(e) => {
                self.status_message = format!("Camera start failed: {e}");
            }
        }
    }

    pub fn stop_camera(&mut self) {
        if let Err(e) = self.camera.stop_capture() {
            self.status_message = format!("Camera stop error: {e}");
        } else {
            self.video_resolution = None;
            self.current_fps = 0.0;
            #[cfg(feature = "gui")]
            {
                self.video_texture = None;
            }
            self.status_message = "Camera stopped.".to_string();
        }
    }

    pub fn connect(&mut self) {
        if let Some(ref port_name) = self.selected_port {
            match NanoKvmSerial::open(port_name, self.baud_rate) {
                Ok(mut serial) => {
                    let chip_note = match serial.query_chip_info() {
                        Ok(Some(resp)) if resp.len() >= 7 && resp[3] == 0x81 => {
                            let usb_connected = resp[6] == 0x01;
                            format!(
                                " (CH9329 v0x{:02X}, USB: {})",
                                resp[5],
                                if usb_connected {
                                    "CONNECTED"
                                } else {
                                    "NOT CONNECTED"
                                }
                            )
                        }
                        _ => String::new(),
                    };
                    match AsyncHidSender::spawn(serial) {
                        Ok(hid) => {
                            self.status_message = format!(
                                "Connected to {port_name} @ {} baud{chip_note}",
                                self.baud_rate
                            );
                            self.hid = Some(hid);
                            self.last_hid_activity_at = Instant::now();
                            if self.auto_capture_on_connect {
                                self.capture_keyboard = true;
                                self.capture_mouse = true;
                            }
                        }
                        Err(e) => {
                            self.status_message = format!("Failed to start HID worker: {e}");
                        }
                    }
                }
                Err(e) => {
                    self.status_message = format!("Connection failed: {e}");
                }
            }
        }
    }

    pub fn disconnect(&mut self) {
        self.cancel_paste();
        self.keyboard_tracker.release_all();
        self.capture_keyboard = false;
        self.capture_mouse = false;
        self.hid = None;
        self.status_message = "Disconnected.".to_string();
    }

    pub fn release_all_keys(&mut self) {
        self.keyboard_tracker.release_all();
        if let Some(ref hid) = self.hid {
            hid.send_keyboard(KeyboardReport::release_all());
            self.status_message = "Released all keys.".to_string();
        }
    }

    pub fn send_test_key(&mut self, keycode: Keycode) {
        let Some(ref hid) = self.hid else {
            self.status_message = "Cannot send key: Serial port not connected.".to_string();
            return;
        };
        let active_keymap = self.active_keymap();
        let mapping = active_keymap.map_key(keycode, false);
        let mods = mapping.apply_modifiers(Modifiers::NONE);

        hid.send_keyboard(KeyboardReport::single_key(mapping.keycode, mods));
        hid.send_keyboard(KeyboardReport::release_all());
        self.status_message = format!(
            "Sent test key: {:?} with mods 0x{:02X}",
            mapping.keycode, mods.0
        );
    }

    pub fn send_test_mouse_nudge(&mut self) {
        if let Some(ref hid) = self.hid {
            hid.send_relative_mouse(RelativeMouseReport::new(MouseButton::NONE, 40, 40, 0));
            hid.send_relative_mouse(RelativeMouseReport::new(MouseButton::NONE, -40, -40, 0));
            self.status_message = "Mouse nudge (+40,+40 -> back) sent.".to_string();
        } else {
            self.status_message = "Cannot send mouse: Serial port not connected.".to_string();
        }
    }

    pub fn start_text_paste(&mut self, text: String) {
        if self.hid.is_none() {
            self.status_message = "Cannot paste: Serial port not connected.".to_string();
            return;
        }
        let normalized = text.replace("\r\n", "\n");
        let chars: Vec<char> = normalized.chars().collect();
        if chars.is_empty() {
            self.status_message = "Paste skipped: text is empty.".to_string();
            return;
        }
        let start_delay = if self.delay_3s {
            Duration::from_secs(3)
        } else {
            Duration::from_millis(50)
        };
        let total = chars.len();
        let prefix_keys = if self.paste_ime_off {
            // Idempotent IME OFF keys: NonConvert (Windows JIS MS-IME) and Lang2 (macOS Eisu)
            vec![Keycode::Intl5Muhenkan, Keycode::Lang2]
        } else {
            Vec::new()
        };
        self.paste_job = Some(PasteJob {
            prefix_keys,
            prefix_index: 0,
            chars,
            index: 0,
            key_down: false,
            next_step_at: Instant::now() + start_delay,
            sent_count: 0,
        });
        if self.delay_3s {
            self.status_message =
                format!("Scheduled paste ({total} chars) in 3s. Focus the target window now...");
        } else {
            self.status_message = format!("Pasting {total} chars...");
        }
    }

    pub fn cancel_paste(&mut self) {
        if self.paste_job.take().is_some() {
            self.release_all_keys();
            self.status_message = "Paste cancelled.".to_string();
        }
    }

    #[cfg(feature = "gui")]
    pub fn paste_from_clipboard(&mut self) {
        match arboard::Clipboard::new().and_then(|mut cb| cb.get_text()) {
            Ok(text) => self.start_text_paste(text),
            Err(e) => {
                self.status_message = format!("Failed to read clipboard: {e}");
            }
        }
    }

    pub fn process_paste_job(&mut self) -> Option<Duration> {
        let now = Instant::now();
        let Some(ref mut job) = self.paste_job else {
            return None;
        };

        if now < job.next_step_at {
            return Some(job.next_step_at - now);
        }

        let keymap = resolve_keymap(self.host_layout, self.target_layout);

        let Some(ref hid) = self.hid else {
            self.paste_job = None;
            self.status_message = "Paste aborted: serial disconnected.".to_string();
            return None;
        };

        // Phase 1: Optional idempotent IME OFF prefix keys (NonConvert, Lang2)
        if job.prefix_index < job.prefix_keys.len() {
            if job.key_down {
                hid.send_keyboard(KeyboardReport::release_all());
                job.key_down = false;
                job.prefix_index += 1;
                let wait = if job.prefix_index >= job.prefix_keys.len() {
                    Duration::from_millis(30)
                } else {
                    Duration::from_millis(12)
                };
                job.next_step_at = Instant::now() + wait;
                return Some(wait);
            } else {
                let kc = job.prefix_keys[job.prefix_index];
                hid.send_keyboard(KeyboardReport::single_key(kc, Modifiers::NONE));
                job.key_down = true;
                let wait = Duration::from_millis(12);
                job.next_step_at = Instant::now() + wait;
                return Some(wait);
            }
        }

        // Phase 2: Main ASCII text typing
        if job.key_down {
            hid.send_keyboard(KeyboardReport::release_all());
            job.key_down = false;
            job.index += 1;
            job.next_step_at = Instant::now() + Duration::from_millis(20);
            return Some(Duration::from_millis(20));
        }

        while job.index < job.chars.len() {
            let ch = job.chars[job.index];
            if let Some((keycode, mods)) = keymap.char_to_report(ch) {
                let report = KeyboardReport::single_key(keycode, mods);
                hid.send_keyboard(report);
                job.key_down = true;
                job.sent_count += 1;
                job.next_step_at = Instant::now() + Duration::from_millis(25);
                return Some(Duration::from_millis(25));
            } else {
                tracing::warn!("Skipping unmappable char during paste: {:?}", ch);
                job.index += 1;
            }
        }

        let sent = job.sent_count;
        self.paste_job = None;
        self.status_message = format!("Paste completed ({sent} chars sent).");
        None
    }

    pub fn send_shortcut(&mut self, label: &str, keycode: Keycode, mods: Modifiers) {
        if let Some(ref hid) = self.hid {
            self.keyboard_tracker.release_all();
            let report = KeyboardReport::single_key(keycode, mods);
            hid.send_keyboard_tap(report, Duration::from_millis(60));
            self.last_hid_activity_at = Instant::now();
            self.status_message = format!("Sent shortcut: {label}");
        }
    }

    /// Advance mouse jiggler if enabled and idle beyond the configured interval.
    /// Returns remaining duration until the next check so the UI can schedule a wakeup.
    pub fn process_jiggler(&mut self) -> Option<Duration> {
        if !self.jiggler_enabled || self.hid.is_none() {
            return None;
        }
        let interval = Duration::from_secs(self.jiggler_interval_secs.max(5));
        let elapsed = self.last_hid_activity_at.elapsed();
        if elapsed >= interval {
            if let Some(ref hid) = self.hid {
                let dx = if self.jiggler_step_positive { 1 } else { -1 };
                self.jiggler_step_positive = !self.jiggler_step_positive;
                hid.send_relative_mouse(RelativeMouseReport::new(MouseButton::NONE, dx, 0, 0));
                self.last_hid_activity_at = Instant::now();
                tracing::debug!("Mouse jiggler tick (dx={dx})");
            }
            Some(interval)
        } else {
            Some(interval - elapsed)
        }
    }

    #[cfg(feature = "gui")]
    fn record_video_frame_fps(&mut self) {
        self.fps_frames += 1;
        let elapsed = self.fps_last_tick.elapsed();
        if elapsed >= Duration::from_secs(1) {
            self.current_fps = self.fps_frames as f32 / elapsed.as_secs_f32();
            self.fps_frames = 0;
            self.fps_last_tick = Instant::now();
        }
    }
}

impl Default for NanoKvmApp {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for NanoKvmApp {
    fn drop(&mut self) {
        self.save_config_if_changed();
    }
}

#[cfg(feature = "gui")]
fn egui_modifiers_to_hid(m: egui::Modifiers) -> Modifiers {
    let mut out = Modifiers::NONE;
    if m.ctrl {
        out.insert(Modifiers::LEFT_CTRL);
    }
    if m.shift {
        out.insert(Modifiers::LEFT_SHIFT);
    }
    if m.alt {
        out.insert(Modifiers::LEFT_ALT);
    }
    if m.mac_cmd || m.command && !m.ctrl {
        out.insert(Modifiers::LEFT_GUI);
    }
    out
}

#[cfg(feature = "gui")]
fn egui_key_to_hid(key: egui::Key) -> Option<Keycode> {
    use egui::Key;
    Some(match key {
        Key::A => Keycode::A,
        Key::B => Keycode::B,
        Key::C => Keycode::C,
        Key::D => Keycode::D,
        Key::E => Keycode::E,
        Key::F => Keycode::F,
        Key::G => Keycode::G,
        Key::H => Keycode::H,
        Key::I => Keycode::I,
        Key::J => Keycode::J,
        Key::K => Keycode::K,
        Key::L => Keycode::L,
        Key::M => Keycode::M,
        Key::N => Keycode::N,
        Key::O => Keycode::O,
        Key::P => Keycode::P,
        Key::Q => Keycode::Q,
        Key::R => Keycode::R,
        Key::S => Keycode::S,
        Key::T => Keycode::T,
        Key::U => Keycode::U,
        Key::V => Keycode::V,
        Key::W => Keycode::W,
        Key::X => Keycode::X,
        Key::Y => Keycode::Y,
        Key::Z => Keycode::Z,
        Key::Num1 => Keycode::Num1,
        Key::Num2 => Keycode::Num2,
        Key::Num3 => Keycode::Num3,
        Key::Num4 => Keycode::Num4,
        Key::Num5 => Keycode::Num5,
        Key::Num6 => Keycode::Num6,
        Key::Num7 => Keycode::Num7,
        Key::Num8 => Keycode::Num8,
        Key::Num9 => Keycode::Num9,
        Key::Num0 => Keycode::Num0,
        Key::Enter => Keycode::Enter,
        Key::Escape => Keycode::Escape,
        Key::Backspace => Keycode::Backspace,
        Key::Tab => Keycode::Tab,
        Key::Space => Keycode::Space,
        Key::Minus => Keycode::Minus,
        Key::Equals => Keycode::Equal,
        Key::OpenBracket => Keycode::LeftBracket,
        Key::CloseBracket => Keycode::RightBracket,
        Key::Backslash => Keycode::Backslash,
        Key::Semicolon => Keycode::Semicolon,
        Key::Quote => Keycode::Quote,
        Key::Backtick => Keycode::Grave,
        Key::Comma => Keycode::Comma,
        Key::Period => Keycode::Dot,
        Key::Slash => Keycode::Slash,
        Key::F1 => Keycode::F1,
        Key::F2 => Keycode::F2,
        Key::F3 => Keycode::F3,
        Key::F4 => Keycode::F4,
        Key::F5 => Keycode::F5,
        Key::F6 => Keycode::F6,
        Key::F7 => Keycode::F7,
        Key::F8 => Keycode::F8,
        Key::F9 => Keycode::F9,
        Key::F10 => Keycode::F10,
        Key::F11 => Keycode::F11,
        Key::F12 => Keycode::F12,
        Key::Insert => Keycode::Insert,
        Key::Home => Keycode::Home,
        Key::PageUp => Keycode::PageUp,
        Key::Delete => Keycode::Delete,
        Key::End => Keycode::End,
        Key::PageDown => Keycode::PageDown,
        Key::ArrowRight => Keycode::RightArrow,
        Key::ArrowLeft => Keycode::LeftArrow,
        Key::ArrowDown => Keycode::DownArrow,
        Key::ArrowUp => Keycode::UpArrow,
        _ => return None,
    })
}

#[cfg(feature = "gui")]
mod theme {
    use egui::{Color32, Rounding, Stroke, Visuals};

    pub const BG_BASE: Color32 = Color32::from_rgb(0x11, 0x13, 0x17);
    pub const BG_PANEL: Color32 = Color32::from_rgb(0x1a, 0x1d, 0x24);
    pub const BG_TOOLBAR: Color32 = Color32::from_rgb(0x16, 0x19, 0x20);
    pub const BG_INPUT: Color32 = Color32::from_rgb(0x11, 0x14, 0x1a);
    pub const BG_VIEWPORT: Color32 = Color32::from_rgb(0x08, 0x09, 0x0c);
    pub const BORDER: Color32 = Color32::from_rgb(0x2a, 0x2f, 0x3a);
    pub const TEXT_MAIN: Color32 = Color32::from_rgb(0xe6, 0xe9, 0xef);
    pub const TEXT_MUTED: Color32 = Color32::from_rgb(0x93, 0x9b, 0xb0);
    pub const ACCENT: Color32 = Color32::from_rgb(0x3b, 0x82, 0xf6);
    pub const SUCCESS: Color32 = Color32::from_rgb(0x22, 0xc5, 0x5e);
    pub const SUCCESS_BG: Color32 = Color32::from_rgba_premultiplied(0x0b, 0x2a, 0x18, 0xff);
    pub const DANGER_BG: Color32 = Color32::from_rgb(0x3a, 0x1a, 0x1d);
    pub const DANGER_BORDER: Color32 = Color32::from_rgb(0x9b, 0x33, 0x37);
    pub const DANGER_TEXT: Color32 = Color32::from_rgb(0xfc, 0xa5, 0xa5);
    pub const JIGGLER_BG: Color32 = Color32::from_rgb(0x19, 0x28, 0x42);
    pub const JIGGLER_TEXT: Color32 = Color32::from_rgb(0x93, 0xc5, 0xfd);

    pub fn apply(ctx: &egui::Context) {
        let mut visuals = Visuals::dark();
        visuals.panel_fill = BG_PANEL;
        visuals.window_fill = BG_PANEL;
        visuals.extreme_bg_color = BG_INPUT;
        visuals.faint_bg_color = BG_BASE;
        visuals.override_text_color = Some(TEXT_MAIN);
        visuals.window_stroke = Stroke::new(1.0_f32, BORDER);
        visuals.window_rounding = Rounding::same(6.0);
        visuals.menu_rounding = Rounding::same(6.0);

        visuals.widgets.noninteractive.bg_fill = BG_PANEL;
        visuals.widgets.noninteractive.weak_bg_fill = BG_PANEL;
        visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, BORDER);
        visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, TEXT_MAIN);
        visuals.widgets.noninteractive.rounding = Rounding::same(4.0);

        visuals.widgets.inactive.bg_fill = BG_PANEL;
        visuals.widgets.inactive.weak_bg_fill = BG_PANEL;
        visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, BORDER);
        visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, TEXT_MAIN);
        visuals.widgets.inactive.rounding = Rounding::same(4.0);

        visuals.widgets.hovered.bg_fill = Color32::from_rgb(0x23, 0x28, 0x33);
        visuals.widgets.hovered.weak_bg_fill = Color32::from_rgb(0x23, 0x28, 0x33);
        visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, ACCENT);
        visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, Color32::WHITE);
        visuals.widgets.hovered.rounding = Rounding::same(4.0);

        visuals.widgets.active.bg_fill = ACCENT;
        visuals.widgets.active.weak_bg_fill = ACCENT;
        visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, ACCENT);
        visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, Color32::WHITE);
        visuals.widgets.active.rounding = Rounding::same(4.0);

        visuals.selection.bg_fill = ACCENT;
        visuals.selection.stroke = Stroke::new(1.0_f32, Color32::WHITE);

        ctx.set_visuals(visuals);

        let mut style = (*ctx.style()).clone();
        style.spacing.item_spacing = egui::vec2(6.0, 6.0);
        style.spacing.button_padding = egui::vec2(9.0, 4.0);
        ctx.set_style(style);
    }

    pub fn pill_badge(ui: &mut egui::Ui, text: &str, bg: Color32, fg: Color32) {
        egui::Frame::none()
            .fill(bg)
            .rounding(Rounding::same(99.0))
            .inner_margin(egui::Margin::symmetric(8.0, 2.0))
            .show(ui, |ui| {
                ui.label(egui::RichText::new(text).size(11.0).color(fg).strong());
            });
    }

    pub fn primary_button(text: &str) -> egui::Button<'static> {
        egui::Button::new(egui::RichText::new(text.to_string()).color(Color32::WHITE))
            .fill(ACCENT)
            .stroke(Stroke::new(1.0_f32, ACCENT))
            .rounding(Rounding::same(4.0))
    }

    pub fn danger_button(text: &str) -> egui::Button<'static> {
        egui::Button::new(egui::RichText::new(text.to_string()).color(DANGER_TEXT))
            .fill(DANGER_BG)
            .stroke(Stroke::new(1.0_f32, DANGER_BORDER))
            .rounding(Rounding::same(4.0))
    }

    pub fn toggle_button(text: &str, active: bool) -> egui::Button<'static> {
        if active {
            primary_button(text)
        } else {
            egui::Button::new(egui::RichText::new(text.to_string()).color(TEXT_MAIN))
                .fill(BG_PANEL)
                .stroke(Stroke::new(1.0_f32, BORDER))
                .rounding(Rounding::same(4.0))
        }
    }
}

#[cfg(feature = "gui")]
impl eframe::App for NanoKvmApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // Apply pikvm-client-rs aligned dark theme once
        if !self.theme_applied {
            theme::apply(ctx);
            self.theme_applied = true;
        }

        // Register repaint wake-up callback once so new video frames render immediately
        if !self.camera_notify_registered {
            let ctx_clone = ctx.clone();
            self.camera.set_frame_notify(Some(std::sync::Arc::new(move || {
                ctx_clone.request_repaint();
            })));
            self.camera_notify_registered = true;
        }

        // Surface any async HID worker error to the status bar
        if let Some(ref hid) = self.hid {
            if let Some(err) = hid.take_last_error() {
                self.status_message = err;
            }
        }

        // Advance scheduled clipboard/text paste job
        if let Some(wait) = self.process_paste_job() {
            ctx.request_repaint_after(wait);
        }

        // Advance mouse jiggler when enabled and idle
        if let Some(wait) = self.process_jiggler() {
            ctx.request_repaint_after(wait);
        }

        // Handle real-time keyboard capture FIRST (before GPU texture upload) for lowest latency
        let window_focused = ctx.input(|i| i.focused);
        if self.capture_keyboard
            && self.hid.is_some()
            && self.paste_job.is_none()
            && window_focused
            && !ctx.wants_keyboard_input()
        {
            // Prevent Tab/Space/Enter from focusing or activating host UI toolbar buttons
            ctx.memory_mut(|m| {
                if let Some(id) = m.focused() {
                    m.surrender_focus(id);
                }
            });

            let (events, current_mods) = ctx.input(|i| (i.events.clone(), i.modifiers));
            let keymap = self.active_keymap();
            let mut handled_key_event = false;

            for event in events {
                let mapped_event = match event {
                    egui::Event::Key {
                        key,
                        physical_key,
                        pressed,
                        repeat,
                        modifiers,
                        ..
                    } => {
                        // Ignore OS key-repeat events; USB HID reports state directly
                        if repeat {
                            None
                        } else {
                            let effective_key = physical_key.unwrap_or(key);
                            egui_key_to_hid(effective_key)
                                .or_else(|| egui_key_to_hid(key))
                                .map(|k| (k, pressed, egui_modifiers_to_hid(modifiers)))
                        }
                    }
                    // egui-winit intercepts Ctrl+C/X/V key-down and emits Copy/Cut/Paste instead of Event::Key
                    egui::Event::Copy => Some((
                        Keycode::C,
                        true,
                        egui_modifiers_to_hid(current_mods).union(Modifiers::LEFT_CTRL),
                    )),
                    egui::Event::Cut => Some((
                        Keycode::X,
                        true,
                        egui_modifiers_to_hid(current_mods).union(Modifiers::LEFT_CTRL),
                    )),
                    egui::Event::Paste(_) => Some((
                        Keycode::V,
                        true,
                        egui_modifiers_to_hid(current_mods).union(Modifiers::LEFT_CTRL),
                    )),
                    _ => None,
                };

                if let Some((hid_key, pressed, host_mods)) = mapped_event {
                    handled_key_event = true;
                    let ctrl_held = host_mods.contains(Modifiers::LEFT_CTRL)
                        || host_mods.contains(Modifiers::RIGHT_CTRL);
                    // Workaround for egui-winit swallowing Ctrl+V key-down when host clipboard
                    // is empty or non-text: detect the orphaned V key-up while Ctrl is held.
                    if !pressed
                        && hid_key == Keycode::V
                        && ctrl_held
                        && !self.keyboard_tracker.is_host_key_pressed(Keycode::V)
                    {
                        if let Some(ref hid) = self.hid {
                            hid.send_keyboard_tap(
                                KeyboardReport::single_key(Keycode::V, host_mods),
                                Duration::from_millis(30),
                            );
                            self.keyboard_tracker.release_all();
                            self.last_hid_activity_at = Instant::now();
                        }
                    } else if let Some(report) = self.keyboard_tracker.on_key_event(
                        hid_key,
                        pressed,
                        host_mods,
                        keymap.as_ref(),
                    ) {
                        if let Some(ref hid) = self.hid {
                            hid.send_keyboard(report);
                            self.last_hid_activity_at = Instant::now();
                        }
                    }
                }
            }

            if !handled_key_event {
                let host_mods = egui_modifiers_to_hid(current_mods);
                if let Some(report) = self.keyboard_tracker.sync_modifiers(host_mods) {
                    if let Some(ref hid) = self.hid {
                        hid.send_keyboard(report);
                        self.last_hid_activity_at = Instant::now();
                    }
                }
            }
        } else if let Some(report) = self.keyboard_tracker.release_all() {
            // Auto-release held keys when window loses focus, capture turns off, or typing in UI
            if let Some(ref hid) = self.hid {
                hid.send_keyboard(report);
            }
        }

        // Poll latest video frame (pre-converted on camera thread) and update GPU texture in-place
        if self.camera.is_capturing() {
            if let Ok(Some(frame)) = self.camera.poll_frame() {
                self.video_resolution = Some((frame.width, frame.height));
                match self.video_texture {
                    Some(ref mut tex) => {
                        tex.set(frame.color_image, egui::TextureOptions::LINEAR);
                    }
                    None => {
                        self.video_texture = Some(ctx.load_texture(
                            "nanokvm_video_frame",
                            frame.color_image,
                            egui::TextureOptions::LINEAR,
                        ));
                    }
                }
                self.record_video_frame_fps();
            }
        } else if let Some(err) = self.camera.last_error() {
            if !self.status_message.contains(&err) {
                self.status_message = err;
            }
        }

        let connected = self.hid.is_some();
        let mut restore_tab_hovered = false;

        // Compact single-row top toolbar (aligned with pikvm-client-rs) or floating restore tab
        if self.toolbar_collapsed {
            let tab_label = if connected && self.camera.is_capturing() {
                "▼ NanoKVM • Live"
            } else if connected {
                "▼ NanoKVM • Connected"
            } else {
                "▼ NanoKVM"
            };
            let area_resp = egui::Area::new(egui::Id::new("toolbar_restore_tab"))
                .anchor(egui::Align2::CENTER_TOP, [0.0, 0.0])
                .order(egui::Order::Foreground)
                .show(ctx, |ui| {
                    egui::Frame::none()
                        .fill(egui::Color32::from_rgba_unmultiplied(0x16, 0x19, 0x20, 230))
                        .stroke(egui::Stroke::new(1.0_f32, theme::BORDER))
                        .rounding(egui::Rounding {
                            nw: 0.0,
                            ne: 0.0,
                            sw: 6.0,
                            se: 6.0,
                        })
                        .inner_margin(egui::Margin::symmetric(10.0, 2.0))
                        .show(ui, |ui| {
                            let btn = ui
                                .add(
                                    egui::Button::new(
                                        egui::RichText::new(tab_label)
                                            .size(11.0)
                                            .color(theme::TEXT_MUTED),
                                    )
                                    .frame(false),
                                )
                                .on_hover_text("Show toolbar");
                            if btn.clicked_by(egui::PointerButton::Primary) {
                                self.toolbar_collapsed = false;
                            }
                        });
                });
            restore_tab_hovered = area_resp.response.hovered();
        } else {
            let toolbar_frame = egui::Frame::none()
                .fill(theme::BG_TOOLBAR)
                .stroke(egui::Stroke::new(1.0_f32, theme::BORDER))
                .inner_margin(egui::Margin::symmetric(10.0, 5.0));

            egui::TopBottomPanel::top("top_panel")
                .frame(toolbar_frame)
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            egui::RichText::new("NanoKVM")
                                .strong()
                                .color(theme::TEXT_MAIN),
                        );
                        if connected {
                            theme::pill_badge(ui, "Connected", theme::SUCCESS_BG, theme::SUCCESS);
                        } else {
                            theme::pill_badge(
                                ui,
                                "Disconnected",
                                egui::Color32::from_rgb(0x27, 0x2c, 0x36),
                                theme::TEXT_MUTED,
                            );
                        }

                        // HID Connect / Disconnect (mouse-click only to prevent Space/Enter misfire)
                        if !connected {
                            if ui
                                .add(theme::primary_button("Connect"))
                                .clicked_by(egui::PointerButton::Primary)
                            {
                                self.connect();
                            }
                        } else if ui
                            .add(theme::danger_button("Disconnect"))
                            .clicked_by(egui::PointerButton::Primary)
                        {
                            self.disconnect();
                        }

                        // Video Start / Stop
                        if !self.camera.is_capturing() {
                            if ui
                                .add(theme::primary_button("Start Video"))
                                .clicked_by(egui::PointerButton::Primary)
                            {
                                self.start_camera();
                            }
                        } else if ui
                            .add(theme::danger_button("Stop Video"))
                            .clicked_by(egui::PointerButton::Primary)
                        {
                            self.stop_camera();
                        }

                        if connected && self.jiggler_enabled {
                            theme::pill_badge(
                                ui,
                                "Jiggler",
                                theme::JIGGLER_BG,
                                theme::JIGGLER_TEXT,
                            );
                        }

                        ui.separator();

                        // Quick Input Capture toggles
                        if ui
                            .add_enabled(
                                connected,
                                theme::toggle_button("Key", self.capture_keyboard && connected),
                            )
                            .on_hover_text("Toggle keyboard capture")
                            .clicked_by(egui::PointerButton::Primary)
                        {
                            self.capture_keyboard = !self.capture_keyboard;
                        }
                        if ui
                            .add_enabled(
                                connected,
                                theme::toggle_button("Mouse", self.capture_mouse && connected),
                            )
                            .on_hover_text("Toggle mouse capture")
                            .clicked_by(egui::PointerButton::Primary)
                        {
                            self.capture_mouse = !self.capture_mouse;
                        }

                        // Clipboard Paste / Cancel
                        if self.paste_job.is_some() {
                            if ui
                                .add(theme::danger_button("Cancel Paste"))
                                .clicked_by(egui::PointerButton::Primary)
                            {
                                self.cancel_paste();
                            }
                        } else if ui
                            .add_enabled(connected, egui::Button::new("Paste"))
                            .on_hover_text("Type clipboard ASCII text to target")
                            .clicked_by(egui::PointerButton::Primary)
                        {
                            self.paste_from_clipboard();
                        }

                        // Mouse Jiggler toggle
                        if ui
                            .add_enabled(
                                connected,
                                theme::toggle_button("Jiggler", self.jiggler_enabled && connected),
                            )
                            .on_hover_text(format!(
                                "Prevent target sleep (every {}s when idle)",
                                self.jiggler_interval_secs
                            ))
                            .clicked_by(egui::PointerButton::Primary)
                        {
                            self.jiggler_enabled = !self.jiggler_enabled;
                        }

                        // Special Keys menu
                        ui.add_enabled_ui(connected, |ui| {
                            ui.menu_button("Keys ▾", |ui| {
                                if ui.button("Ctrl + Alt + Del").clicked() {
                                    self.send_shortcut(
                                        "Ctrl+Alt+Del",
                                        Keycode::Delete,
                                        Modifiers::LEFT_CTRL.union(Modifiers::LEFT_ALT),
                                    );
                                    ui.close_menu();
                                }
                                if ui.button("Alt + Tab").clicked() {
                                    self.send_shortcut(
                                        "Alt+Tab",
                                        Keycode::Tab,
                                        Modifiers::LEFT_ALT,
                                    );
                                    ui.close_menu();
                                }
                                if ui.button("Win / Super").clicked() {
                                    self.send_shortcut("Win", Keycode::None, Modifiers::LEFT_GUI);
                                    ui.close_menu();
                                }
                                if ui.button("PrintScreen").clicked() {
                                    self.send_shortcut(
                                        "PrintScreen",
                                        Keycode::PrintScreen,
                                        Modifiers::NONE,
                                    );
                                    ui.close_menu();
                                }
                                ui.separator();
                                if ui.button("IME OFF (NonConvert / Muhenkan)").clicked() {
                                    self.send_shortcut(
                                        "IME OFF (NonConvert)",
                                        Keycode::Intl5Muhenkan,
                                        Modifiers::NONE,
                                    );
                                    ui.close_menu();
                                }
                                if ui.button("IME OFF (Lang2 / Eisu)").clicked() {
                                    self.send_shortcut(
                                        "IME OFF (Lang2)",
                                        Keycode::Lang2,
                                        Modifiers::NONE,
                                    );
                                    ui.close_menu();
                                }
                                if ui.button("IME Toggle (Hankaku/Zenkaku)").clicked() {
                                    self.send_shortcut(
                                        "IME Toggle",
                                        Keycode::Grave,
                                        Modifiers::NONE,
                                    );
                                    ui.close_menu();
                                }
                                if !self.custom_shortcuts.is_empty() {
                                    ui.separator();
                                    let shortcuts = self.custom_shortcuts.clone();
                                    for sc in shortcuts {
                                        if let Some((kc, mods)) = sc.to_hid() {
                                            if ui.button(&sc.label).clicked() {
                                                self.send_shortcut(&sc.label, kc, mods);
                                                ui.close_menu();
                                            }
                                        }
                                    }
                                }
                                ui.separator();
                                if ui.button("Release All Keys").clicked() {
                                    self.release_all_keys();
                                    ui.close_menu();
                                }
                            });
                        });

                        // Right-aligned status & Settings / Collapse buttons
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui
                                .button("▲")
                                .on_hover_text("Collapse toolbar")
                                .clicked_by(egui::PointerButton::Primary)
                            {
                                self.toolbar_collapsed = true;
                            }
                            if ui
                                .add(theme::toggle_button("⚙ Settings", self.show_settings))
                                .clicked_by(egui::PointerButton::Primary)
                            {
                                self.show_settings = !self.show_settings;
                            }
                            if let Some((w, h)) = self.video_resolution {
                                ui.label(
                                    egui::RichText::new(format!("{w}x{h} @ {:.0}fps", self.current_fps))
                                        .size(11.0)
                                        .color(theme::TEXT_MUTED),
                                );
                            }
                        });
                    });
                });
        }

        // Collapsible Settings Side Panel (Serial, Video, Input, Loopback/Debug)
        if self.show_settings {
            egui::SidePanel::right("settings_panel")
                .resizable(true)
                .default_width(300.0)
                .show(ctx, |ui| {
                    egui::ScrollArea::vertical().show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.heading("Settings");
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if ui.button("✕").clicked() {
                                        self.show_settings = false;
                                    }
                                },
                            );
                        });
                        ui.separator();

                        // --- Serial HID ---
                        ui.strong("Serial HID (CH340 / CH9329)");
                        ui.horizontal(|ui| {
                            let selected_label = self
                                .selected_port
                                .as_ref()
                                .and_then(|name| {
                                    self.available_ports.iter().find(|p| &p.port_name == name)
                                })
                                .map(|p| p.display_label())
                                .or_else(|| self.selected_port.clone())
                                .unwrap_or_else(|| "None".to_string());

                            egui::ComboBox::from_id_salt("serial_port_select")
                                .selected_text(selected_label)
                                .width(200.0)
                                .show_ui(ui, |ui| {
                                    for p in &self.available_ports {
                                        ui.selectable_value(
                                            &mut self.selected_port,
                                            Some(p.port_name.clone()),
                                            p.display_label(),
                                        );
                                    }
                                });
                            if ui.button("Refresh").clicked() {
                                self.refresh_ports();
                            }
                        });
                        ui.horizontal(|ui| {
                            ui.label("Baud Rate:");
                            egui::ComboBox::from_id_salt("baud_rate_select")
                                .selected_text(self.baud_rate.to_string())
                                .width(90.0)
                                .show_ui(ui, |ui| {
                                    for rate in [57600u32, 9600, 115200] {
                                        ui.selectable_value(
                                            &mut self.baud_rate,
                                            rate,
                                            rate.to_string(),
                                        );
                                    }
                                });
                        });
                        ui.add_space(6.0);
                        ui.separator();

                        // --- Video Capture ---
                        ui.strong("Video Capture (UVC)");
                        ui.horizontal(|ui| {
                            let selected_cam_label = self
                                .selected_camera
                                .and_then(|idx| {
                                    self.available_cameras.iter().find(|c| c.index == idx)
                                })
                                .map(|c| c.display_label())
                                .unwrap_or_else(|| "None".to_string());

                            egui::ComboBox::from_id_salt("camera_select")
                                .selected_text(selected_cam_label)
                                .width(200.0)
                                .show_ui(ui, |ui| {
                                    for c in &self.available_cameras {
                                        ui.selectable_value(
                                            &mut self.selected_camera,
                                            Some(c.index),
                                            c.display_label(),
                                        );
                                    }
                                });
                            if ui.button("Refresh").clicked() {
                                self.refresh_cameras();
                            }
                        });

                        let prev_res = self.selected_resolution;
                        let prev_fps = self.target_fps;
                        ui.horizontal(|ui| {
                            ui.label("Resolution:");
                            egui::ComboBox::from_id_salt("camera_res_select")
                                .selected_text(self.selected_resolution.label())
                                .width(105.0)
                                .show_ui(ui, |ui| {
                                    for preset in [
                                        VideoResolutionPreset::Fhd1080p,
                                        VideoResolutionPreset::Hd720p,
                                        VideoResolutionPreset::Sd480p,
                                    ] {
                                        ui.selectable_value(
                                            &mut self.selected_resolution,
                                            preset,
                                            preset.label(),
                                        );
                                    }
                                });
                        });
                        ui.horizontal(|ui| {
                            ui.label("Target FPS:");
                            egui::ComboBox::from_id_salt("camera_fps_select")
                                .selected_text(format!("{} fps", self.target_fps))
                                .width(85.0)
                                .show_ui(ui, |ui| {
                                    for fps in [60u32, 30, 15] {
                                        ui.selectable_value(
                                            &mut self.target_fps,
                                            fps,
                                            format!("{fps} fps"),
                                        );
                                    }
                                });
                        });
                        if self.camera.is_capturing()
                            && (self.selected_resolution != prev_res || self.target_fps != prev_fps)
                        {
                            self.start_camera();
                        }
                        ui.add_space(6.0);
                        ui.separator();

                        // --- Input & Keymap ---
                        ui.strong("Input & Keymap");
                        ui.horizontal(|ui| {
                            ui.label("Host Layout:");
                            ui.radio_value(&mut self.host_layout, KeyboardLayout::Us, "US");
                            ui.radio_value(&mut self.host_layout, KeyboardLayout::Jis, "JIS");
                        });
                        ui.horizontal(|ui| {
                            ui.label("Target Layout:");
                            ui.radio_value(&mut self.target_layout, KeyboardLayout::Jis, "JIS");
                            ui.radio_value(&mut self.target_layout, KeyboardLayout::Us, "US");
                        });
                        ui.small(format!("Active: {}", self.active_keymap().name()));
                        ui.checkbox(
                            &mut self.auto_capture_on_connect,
                            "Auto-enable Key/Mouse on Connect",
                        );
                        ui.checkbox(
                            &mut self.paste_ime_off,
                            "Send IME OFF before Paste",
                        )
                        .on_hover_text(
                            "Send NonConvert + Lang2 before typing pasted ASCII text (helps JIS MS-IME / macOS; Windows 11 MS-IME may ignore NonConvert)",
                        );
                        ui.horizontal(|ui| {
                            ui.label("Jiggler Interval:");
                            egui::ComboBox::from_id_salt("jiggler_interval_select")
                                .selected_text(format!("{}s", self.jiggler_interval_secs))
                                .width(75.0)
                                .show_ui(ui, |ui| {
                                    for secs in [30u64, 60, 120, 300] {
                                        ui.selectable_value(
                                            &mut self.jiggler_interval_secs,
                                            secs,
                                            format!("{secs}s"),
                                        );
                                    }
                                });
                        });
                        ui.add_space(6.0);
                        ui.separator();

                        // --- Loopback & Debug Tools (hidden by default) ---
                        egui::CollapsingHeader::new("Loopback / Debug Tools")
                            .default_open(false)
                            .show(ui, |ui| {
                                ui.checkbox(&mut self.delay_3s, "3s Paste Delay (Loopback Safe)");
                                ui.horizontal(|ui| {
                                    ui.add(
                                        egui::TextEdit::singleline(&mut self.test_text)
                                            .desired_width(160.0),
                                    );
                                    if ui
                                        .add_enabled(
                                            connected && self.paste_job.is_none(),
                                            egui::Button::new("Send"),
                                        )
                                        .clicked()
                                    {
                                        let text = self.test_text.clone();
                                        self.start_text_paste(text);
                                    }
                                });
                                if ui
                                    .add_enabled(connected, egui::Button::new("Test Mouse Nudge"))
                                    .clicked()
                                {
                                    self.send_test_mouse_nudge();
                                }
                            });

                        ui.add_space(6.0);
                        ui.separator();
                        ui.small(format!("Config: {}", self.config_path_display));
                    });
                });
        }

        // Hide bottom status bar too when toolbar is collapsed so video fills 100% of viewport
        if !self.toolbar_collapsed {
            let status_frame = egui::Frame::none()
                .fill(theme::BG_TOOLBAR)
                .stroke(egui::Stroke::new(1.0_f32, theme::BORDER))
                .inner_margin(egui::Margin::symmetric(10.0, 3.0));
            egui::TopBottomPanel::bottom("status_bar")
                .frame(status_frame)
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        let (hid_dot, hid_col) = if connected {
                            ("● HID", theme::SUCCESS)
                        } else {
                            ("○ HID", theme::TEXT_MUTED)
                        };
                        ui.label(egui::RichText::new(hid_dot).size(11.0).color(hid_col));
                        ui.separator();
                        let (cam_dot, cam_col) = if self.camera.is_capturing() {
                            ("● Video", theme::SUCCESS)
                        } else {
                            ("○ Video", theme::TEXT_MUTED)
                        };
                        ui.label(egui::RichText::new(cam_dot).size(11.0).color(cam_col));
                        if self.jiggler_enabled && connected {
                            ui.separator();
                            ui.label(
                                egui::RichText::new(format!(
                                    "● Jiggler ({}s)",
                                    self.jiggler_interval_secs
                                ))
                                .size(11.0)
                                .color(theme::JIGGLER_TEXT),
                            );
                        }
                        ui.separator();
                        ui.label(
                            egui::RichText::new(&self.status_message)
                                .size(11.0)
                                .color(theme::TEXT_MUTED),
                        );
                    });
                });
        }

        // Maximized dark video viewport with exact aspect-fit rect (no letterbox offset)
        egui::CentralPanel::default()
            .frame(egui::Frame::none().fill(theme::BG_VIEWPORT))
            .show(ctx, |ui| {
                let avail_rect = ui.available_rect_before_wrap();
                if let Some(ref tex) = self.video_texture {
                    let tex_size = tex.size_vec2();
                    let scale = (avail_rect.width() / tex_size.x)
                        .min(avail_rect.height() / tex_size.y)
                        .max(0.01);
                    let display_size = tex_size * scale;
                    let video_rect = egui::Rect::from_center_size(avail_rect.center(), display_size);

                    // Paint video texture into the exact aspect-fitted rectangle
                    ui.painter().image(
                        tex.id(),
                        video_rect,
                        egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                        egui::Color32::WHITE,
                    );

                    // Allocate pointer interaction strictly on video_rect (excludes black bars)
                    let img_resp = ui.allocate_rect(video_rect, egui::Sense::click_and_drag());

                    if self.capture_mouse && self.hid.is_some() && !restore_tab_hovered {
                        let (pointer_pos, buttons, scroll_y) = ctx.input(|i| {
                            let pos = i.pointer.interact_pos().or_else(|| i.pointer.hover_pos());
                            let mut btns = MouseButton::NONE;
                            if i.pointer.primary_down() {
                                btns = btns.union(MouseButton::LEFT);
                            }
                            if i.pointer.secondary_down() {
                                btns = btns.union(MouseButton::RIGHT);
                            }
                            if i.pointer.middle_down() {
                                btns = btns.union(MouseButton::MIDDLE);
                            }
                            // Read raw MouseWheel events so Ctrl+Scroll isn't swallowed by egui's zoom_delta
                            let raw_wheel_y: f32 = i
                                .events
                                .iter()
                                .filter_map(|ev| match ev {
                                    egui::Event::MouseWheel { delta, .. } => Some(delta.y),
                                    _ => None,
                                })
                                .sum();
                            (pos, btns, raw_wheel_y)
                        });

                        let is_active = img_resp.hovered() || img_resp.dragged();
                        if is_active {
                            if let Some(pos) = pointer_pos {
                                let (abs_x, abs_y) = map_point_in_rect_to_hid(
                                    pos.x,
                                    pos.y,
                                    video_rect.left(),
                                    video_rect.top(),
                                    video_rect.width(),
                                    video_rect.height(),
                                );
                                let wheel = if scroll_y > 0.0 {
                                    1i8
                                } else if scroll_y < 0.0 {
                                    -1i8
                                } else {
                                    0i8
                                };

                                let report =
                                    AbsoluteMouseReport::new(buttons, abs_x, abs_y, wheel);
                                let now = Instant::now();
                                let button_or_wheel_changed = self
                                    .last_mouse_report
                                    .map(|prev| {
                                        prev.buttons != report.buttons || report.wheel != 0
                                    })
                                    .unwrap_or(true);
                                let pos_changed = self
                                    .last_mouse_report
                                    .map(|prev| prev.x != report.x || prev.y != report.y)
                                    .unwrap_or(true);
                                // 8ms (~125Hz) avoids beat-jitter frame drops on 60Hz/120Hz displays
                                let throttle_ok = now.duration_since(self.last_mouse_sent_at)
                                    >= Duration::from_millis(8);

                                if let Some(ref hid) = self.hid {
                                    if button_or_wheel_changed {
                                        hid.send_absolute_mouse_event(report);
                                        self.last_mouse_report = Some(report);
                                        self.last_mouse_sent_at = now;
                                        self.last_hid_activity_at = now;
                                    } else if pos_changed && throttle_ok {
                                        hid.send_absolute_mouse_move(report);
                                        self.last_mouse_report = Some(report);
                                        self.last_mouse_sent_at = now;
                                        self.last_hid_activity_at = now;
                                    }
                                }
                            }
                        }
                    }
                } else {
                    ui.centered_and_justified(|ui| {
                        ui.colored_label(
                            egui::Color32::GRAY,
                            "Click 'Start Video' to begin capture (configure devices in ⚙ Settings).",
                        );
                    });
                }
            });

        // Track logical window size (ignore minimized / tiny transient sizes)
        let (is_minimized, inner_rect) = ctx.input(|i| {
            let vp = i.viewport();
            (vp.minimized.unwrap_or(false), vp.inner_rect)
        });
        if !is_minimized {
            if let Some(rect) = inner_rect {
                let w = rect.width().round() as u32;
                let h = rect.height().round() as u32;
                if w >= 640 && h >= 400 && (self.window_width != Some(w) || self.window_height != Some(h)) {
                    self.window_width = Some(w);
                    self.window_height = Some(h);
                    self.pending_window_save_at = Some(Instant::now() + Duration::from_millis(500));
                }
            }
        }

        // Persist configuration (debounce pure window-resize writes to avoid disk churn during drag)
        if let Some(save_at) = self.pending_window_save_at {
            if Instant::now() >= save_at {
                self.pending_window_save_at = None;
                self.save_config_if_changed();
            } else {
                ctx.request_repaint_after(save_at.saturating_duration_since(Instant::now()));
            }
        } else {
            self.save_config_if_changed();
        }
    }
}

/// Map a pointer coordinate `(x, y)` inside the exact video rectangle `(left, top, width, height)`
/// to CH9329 absolute HID coordinates `0..=4095`.
pub fn map_point_in_rect_to_hid(
    x: f32,
    y: f32,
    left: f32,
    top: f32,
    width: f32,
    height: f32,
) -> (u16, u16) {
    let norm_x = ((x - left) / width.max(1.0)).clamp(0.0, 1.0);
    let norm_y = ((y - top) / height.max(1.0)).clamp(0.0, 1.0);
    let abs_x = (norm_x * 4095.0).round() as u16;
    let abs_y = (norm_y * 4095.0).round() as u16;
    (abs_x, abs_y)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keymap::{jis::JisKeymap, us::UsKeymap};

    #[test]
    fn test_map_point_in_rect_to_hid_excludes_letterbox_offset() {
        // Simulated 16:9 video centered at (100, 50) with size 1600x900
        assert_eq!(
            map_point_in_rect_to_hid(100.0, 50.0, 100.0, 50.0, 1600.0, 900.0),
            (0, 0)
        );
        assert_eq!(
            map_point_in_rect_to_hid(900.0, 500.0, 100.0, 50.0, 1600.0, 900.0),
            (2048, 2048)
        );
        assert_eq!(
            map_point_in_rect_to_hid(1700.0, 950.0, 100.0, 50.0, 1600.0, 900.0),
            (4095, 4095)
        );
        // Clamping outside bounds
        assert_eq!(
            map_point_in_rect_to_hid(0.0, 0.0, 100.0, 50.0, 1600.0, 900.0),
            (0, 0)
        );
    }

    #[test]
    fn test_keyboard_tracker_6kro_and_modifier_hold() {
        let mut tracker = KeyboardStateTracker::default();
        let us = UsKeymap;

        // Hold Ctrl alone (e.g. for Ctrl+Click)
        let r1 = tracker.sync_modifiers(Modifiers::LEFT_CTRL);
        assert_eq!(r1, Some(KeyboardReport::from_keys(&[], Modifiers::LEFT_CTRL)));

        // Press C while holding Ctrl
        let r2 = tracker.on_key_event(Keycode::C, true, Modifiers::LEFT_CTRL, &us);
        assert_eq!(
            r2,
            Some(KeyboardReport::from_keys(&[Keycode::C], Modifiers::LEFT_CTRL))
        );

        // Release C while STILL holding Ctrl -> Ctrl must remain held!
        let r3 = tracker.on_key_event(Keycode::C, false, Modifiers::LEFT_CTRL, &us);
        assert_eq!(r3, Some(KeyboardReport::from_keys(&[], Modifiers::LEFT_CTRL)));

        // Press W and D simultaneously (rollover)
        let _ = tracker.on_key_event(Keycode::W, true, Modifiers::NONE, &us);
        let r4 = tracker.on_key_event(Keycode::D, true, Modifiers::NONE, &us);
        assert_eq!(
            r4,
            Some(KeyboardReport::from_keys(
                &[Keycode::W, Keycode::D],
                Modifiers::NONE
            ))
        );

        // Release W only -> D must remain held!
        let r5 = tracker.on_key_event(Keycode::W, false, Modifiers::NONE, &us);
        assert_eq!(
            r5,
            Some(KeyboardReport::from_keys(&[Keycode::D], Modifiers::NONE))
        );

        // Focus loss release_all clears everything
        let r6 = tracker.release_all();
        assert_eq!(r6, Some(KeyboardReport::release_all()));
        assert_eq!(tracker.release_all(), None);
    }

    #[test]
    fn test_keyboard_tracker_alt_grave_passthrough_in_jis() {
        let mut tracker = KeyboardStateTracker::default();
        let jis = JisKeymap;

        // Plain ` (Grave) in JIS mode maps to Shift + LeftBracket
        let r_plain = tracker.on_key_event(Keycode::Grave, true, Modifiers::NONE, &jis);
        assert_eq!(
            r_plain,
            Some(KeyboardReport::from_keys(
                &[Keycode::LeftBracket],
                Modifiers::LEFT_SHIFT
            ))
        );
        let _ = tracker.on_key_event(Keycode::Grave, false, Modifiers::NONE, &jis);

        // Alt + ` (Grave) bypasses JIS symbol remapping so target receives Alt + Grave (0x35)
        let r_alt = tracker.on_key_event(Keycode::Grave, true, Modifiers::LEFT_ALT, &jis);
        assert_eq!(
            r_alt,
            Some(KeyboardReport::from_keys(
                &[Keycode::Grave],
                Modifiers::LEFT_ALT
            ))
        );
    }
}
