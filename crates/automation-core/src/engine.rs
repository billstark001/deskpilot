use crate::adapter::{CaptureAdapter, InputAdapter};
use crate::types::*;
use crate::vision::{load_rgba_image, VisionAdapter};
use crate::workspace::Workspace;
use anyhow::{Context, Result};
use parking_lot::Mutex;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::time::Duration;

#[derive(Debug, Clone)]
pub enum RuntimeEvent {
    Log(String),
    Status(String),
    Error(String),
    Finished,
}

#[derive(Clone)]
pub struct AutomationEngine {
    workspace: Workspace,
    input: Arc<dyn InputAdapter>,
    capture: Arc<dyn CaptureAdapter>,
    vision: Arc<dyn VisionAdapter>,
    stop_requested: Arc<AtomicBool>,
    tx: Option<mpsc::Sender<RuntimeEvent>>,
    last_match: Arc<Mutex<Option<MatchResult>>>,
}

impl AutomationEngine {
    pub fn new(
        workspace: Workspace,
        input: Arc<dyn InputAdapter>,
        capture: Arc<dyn CaptureAdapter>,
        vision: Arc<dyn VisionAdapter>,
        tx: Option<mpsc::Sender<RuntimeEvent>>,
    ) -> Self {
        Self {
            workspace,
            input,
            capture,
            vision,
            stop_requested: Arc::new(AtomicBool::new(false)),
            tx,
            last_match: Arc::new(Mutex::new(None)),
        }
    }

    pub fn workspace(&self) -> &Workspace {
        &self.workspace
    }

    pub fn stop_token(&self) -> Arc<AtomicBool> {
        self.stop_requested.clone()
    }

    pub fn request_stop(&self) {
        self.stop_requested.store(true, Ordering::SeqCst);
        self.emit(RuntimeEvent::Status("stop requested".to_string()));
    }

    pub fn reset_stop(&self) {
        self.stop_requested.store(false, Ordering::SeqCst);
    }

    pub fn is_stop_requested(&self) -> bool {
        self.stop_requested.load(Ordering::SeqCst)
    }

    pub fn emit(&self, event: RuntimeEvent) {
        if let Some(tx) = &self.tx {
            let _ = tx.send(event);
        }
    }

    pub fn log(&self, msg: impl Into<String>) {
        self.emit(RuntimeEvent::Log(msg.into()));
    }

    pub fn wait_ms(&self, ms: u64) -> Result<()> {
        let mut remaining = ms;
        while remaining > 0 {
            self.check_stop()?;
            let step = remaining.min(50);
            std::thread::sleep(Duration::from_millis(step));
            remaining -= step;
        }
        Ok(())
    }

    pub fn check_stop(&self) -> Result<()> {
        if self.is_stop_requested() {
            anyhow::bail!("script stopped");
        }
        Ok(())
    }

    pub fn press(&self, key: KeyCode, hold_ms: u64) -> Result<()> {
        self.check_stop()?;
        self.emit(RuntimeEvent::Status(format!("press {key} {hold_ms}ms")));
        self.input.press_key(key, hold_ms)
    }

    pub fn key_down(&self, key: KeyCode) -> Result<()> {
        self.check_stop()?;
        self.emit(RuntimeEvent::Status(format!("key down {key}")));
        self.input.key_down(key)
    }

    pub fn key_up(&self, key: KeyCode) -> Result<()> {
        self.check_stop()?;
        self.emit(RuntimeEvent::Status(format!("key up {key}")));
        self.input.key_up(key)
    }

    pub fn move_abs(&self, x: i32, y: i32) -> Result<()> {
        self.check_stop()?;
        self.emit(RuntimeEvent::Status(format!("move abs {x},{y}")));
        self.input.mouse_move_abs(x, y)
    }

    pub fn move_rel(&self, dx: i32, dy: i32) -> Result<()> {
        self.check_stop()?;
        self.emit(RuntimeEvent::Status(format!("move rel {dx},{dy}")));
        self.input.mouse_move_rel(dx, dy)
    }

    pub fn click(&self, button: MouseButton) -> Result<()> {
        self.check_stop()?;
        self.emit(RuntimeEvent::Status(format!("click {button}")));
        self.input.click(button)
    }

    pub fn capture(&self, region: Option<Rect>) -> Result<ImageFrame> {
        self.check_stop()?;
        self.capture.capture(region)
    }

    pub fn pixel_matches(&self, x: i32, y: i32, color: Rgba, tolerance: u8) -> Result<bool> {
        let frame = self.capture(None)?;
        self.vision.pixel_matches(&frame, x, y, color, tolerance)
    }

    pub fn region_avg_matches(&self, region: Rect, color: Rgba, tolerance: u8) -> Result<bool> {
        let frame = self.capture(Some(region))?;
        let local = Rect::new(0, 0, frame.width, frame.height);
        self.vision
            .region_average_matches(&frame, local, color, tolerance)
    }

    pub fn template_match(
        &self,
        template_path: &str,
        region: Option<Rect>,
        threshold: f32,
    ) -> Result<bool> {
        let full = self
            .workspace
            .resolve_existing(template_path)
            .with_context(|| format!("resolve template path: {template_path}"))?;
        let template = load_rgba_image(&full)
            .with_context(|| format!("load template image: {}", full.display()))?;
        let frame = self.capture(None)?;
        let result = self
            .vision
            .template_match(&frame, &template, region, threshold)?;
        *self.last_match.lock() = Some(result.clone());
        self.emit(RuntimeEvent::Status(format!(
            "template_match found={} score={:.3}",
            result.found, result.score
        )));
        Ok(result.found)
    }

    pub fn last_match(&self) -> Option<MatchResult> {
        self.last_match.lock().clone()
    }

    pub fn move_to_last_match_center(&self) -> Result<bool> {
        let Some(p) = self.last_match().and_then(|m| m.center()) else {
            return Ok(false);
        };
        self.move_abs(p.x, p.y)?;
        Ok(true)
    }

    pub fn workspace_path(&self, rel: &str) -> Result<PathBuf> {
        if rel.is_empty() {
            return Ok(self.workspace.root().to_path_buf());
        }
        self.workspace.resolve_existing(rel)
    }
}
