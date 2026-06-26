use anyhow::Result;
use deskpilot_core::script::StarlarkRunner;
use deskpilot_core::{
    noop_platform_bundle, ActiveScriptRecording, AutomationEngine, BasicVision, PlatformBundle,
    RuntimeEvent, ScriptRecorder, Workspace,
};
use parking_lot::Mutex;
use slint::ComponentHandle;
use std::path::PathBuf;
use std::sync::{mpsc, Arc};
use std::thread;

#[cfg(feature = "opencv-backend")]
use deskpilot_core::OpenCvVision;

slint::include_modules!();

#[derive(Clone)]
struct AppState {
    workspace: Arc<Mutex<Workspace>>,
    engine: Arc<Mutex<Arc<AutomationEngine>>>,
    platform: PlatformBundle,
    active_recording: Arc<Mutex<Option<ActiveScriptRecording>>>,
}

fn main() -> Result<()> {
    let initial_workspace = Workspace::open_or_create(Workspace::default_root())?;
    initial_workspace.ensure_example_files()?;
    let platform = default_platform();
    let (event_tx, event_rx) = mpsc::channel::<RuntimeEvent>();
    let engine = make_engine(initial_workspace.clone(), platform.clone(), Some(event_tx));

    let ui = AppWindow::new()?;
    ui.set_workspace_path(
        initial_workspace
            .root()
            .to_string_lossy()
            .to_string()
            .into(),
    );
    ui.set_script_path("scripts/main.star".into());
    ui.set_script_text(initial_workspace.read_script("scripts/main.star")?.into());
    ui.set_status_text("Idle".into());
    ui.set_scripts_text(initial_workspace.list_scripts()?.join("\n").into());

    let state = AppState {
        workspace: Arc::new(Mutex::new(initial_workspace)),
        engine: Arc::new(Mutex::new(engine)),
        platform,
        active_recording: Arc::new(Mutex::new(None)),
    };

    wire_callbacks(&ui, state.clone());
    wire_event_pump(&ui, event_rx);

    ui.run()?;
    Ok(())
}

fn make_engine(
    workspace: Workspace,
    platform: PlatformBundle,
    tx: Option<mpsc::Sender<RuntimeEvent>>,
) -> Arc<AutomationEngine> {
    #[cfg(feature = "opencv-backend")]
    let vision: Arc<dyn deskpilot_core::VisionAdapter> = Arc::new(OpenCvVision::new());

    #[cfg(not(feature = "opencv-backend"))]
    let vision: Arc<dyn deskpilot_core::VisionAdapter> = Arc::new(BasicVision);

    Arc::new(AutomationEngine::new(
        workspace,
        platform.input,
        platform.capture,
        vision,
        tx,
    ))
}

fn default_platform() -> PlatformBundle {
    #[cfg(target_os = "windows")]
    {
        deskpilot_windows::default_platform_bundle().unwrap_or_else(|e| {
            eprintln!("failed to create Windows platform: {e:#}; falling back to noop");
            noop_platform_bundle()
        })
    }

    #[cfg(target_os = "macos")]
    {
        deskpilot_mac::default_platform_bundle().unwrap_or_else(|e| {
            eprintln!("failed to create macOS platform: {e:#}; falling back to noop");
            noop_platform_bundle()
        })
    }

    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        noop_platform_bundle()
    }
}

fn wire_callbacks(ui: &AppWindow, state: AppState) {
    let weak = ui.as_weak();
    let st = state.clone();
    ui.on_open_default_workspace(move || {
        let weak = weak.clone();
        let st = st.clone();
        run_ui_task(weak, move |ui| {
            open_workspace(&st, Workspace::default_root(), ui)
        });
    });

    let weak = ui.as_weak();
    let st = state.clone();
    ui.on_load_workspace(move |path| {
        let weak = weak.clone();
        let st = st.clone();
        run_ui_task(weak, move |ui| {
            open_workspace(&st, PathBuf::from(path.as_str()), ui)
        });
    });

    let weak = ui.as_weak();
    let st = state.clone();
    ui.on_load_script(move |rel| {
        let weak = weak.clone();
        let st = st.clone();
        run_ui_task(weak, move |ui| {
            let ws = st.workspace.lock().clone();
            let text = ws.read_script(rel.as_str())?;
            ui.set_script_text(text.into());
            ui.set_status_text(format!("Loaded {rel}").into());
            Ok(())
        });
    });

    let weak = ui.as_weak();
    let st = state.clone();
    ui.on_save_script(move |rel, text| {
        let weak = weak.clone();
        let st = st.clone();
        run_ui_task(weak, move |ui| {
            let ws = st.workspace.lock().clone();
            ws.write_script(rel.as_str(), text.as_str())?;
            ui.set_scripts_text(ws.list_scripts()?.join("\n").into());
            ui.set_status_text(format!("Saved {rel}").into());
            Ok(())
        });
    });

    let weak = ui.as_weak();
    let st = state.clone();
    ui.on_run_script(move |rel| {
        let Some(ui) = weak.upgrade() else {
            return;
        };
        let engine = st.engine.lock().clone();
        let rel = rel.to_string();
        ui.set_status_text(format!("Running {rel}").into());
        thread::spawn(move || {
            let runner = StarlarkRunner::new(engine);
            let _ = runner.run_file(&rel);
        });
    });

    let st = state.clone();
    ui.on_stop_script(move || {
        st.engine.lock().request_stop();
    });

    let weak = ui.as_weak();
    let st = state.clone();
    ui.on_start_recording(move |rel| {
        let weak = weak.clone();
        let st = st.clone();
        run_ui_task(weak, move |ui| {
            if st.active_recording.lock().is_some() {
                anyhow::bail!("recording is already active");
            }
            let ws = st.workspace.lock().clone();
            let path = ws.resolve_for_write(rel.as_str())?;
            let rec = ScriptRecorder::start(st.platform.recorder.clone(), path)?;
            *st.active_recording.lock() = Some(rec);
            ui.set_status_text(format!("Recording to {rel}").into());
            Ok(())
        });
    });

    let weak = ui.as_weak();
    let st = state.clone();
    ui.on_stop_recording(move || {
        let weak = weak.clone();
        let st = st.clone();
        run_ui_task(weak, move |ui| {
            let rec = st.active_recording.lock().take();
            if let Some(rec) = rec {
                let count = rec.stop()?;
                let ws = st.workspace.lock().clone();
                ui.set_scripts_text(ws.list_scripts()?.join("\n").into());
                ui.set_status_text(format!("Recording stopped, {count} events written").into());
            } else {
                ui.set_status_text("No active recording".into());
            }
            Ok(())
        });
    });

    let weak = ui.as_weak();
    let st = state;
    ui.on_refresh_scripts(move || {
        let weak = weak.clone();
        let st = st.clone();
        run_ui_task(weak, move |ui| {
            let ws = st.workspace.lock().clone();
            ui.set_scripts_text(ws.list_scripts()?.join("\n").into());
            Ok(())
        });
    });
}

fn open_workspace(state: &AppState, path: PathBuf, ui: &AppWindow) -> Result<()> {
    let ws = Workspace::open_or_create(path)?;
    ws.ensure_example_files()?;
    let (tx, rx) = mpsc::channel::<RuntimeEvent>();
    let engine = make_engine(ws.clone(), state.platform.clone(), Some(tx));
    *state.workspace.lock() = ws.clone();
    *state.engine.lock() = engine;

    ui.set_workspace_path(ws.root().to_string_lossy().to_string().into());
    ui.set_script_path("scripts/main.star".into());
    ui.set_script_text(ws.read_script("scripts/main.star")?.into());
    ui.set_scripts_text(ws.list_scripts()?.join("\n").into());
    ui.set_status_text("Workspace opened".into());
    wire_event_pump(ui, rx);
    Ok(())
}

fn wire_event_pump(ui: &AppWindow, rx: mpsc::Receiver<RuntimeEvent>) {
    let weak = ui.as_weak();
    thread::spawn(move || {
        while let Ok(event) = rx.recv() {
            let weak = weak.clone();
            let text = match event {
                RuntimeEvent::Log(s) => format!("Log: {s}"),
                RuntimeEvent::Status(s) => s,
                RuntimeEvent::Error(s) => format!("Error: {s}"),
                RuntimeEvent::Finished => "Finished".to_string(),
            };
            let _ = slint::invoke_from_event_loop(move || {
                if let Some(ui) = weak.upgrade() {
                    ui.set_status_text(text.into());
                }
            });
        }
    });
}

fn run_ui_task<F>(weak: slint::Weak<AppWindow>, f: F)
where
    F: FnOnce(&AppWindow) -> Result<()> + 'static,
{
    if let Some(ui) = weak.upgrade() {
        if let Err(e) = f(&ui) {
            ui.set_status_text(format!("Error: {e:#}").into());
        }
    }
}
