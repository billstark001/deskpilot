use anyhow::Result;
use deskpilot_core::{
    CaptureAdapter, HotkeyAction, HotkeyAdapter, HotkeyBinding, HotkeyRegistration, ImageFrame,
    InputAdapter, KeyCode, MouseButton, PlatformBundle, RecordedEvent, RecorderAdapter,
    RecordingSession, Rect,
};
use std::sync::{mpsc, Arc};

#[derive(Debug, Clone, Default)]
pub struct MacPlatform;

impl MacPlatform {
    pub fn new() -> Result<Self> {
        Ok(Self)
    }

    pub fn bundle() -> Result<PlatformBundle> {
        let p = Arc::new(Self::new()?);
        Ok(PlatformBundle {
            input: p.clone(),
            capture: p.clone(),
            recorder: p.clone(),
            hotkeys: p,
        })
    }
}

impl InputAdapter for MacPlatform {
    fn key_down(&self, _key: KeyCode) -> Result<()> {
        anyhow::bail!("macOS adapter is scaffolded; implement CGEvent + Accessibility permission")
    }

    fn key_up(&self, _key: KeyCode) -> Result<()> {
        anyhow::bail!("macOS adapter is scaffolded; implement CGEvent + Accessibility permission")
    }

    fn mouse_move_abs(&self, _x: i32, _y: i32) -> Result<()> {
        anyhow::bail!("macOS adapter is scaffolded; implement CGEvent")
    }

    fn mouse_move_rel(&self, _dx: i32, _dy: i32) -> Result<()> {
        anyhow::bail!("macOS adapter is scaffolded; implement CGEvent")
    }

    fn mouse_down(&self, _button: MouseButton) -> Result<()> {
        anyhow::bail!("macOS adapter is scaffolded; implement CGEvent")
    }

    fn mouse_up(&self, _button: MouseButton) -> Result<()> {
        anyhow::bail!("macOS adapter is scaffolded; implement CGEvent")
    }
}

impl CaptureAdapter for MacPlatform {
    fn capture(&self, _region: Option<Rect>) -> Result<ImageFrame> {
        anyhow::bail!("macOS adapter is scaffolded; implement ScreenCaptureKit")
    }
}

impl RecorderAdapter for MacPlatform {
    fn start_recording(
        &self,
        _tx: mpsc::Sender<RecordedEvent>,
    ) -> Result<Box<dyn RecordingSession>> {
        anyhow::bail!("macOS recorder is scaffolded; implement event tap recording")
    }
}

impl HotkeyAdapter for MacPlatform {
    fn start_hotkeys(
        &self,
        _bindings: Vec<HotkeyBinding>,
        _tx: mpsc::Sender<HotkeyAction>,
    ) -> Result<Box<dyn HotkeyRegistration>> {
        anyhow::bail!("macOS hotkeys are scaffolded; implement Carbon/RegisterEventHotKey")
    }
}

#[cfg(target_os = "macos")]
pub fn default_platform_bundle() -> Result<PlatformBundle> {
    MacPlatform::bundle()
}

#[cfg(not(target_os = "macos"))]
pub fn default_platform_bundle() -> Result<PlatformBundle> {
    Ok(deskpilot_core::noop_platform_bundle())
}
