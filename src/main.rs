#![cfg_attr(
    all(not(debug_assertions), target_os = "windows", feature = "gui"),
    windows_subsystem = "windows"
)]

use anyhow::Result;
use clap::{Parser, ValueEnum};
use nanokvm_usb_rs::device::{list_serial_ports, NanoKvmSerial};
use nanokvm_usb_rs::keymap::{jis::JisKeymap, us::UsKeymap, Keymap};
use nanokvm_usb_rs::protocol::{Keycode, Modifiers, MouseButton, RelativeMouseReport};
use std::time::Duration;
use tracing::{info, warn};

#[derive(Debug, Clone, Copy, ValueEnum)]
enum CliKeymap {
    Jis,
    Us,
}

#[derive(Parser, Debug)]
#[command(name = "nanokvm-usb-rs")]
#[command(author = "nanokvm-usb-rs contributors")]
#[command(version = "0.1.0")]
#[command(about = "Ultra-lightweight desktop client for Sipeed NanoKVM-USB", long_about = None)]
struct Cli {
    /// Launch the desktop GUI (requires `--features gui`)
    #[arg(long)]
    gui: bool,

    /// List all available serial ports on the system
    #[arg(short = 'l', long)]
    list_ports: bool,

    /// Specify the serial port name (e.g., COM7 on Windows or /dev/ttyUSB0 on Linux)
    #[arg(short = 'p', long)]
    port: Option<String>,

    /// Serial port baud rate (default: 57600 for NanoKVM-USB / CH9329)
    #[arg(short = 'b', long, default_value_t = 57600)]
    baud: u32,

    /// Send a single test key ('a', 'enter', 'space', etc.) or ASCII text string
    #[arg(short = 't', long)]
    test_key: Option<String>,

    /// Target keyboard layout (jis or us)
    #[arg(short = 'k', long, value_enum, default_value_t = CliKeymap::Jis)]
    keymap: CliKeymap,

    /// Query CH9329 chip info
    #[arg(short = 'c', long)]
    chip_info: bool,

    /// Test mouse movement by moving relative pixels (+50, +50) and back
    #[arg(long)]
    test_mouse: bool,
}

fn parse_keycode_name(name: &str) -> Option<Keycode> {
    match name.to_ascii_lowercase().as_str() {
        "a" => Some(Keycode::A),
        "b" => Some(Keycode::B),
        "c" => Some(Keycode::C),
        "enter" | "return" => Some(Keycode::Enter),
        "space" => Some(Keycode::Space),
        "esc" | "escape" => Some(Keycode::Escape),
        "tab" => Some(Keycode::Tab),
        "backspace" => Some(Keycode::Backspace),
        _ => None,
    }
}

#[cfg(feature = "gui")]
fn run_gui() -> Result<()> {
    let cfg = nanokvm_usb_rs::AppConfig::load_or_default();
    let initial_size = match (cfg.window_width, cfg.window_height) {
        (Some(w), Some(h)) => [w.clamp(640, 7680) as f32, h.clamp(400, 4320) as f32],
        _ => [960.0, 640.0],
    };

    let mut viewport = egui::ViewportBuilder::default()
        .with_inner_size(initial_size)
        .with_min_inner_size([640.0, 400.0]);
    if let Ok(icon) = eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon.png")) {
        viewport = viewport.with_icon(icon);
    }

    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    eframe::run_native(
        "nanokvm-usb-rs",
        options,
        Box::new(|_cc| Ok(Box::new(nanokvm_usb_rs::NanoKvmApp::new()))),
    )
    .map_err(|e| anyhow::anyhow!("GUI error: {e}"))?;

    Ok(())
}

#[cfg(not(feature = "gui"))]
fn run_gui() -> Result<()> {
    anyhow::bail!(
        "GUI support is not enabled in this build. Run with: cargo run --features gui -- --gui"
    );
}

fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();

    let cli = Cli::parse();

    let has_cli_action = cli.list_ports
        || cli.port.is_some()
        || cli.test_key.is_some()
        || cli.chip_info
        || cli.test_mouse;

    // Launch GUI if explicitly requested, or if compiled with `gui` feature and no CLI flags given
    if cli.gui || (cfg!(feature = "gui") && !has_cli_action) {
        return run_gui();
    }

    // 1. If --list-ports requested (or no arguments given), enumerate ports
    if cli.list_ports || !has_cli_action {
        println!("=== Available Serial Ports ===");
        let ports = list_serial_ports()?;
        if ports.is_empty() {
            println!("No serial ports found.");
        } else {
            for (i, p) in ports.iter().enumerate() {
                println!("{}. {} [{}]", i + 1, p.port_name, p.port_type);
            }
        }
        println!();

        if cli.port.is_none() {
            println!("Usage examples:");
            println!("  cargo run -- --port <PORT_NAME> --chip-info");
            println!("  cargo run -- --port <PORT_NAME> --keymap us --test-key \"Hello!\"");
            println!("  cargo run --features gui -- --gui");
            return Ok(());
        }
    }

    // 2. Open serial port if specified
    if let Some(port_name) = cli.port {
        info!(
            "Connecting to serial port '{}' at {} baud...",
            port_name, cli.baud
        );
        let mut serial = NanoKvmSerial::open(&port_name, cli.baud)?;
        info!("Successfully connected to '{}'!", port_name);

        // Chip info query
        if cli.chip_info {
            info!("Querying CH9329 chip info...");
            match serial.query_chip_info()? {
                Some(response) => {
                    info!("Raw response: {:02X?}", response);
                }
                None => {
                    warn!("No response received from chip (timed out).");
                }
            }
        }

        // Test mouse movement
        if cli.test_mouse {
            info!("Testing relative mouse movement: moving diagonally (+50, +50)...");
            let mouse_report = RelativeMouseReport::new(MouseButton::NONE, 50, 50, 0);
            serial.send_relative_mouse(&mouse_report)?;
            std::thread::sleep(Duration::from_millis(100));
            let mouse_report_back = RelativeMouseReport::new(MouseButton::NONE, -50, -50, 0);
            serial.send_relative_mouse(&mouse_report_back)?;
            info!("Mouse test packet sent successfully!");
        }

        // Test key transmission
        if let Some(text) = cli.test_key {
            let keymap: Box<dyn Keymap> = match cli.keymap {
                CliKeymap::Jis => Box::new(JisKeymap),
                CliKeymap::Us => Box::new(UsKeymap),
            };

            info!("Active keymap: {}", keymap.name());

            if let Some(keycode) = parse_keycode_name(&text) {
                let mapping = keymap.map_key(keycode, false);
                let mods = mapping.apply_modifiers(Modifiers::NONE);
                info!(
                    "Sending test key '{text}' (keycode: 0x{:02X}, mods: 0x{:02X})...",
                    mapping.keycode.as_u8(),
                    mods.0
                );
                serial.tap_key(mapping.keycode, mods, 50)?;
                info!("Key event sent successfully!");
            } else {
                info!("Sending text sequence: \"{}\"", text);
                let count = serial.send_text(&text, keymap.as_ref())?;
                info!("Text sequence sent successfully ({count} chars)!");
            }
        }
    }

    Ok(())
}
