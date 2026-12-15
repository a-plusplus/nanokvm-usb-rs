use anyhow::Result;
use std::sync::Arc;

#[derive(Debug, Clone)]
pub struct CameraDescriptor {
    pub index: usize,
    pub name: String,
    pub description: String,
}

impl CameraDescriptor {
    pub fn display_label(&self) -> String {
        format!("[{}] {}", self.index, self.name)
    }

    pub fn is_likely_capture_card(&self) -> bool {
        let lower = self.name.to_ascii_lowercase();
        lower.contains("usb video")
            || lower.contains("hdmi")
            || lower.contains("nanokvm")
            || lower.contains("capture")
            || lower.contains("ms2109")
            || lower.contains("ms2130")
    }
}

pub struct VideoFrame {
    pub width: u32,
    pub height: u32,
    #[cfg(feature = "gui")]
    pub color_image: egui::ColorImage,
    #[cfg(not(feature = "gui"))]
    pub rgba_data: Vec<u8>,
}

pub type FrameNotifyFn = Arc<dyn Fn() + Send + Sync>;

pub trait CameraDevice: Send {
    /// Enumerate all available camera devices
    fn list_cameras(&self) -> Result<Vec<CameraDescriptor>>;

    /// Register an optional callback invoked when a new frame arrives (e.g. egui repaint)
    fn set_frame_notify(&mut self, _notify: Option<FrameNotifyFn>) {}

    /// Start video capture on the specified camera index
    fn start_capture(&mut self, index: usize, width: u32, height: u32, fps: u32) -> Result<()>;

    /// Stop video capture
    fn stop_capture(&mut self) -> Result<()>;

    /// Poll for the latest available frame (consumes the latest frame slot)
    fn poll_frame(&mut self) -> Result<Option<VideoFrame>>;

    /// Whether capture is currently active
    fn is_capturing(&self) -> bool;

    /// Last asynchronous capture error, if any
    fn last_error(&self) -> Option<String> {
        None
    }
}

/// Create the platform-appropriate default camera device implementation
pub fn create_default_camera() -> Box<dyn CameraDevice> {
    #[cfg(feature = "camera")]
    {
        Box::new(NokhwaCameraDevice::new())
    }
    #[cfg(not(feature = "camera"))]
    {
        Box::new(StubCameraDevice::new())
    }
}

/// Fallback / Stub camera device when `camera` feature is disabled
pub struct StubCameraDevice {
    capturing: bool,
}

impl StubCameraDevice {
    pub fn new() -> Self {
        Self { capturing: false }
    }
}

impl Default for StubCameraDevice {
    fn default() -> Self {
        Self::new()
    }
}

impl CameraDevice for StubCameraDevice {
    fn list_cameras(&self) -> Result<Vec<CameraDescriptor>> {
        Ok(vec![CameraDescriptor {
            index: 0,
            name: "Camera Disabled (build with --features full)".to_string(),
            description: "Enable `camera` or `full` feature to capture UVC video".to_string(),
        }])
    }

    fn start_capture(&mut self, _index: usize, _width: u32, _height: u32, _fps: u32) -> Result<()> {
        anyhow::bail!("Camera feature is not enabled. Run with: cargo run --features full")
    }

    fn stop_capture(&mut self) -> Result<()> {
        self.capturing = false;
        Ok(())
    }

    fn poll_frame(&mut self) -> Result<Option<VideoFrame>> {
        Ok(None)
    }

    fn is_capturing(&self) -> bool {
        self.capturing
    }
}

#[cfg(feature = "camera")]
mod nokhwa_impl {
    use super::*;
    use anyhow::Context;
    use nokhwa::pixel_format::RgbAFormat;
    use nokhwa::utils::{
        ApiBackend, CameraFormat, CameraIndex, FrameFormat, RequestedFormat, RequestedFormatType,
        Resolution,
    };
    use nokhwa::Camera;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{mpsc, Mutex};
    use std::thread::{self, JoinHandle};
    use std::time::{Duration, Instant};

    /// Open camera with requested resolution & FPS, preferring MJPEG for high-res USB 2.0 bandwidth,
    /// and falling back gracefully for devices that don't support exact MJPEG combinations.
    fn open_camera_with_fallback(
        cam_index: CameraIndex,
        width: u32,
        height: u32,
        fps: u32,
    ) -> Result<Camera, String> {
        let res = Resolution::new(width, height);
        let candidates = [
            RequestedFormatType::Closest(CameraFormat::new(res, FrameFormat::MJPEG, fps)),
            RequestedFormatType::Closest(CameraFormat::new(res, FrameFormat::YUYV, fps)),
            RequestedFormatType::HighestResolution(res),
            RequestedFormatType::AbsoluteHighestFrameRate,
        ];

        let mut last_err = String::new();
        for req_type in candidates {
            let requested = RequestedFormat::new::<RgbAFormat>(req_type);
            match Camera::new(cam_index.clone(), requested) {
                Ok(cam) => {
                    tracing::info!(
                        "Camera opened with {:?} -> actual format: {}",
                        req_type,
                        cam.camera_format()
                    );
                    return Ok(cam);
                }
                Err(e) => {
                    tracing::debug!("Camera open attempt {:?} failed: {e}", req_type);
                    last_err = e.to_string();
                }
            }
        }
        Err(last_err)
    }

    pub struct NokhwaCameraDevice {
        running: Arc<AtomicBool>,
        latest_frame: Arc<Mutex<Option<VideoFrame>>>,
        last_error: Arc<Mutex<Option<String>>>,
        notify_fn: Option<FrameNotifyFn>,
        worker: Option<JoinHandle<()>>,
    }

    impl NokhwaCameraDevice {
        pub fn new() -> Self {
            Self {
                running: Arc::new(AtomicBool::new(false)),
                latest_frame: Arc::new(Mutex::new(None)),
                last_error: Arc::new(Mutex::new(None)),
                notify_fn: None,
                worker: None,
            }
        }
    }

    impl Default for NokhwaCameraDevice {
        fn default() -> Self {
            Self::new()
        }
    }

    impl Drop for NokhwaCameraDevice {
        fn drop(&mut self) {
            let _ = self.stop_capture();
        }
    }

    impl CameraDevice for NokhwaCameraDevice {
        fn list_cameras(&self) -> Result<Vec<CameraDescriptor>> {
            let infos = nokhwa::query(ApiBackend::Auto)
                .context("Failed to enumerate UVC camera devices")?;

            let list = infos
                .into_iter()
                .enumerate()
                .map(|(fallback_idx, info)| {
                    let index = match info.index() {
                        CameraIndex::Index(i) => *i as usize,
                        CameraIndex::String(_) => fallback_idx,
                    };
                    CameraDescriptor {
                        index,
                        name: info.human_name(),
                        description: info.description().to_string(),
                    }
                })
                .collect();

            Ok(list)
        }

        fn set_frame_notify(&mut self, notify: Option<FrameNotifyFn>) {
            self.notify_fn = notify;
        }

        fn start_capture(
            &mut self,
            index: usize,
            width: u32,
            height: u32,
            fps: u32,
        ) -> Result<()> {
            self.stop_capture()?;

            if let Ok(mut err_slot) = self.last_error.lock() {
                *err_slot = None;
            }
            if let Ok(mut frame_slot) = self.latest_frame.lock() {
                *frame_slot = None;
            }

            let running = Arc::clone(&self.running);
            running.store(true, Ordering::SeqCst);

            let latest_frame = Arc::clone(&self.latest_frame);
            let last_error = Arc::clone(&self.last_error);
            let notify_fn = self.notify_fn.clone();

            let (init_tx, init_rx) = mpsc::sync_channel::<Result<(), String>>(1);

            let handle = thread::Builder::new()
                .name("nanokvm-camera-capture".to_string())
                .spawn(move || {
                    let cam_index = CameraIndex::Index(index as u32);
                    let mut camera = match open_camera_with_fallback(cam_index, width, height, fps)
                    {
                        Ok(cam) => cam,
                        Err(e) => {
                            let msg = format!("Failed to open camera [{index}]: {e}");
                            tracing::error!("{msg}");
                            running.store(false, Ordering::SeqCst);
                            let _ = init_tx.send(Err(msg));
                            return;
                        }
                    };

                    if let Err(e) = camera.open_stream() {
                        let msg = format!("Failed to start camera stream [{index}]: {e}");
                        tracing::error!("{msg}");
                        running.store(false, Ordering::SeqCst);
                        let _ = init_tx.send(Err(msg));
                        return;
                    }

                    tracing::info!(
                        "Camera [{index}] streaming: {}",
                        camera.camera_format()
                    );
                    let _ = init_tx.send(Ok(()));

                    // Software frame-rate cap: skip expensive MJPEG->RGBA decode if frames arrive
                    // faster than the requested target FPS (slight 10% headroom to avoid beat jitter).
                    let min_frame_interval = if fps > 0 && fps < 60 {
                        Some(Duration::from_secs_f64(0.9 / fps as f64))
                    } else {
                        None
                    };
                    let mut last_decoded_at: Option<Instant> = None;

                    while running.load(Ordering::Relaxed) {
                        match camera.frame() {
                            Ok(buffer) => {
                                if let Some(min_interval) = min_frame_interval {
                                    if let Some(prev) = last_decoded_at {
                                        if prev.elapsed() < min_interval {
                                            continue;
                                        }
                                    }
                                }
                                match buffer.decode_image::<RgbAFormat>() {
                                    Ok(rgba_img) => {
                                        last_decoded_at = Some(Instant::now());
                                        let width = rgba_img.width();
                                        let height = rgba_img.height();
                                        let rgba_data = rgba_img.into_raw();

                                        #[cfg(feature = "gui")]
                                        let frame = VideoFrame {
                                            width,
                                            height,
                                            color_image: egui::ColorImage::from_rgba_unmultiplied(
                                                [width as usize, height as usize],
                                                &rgba_data,
                                            ),
                                        };
                                        #[cfg(not(feature = "gui"))]
                                        let frame = VideoFrame {
                                            width,
                                            height,
                                            rgba_data,
                                        };

                                        if let Ok(mut slot) = latest_frame.lock() {
                                            *slot = Some(frame);
                                        }
                                        if let Some(ref notify) = notify_fn {
                                            notify();
                                        }
                                    }
                                    Err(e) => {
                                        tracing::warn!("Frame decode error: {e}");
                                    }
                                }
                            }
                            Err(e) => {
                                let msg = format!("Camera capture error: {e}");
                                tracing::error!("{msg}");
                                if let Ok(mut err_slot) = last_error.lock() {
                                    *err_slot = Some(msg);
                                }
                                running.store(false, Ordering::SeqCst);
                                if let Some(ref notify) = notify_fn {
                                    notify();
                                }
                                break;
                            }
                        }
                    }

                    let _ = camera.stop_stream();
                    tracing::info!("Camera [{index}] capture thread stopped.");
                })
                .context("Failed to spawn camera capture thread")?;

            match init_rx.recv() {
                Ok(Ok(())) => {
                    self.worker = Some(handle);
                    Ok(())
                }
                Ok(Err(msg)) => {
                    let _ = handle.join();
                    anyhow::bail!("{msg}")
                }
                Err(_) => {
                    let _ = handle.join();
                    anyhow::bail!("Camera thread exited unexpectedly during initialization")
                }
            }
        }

        fn stop_capture(&mut self) -> Result<()> {
            self.running.store(false, Ordering::SeqCst);
            if let Some(handle) = self.worker.take() {
                let _ = handle.join();
            }
            if let Ok(mut slot) = self.latest_frame.lock() {
                *slot = None;
            }
            Ok(())
        }

        fn poll_frame(&mut self) -> Result<Option<VideoFrame>> {
            if let Ok(mut slot) = self.latest_frame.lock() {
                Ok(slot.take())
            } else {
                Ok(None)
            }
        }

        fn is_capturing(&self) -> bool {
            self.running.load(Ordering::Relaxed)
        }

        fn last_error(&self) -> Option<String> {
            self.last_error.lock().ok().and_then(|g| g.clone())
        }
    }
}

#[cfg(feature = "camera")]
pub use nokhwa_impl::NokhwaCameraDevice;
