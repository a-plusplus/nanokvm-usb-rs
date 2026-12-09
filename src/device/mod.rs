pub mod camera;
pub mod serial;

pub use camera::{create_default_camera, CameraDescriptor, CameraDevice, VideoFrame};
pub use serial::{list_serial_ports, AsyncHidSender, NanoKvmSerial, SerialPortDescriptor};
