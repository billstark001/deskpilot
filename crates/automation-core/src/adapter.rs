use crate::types::*;
use anyhow::Result;
use std::sync::{mpsc, Arc};
use std::time::Instant;

pub trait InputAdapter: Send + Sync {
    fn key_down(&self, key: KeyCode) -> Result<()>;
    fn key_up(&self, key: KeyCode) -> Result<()>;
    fn press_key(&self, key: KeyCode, hold_ms: u64) -> Result<()> {
        self.key_down(key.clone())?;
        std::thread::sleep(std::time::Duration::from_millis(hold_ms));
        self.key_up(key)
    }

    fn mouse_move_abs(&self, x: i32, y: i32) -> Result<()>;
    fn mouse_move_rel(&self, dx: i32, dy: i32) -> Result<()>;
    fn mouse_down(&self, button: MouseButton) -> Result<()>;
    fn mouse_up(&self, button: MouseButton) -> Result<()>;
    fn click(&self, button: MouseButton) -> Result<()> {
        self.mouse_down(button)?;
        std::thread::sleep(std::time::Duration::from_millis(40));
        self.mouse_up(button)
    }
}

pub trait CaptureAdapter: Send + Sync {
    fn capture(&self, region: Option<Rect>) -> Result<ImageFrame>;
}

#[derive(Debug, Clone)]
pub enum RecordedEventKind {
    KeyPress { key: KeyCode },
    MouseMoveAbs { x: i32, y: i32 },
    MouseClick { button: MouseButton },
}

#[derive(Debug, Clone)]
pub struct RecordedEvent {
    pub at: Instant,
    pub kind: RecordedEventKind,
}

pub trait RecordingSession: Send {
    fn stop(&mut self) -> Result<()>;
}

pub trait RecorderAdapter: Send + Sync {
    fn start_recording(&self, tx: mpsc::Sender<RecordedEvent>)
        -> Result<Box<dyn RecordingSession>>;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HotkeyAction {
    Run,
    Stop,
    ToggleRecording,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HotkeyBinding {
    pub action: HotkeyAction,
    pub shortcut: String,
}

pub trait HotkeyRegistration: Send {
    fn stop(&mut self) -> Result<()>;
}

pub trait HotkeyAdapter: Send + Sync {
    fn start_hotkeys(
        &self,
        bindings: Vec<HotkeyBinding>,
        tx: mpsc::Sender<HotkeyAction>,
    ) -> Result<Box<dyn HotkeyRegistration>>;
}

#[derive(Clone)]
pub struct PlatformBundle {
    pub input: Arc<dyn InputAdapter>,
    pub capture: Arc<dyn CaptureAdapter>,
    pub recorder: Arc<dyn RecorderAdapter>,
    pub hotkeys: Arc<dyn HotkeyAdapter>,
}

#[derive(Debug, Clone, Default)]
pub struct NoopPlatform;

impl InputAdapter for NoopPlatform {
    fn key_down(&self, key: KeyCode) -> Result<()> {
        eprintln!("noop key_down({key})");
        Ok(())
    }

    fn key_up(&self, key: KeyCode) -> Result<()> {
        eprintln!("noop key_up({key})");
        Ok(())
    }

    fn mouse_move_abs(&self, x: i32, y: i32) -> Result<()> {
        eprintln!("noop mouse_move_abs({x}, {y})");
        Ok(())
    }

    fn mouse_move_rel(&self, dx: i32, dy: i32) -> Result<()> {
        eprintln!("noop mouse_move_rel({dx}, {dy})");
        Ok(())
    }

    fn mouse_down(&self, button: MouseButton) -> Result<()> {
        eprintln!("noop mouse_down({button})");
        Ok(())
    }

    fn mouse_up(&self, button: MouseButton) -> Result<()> {
        eprintln!("noop mouse_up({button})");
        Ok(())
    }
}

impl CaptureAdapter for NoopPlatform {
    fn capture(&self, region: Option<Rect>) -> Result<ImageFrame> {
        let rect = region.unwrap_or(Rect::new(0, 0, 1280, 720));
        Ok(ImageFrame::blank(
            rect.width.max(1),
            rect.height.max(1),
            Rgba::rgb(0, 0, 0),
        ))
    }
}

struct NoopRecordingSession;

impl RecordingSession for NoopRecordingSession {
    fn stop(&mut self) -> Result<()> {
        Ok(())
    }
}

impl RecorderAdapter for NoopPlatform {
    fn start_recording(
        &self,
        _tx: mpsc::Sender<RecordedEvent>,
    ) -> Result<Box<dyn RecordingSession>> {
        Ok(Box::new(NoopRecordingSession))
    }
}

struct NoopHotkeyRegistration;

impl HotkeyRegistration for NoopHotkeyRegistration {
    fn stop(&mut self) -> Result<()> {
        Ok(())
    }
}

impl HotkeyAdapter for NoopPlatform {
    fn start_hotkeys(
        &self,
        _bindings: Vec<HotkeyBinding>,
        _tx: mpsc::Sender<HotkeyAction>,
    ) -> Result<Box<dyn HotkeyRegistration>> {
        Ok(Box::new(NoopHotkeyRegistration))
    }
}

pub fn noop_platform_bundle() -> PlatformBundle {
    let platform = Arc::new(NoopPlatform);
    PlatformBundle {
        input: platform.clone(),
        capture: platform.clone(),
        recorder: platform.clone(),
        hotkeys: platform,
    }
}
