use crate::adapter::{RecordedEvent, RecordedEventKind, RecorderAdapter, RecordingSession};
use anyhow::Result;
use chrono::Local;
use std::fmt::Write as _;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

pub struct ActiveScriptRecording {
    stop: Arc<AtomicBool>,
    session: Box<dyn RecordingSession>,
    writer: Option<JoinHandle<Result<usize>>>,
}

impl ActiveScriptRecording {
    pub fn stop(mut self) -> Result<usize> {
        self.stop.store(true, Ordering::SeqCst);
        self.session.stop()?;
        match self.writer.take() {
            Some(handle) => handle
                .join()
                .unwrap_or_else(|_| anyhow::bail!("recorder writer thread panicked")),
            None => Ok(0),
        }
    }
}

pub struct ScriptRecorder;

impl ScriptRecorder {
    pub fn start(
        adapter: Arc<dyn RecorderAdapter>,
        output: PathBuf,
    ) -> Result<ActiveScriptRecording> {
        if let Some(parent) = output.parent() {
            fs::create_dir_all(parent)?;
        }
        let (tx, rx) = mpsc::channel::<RecordedEvent>();
        let session = adapter.start_recording(tx)?;
        let stop = Arc::new(AtomicBool::new(false));
        let writer_stop = stop.clone();
        let writer = thread::spawn(move || write_recorded_script(rx, output, writer_stop));
        Ok(ActiveScriptRecording {
            stop,
            session,
            writer: Some(writer),
        })
    }
}

fn write_recorded_script(
    rx: mpsc::Receiver<RecordedEvent>,
    output: PathBuf,
    stop: Arc<AtomicBool>,
) -> Result<usize> {
    let mut events = Vec::new();
    while !stop.load(Ordering::SeqCst) {
        match rx.recv_timeout(Duration::from_millis(100)) {
            Ok(ev) => events.push(ev),
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
    }
    while let Ok(ev) = rx.try_recv() {
        events.push(ev);
    }

    let mut script = String::new();
    writeln!(&mut script, "# Recorded by DeskPilot")?;
    writeln!(
        &mut script,
        "# {}",
        Local::now().format("%Y-%m-%d %H:%M:%S")
    )?;
    writeln!(&mut script)?;

    let mut last_at: Option<Instant> = None;
    let mut count = 0usize;
    for ev in events {
        if let Some(prev) = last_at {
            let gap = ev.at.saturating_duration_since(prev).as_millis() as u64;
            if gap >= 30 {
                writeln!(&mut script, "wait_ms({gap})")?;
            }
        }
        last_at = Some(ev.at);
        match ev.kind {
            RecordedEventKind::KeyPress { key } => {
                writeln!(&mut script, "press({:?}, 50)", key.to_string())?;
            }
            RecordedEventKind::MouseMoveAbs { x, y } => {
                writeln!(&mut script, "move_abs({x}, {y})")?;
            }
            RecordedEventKind::MouseClick { button } => {
                writeln!(&mut script, "click({:?})", button.to_string())?;
            }
        }
        count += 1;
    }
    fs::write(output, script)?;
    Ok(count)
}
