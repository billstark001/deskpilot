use anyhow::Result;
use deskpilot_core::script::StarlarkRunner;
use deskpilot_core::{
    noop_platform_bundle, ActiveScriptRecording, AutomationEngine, BasicVision, HotkeyAction,
    HotkeyBinding, HotkeyRegistration, PlatformBundle, RuntimeEvent, ScriptRecorder, Workspace,
};
use parking_lot::Mutex;
use slint::{ComponentHandle, ModelRc, SharedString, StyledText, VecModel};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{mpsc, Arc};
use std::thread;

#[cfg(feature = "opencv-backend")]
use deskpilot_core::OpenCvVision;

mod analysis;
mod locale;

use analysis::{diagnose_starlark, highlight_starlark};
use locale::{apply_locale, language_code_from_display, set_theme_options};

slint::include_modules!();

#[derive(Clone)]
struct AppState {
    workspace: Arc<Mutex<Workspace>>,
    engine: Arc<Mutex<Arc<AutomationEngine>>>,
    platform: PlatformBundle,
    active_recording: Arc<Mutex<Option<ActiveScriptRecording>>>,
    active_recording_path: Arc<Mutex<Option<String>>>,
    open_tabs: Arc<Mutex<Vec<String>>>,
    open_docs: Arc<Mutex<HashMap<String, String>>>,
    saved_docs: Arc<Mutex<HashMap<String, String>>>,
    analysis_cache: Arc<Mutex<HashMap<String, AnalysisSnapshot>>>,
    expanded_dirs: Arc<Mutex<HashSet<String>>>,
    file_clipboard: Arc<Mutex<Option<FileClipboard>>>,
    hotkey_registration: Arc<Mutex<Option<Box<dyn HotkeyRegistration>>>>,
}

#[derive(Clone)]
struct FileClipboard {
    path: String,
    cut: bool,
}

#[derive(Clone)]
struct AnalysisSnapshot {
    text: String,
    dark: bool,
    highlighted: StyledText,
    diagnostics: String,
    line_numbers: String,
    line_count: i32,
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
    let initial_script = initial_workspace.read_script("scripts/main.star")?;
    ui.set_script_text(initial_script.clone().into());
    ui.set_status_text("Idle".into());
    ui.set_language("zh".into());
    ui.set_dark_theme(false);
    apply_locale(&ui, "zh")?;
    set_theme_options(&ui);
    refresh_analysis(&ui, &initial_script, false);
    ui.set_line_numbers_text(line_numbers_for(&initial_script).into());
    ui.set_script_dirty(false);

    let state = AppState {
        workspace: Arc::new(Mutex::new(initial_workspace.clone())),
        engine: Arc::new(Mutex::new(engine)),
        platform,
        active_recording: Arc::new(Mutex::new(None)),
        active_recording_path: Arc::new(Mutex::new(None)),
        open_tabs: Arc::new(Mutex::new(vec!["scripts/main.star".to_string()])),
        open_docs: Arc::new(Mutex::new(HashMap::from([(
            "scripts/main.star".to_string(),
            initial_script,
        )]))),
        saved_docs: Arc::new(Mutex::new(HashMap::from([(
            "scripts/main.star".to_string(),
            initial_workspace.read_script("scripts/main.star")?,
        )]))),
        analysis_cache: Arc::new(Mutex::new(HashMap::new())),
        expanded_dirs: Arc::new(Mutex::new(HashSet::from(["scripts".to_string()]))),
        file_clipboard: Arc::new(Mutex::new(None)),
        hotkey_registration: Arc::new(Mutex::new(None)),
    };
    refresh_workspace_views(&ui, &state)?;

    wire_callbacks(&ui, state.clone());
    wire_event_pump(&ui, event_rx);
    let (hotkey_tx, hotkey_rx) = mpsc::channel::<HotkeyAction>();
    start_configured_hotkeys(&ui, &state, hotkey_tx);
    wire_hotkey_pump(&ui, hotkey_rx);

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
        let rel = rel.to_string();
        if let Some(ui) = weak.upgrade() {
            if ui.get_script_path().as_str() == rel {
                return;
            }
            let open_text = { st.open_docs.lock().get(&rel).cloned() };
            if let Some(text) = open_text {
                show_document(&st, &ui, &rel, &text, format!("Loaded {rel}"));
                return;
            }
            ui.set_status_text(format!("Loading {rel}").into());
        }

        let weak = weak.clone();
        let st = st.clone();
        thread::spawn(move || {
            let ws = st.workspace.lock().clone();
            let result = ws.read_script(&rel);
            let _ = slint::invoke_from_event_loop(move || {
                if let Some(ui) = weak.upgrade() {
                    match result {
                        Ok(text) => {
                            st.open_docs.lock().insert(rel.clone(), text.clone());
                            st.saved_docs.lock().insert(rel.clone(), text.clone());
                            show_document(&st, &ui, &rel, &text, format!("Loaded {rel}"));
                        }
                        Err(e) => ui.set_status_text(format!("Error: {e:#}").into()),
                    }
                }
            });
        });
    });

    let weak = ui.as_weak();
    let st = state.clone();
    ui.on_save_script(move |rel, text| {
        let weak = weak.clone();
        let st = st.clone();
        run_ui_task(weak, move |ui| {
            let ws = st.workspace.lock().clone();
            st.open_docs
                .lock()
                .insert(rel.to_string(), text.to_string());
            ws.write_script(rel.as_str(), text.as_str())?;
            st.saved_docs
                .lock()
                .insert(rel.to_string(), text.to_string());
            ui.set_script_dirty(false);
            refresh_workspace_views(ui, &st)?;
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
    ui.on_start_recording(move |_rel| {
        let weak = weak.clone();
        let st = st.clone();
        run_ui_task(weak, move |ui| {
            if st.active_recording.lock().is_some() {
                anyhow::bail!("recording is already active");
            }
            let ws = st.workspace.lock().clone();
            let rel = generated_recording_script_path();
            let path = ws.resolve_for_write(rel.as_str())?;
            let rec = ScriptRecorder::start(st.platform.recorder.clone(), path)?;
            *st.active_recording.lock() = Some(rec);
            *st.active_recording_path.lock() = Some(rel.clone());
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
            let recorded_path = st.active_recording_path.lock().take();
            if let Some(rec) = rec {
                let count = rec.stop()?;
                refresh_workspace_views(ui, &st)?;
                if let Some(path) = recorded_path {
                    let text = st.workspace.lock().read_script(&path)?;
                    st.open_docs.lock().insert(path.clone(), text.clone());
                    st.saved_docs.lock().insert(path.clone(), text.clone());
                    show_document(
                        &st,
                        ui,
                        &path,
                        &text,
                        format!("Recording stopped, {count} events written"),
                    );
                    return Ok(());
                }
                ui.set_status_text(format!("Recording stopped, {count} events written").into());
            } else {
                ui.set_status_text("No active recording".into());
            }
            Ok(())
        });
    });

    let weak = ui.as_weak();
    let st = state.clone();
    ui.on_refresh_scripts(move || {
        let weak = weak.clone();
        let st = st.clone();
        run_ui_task(weak, move |ui| {
            refresh_workspace_views(ui, &st)?;
            Ok(())
        });
    });

    let weak = ui.as_weak();
    let st = state.clone();
    ui.on_analyze_script(move |text| {
        if let Some(ui) = weak.upgrade() {
            refresh_analysis_for_path(&st, &ui, ui.get_script_path().as_str(), text.as_str());
        }
    });

    let weak = ui.as_weak();
    ui.on_language_changed(move |language| {
        if let Some(ui) = weak.upgrade() {
            let code = language_code_from_display(language.as_str());
            if let Err(e) = apply_locale(&ui, code) {
                ui.set_status_text(format!("Error: {e:#}").into());
            } else {
                ui.set_language(code.into());
                ui.set_status_text(format!("Language: {code}").into());
            }
        }
    });

    let weak = ui.as_weak();
    let st = state.clone();
    ui.on_theme_changed(move |theme| {
        if let Some(ui) = weak.upgrade() {
            let tr = ui.get_tr();
            let dark = theme.as_str() == tr.dark.as_str() || theme.as_str() == "Dark";
            ui.set_dark_theme(dark);
            ui.set_theme_display(if dark { tr.dark } else { tr.light });
            refresh_analysis_for_path(
                &st,
                &ui,
                ui.get_script_path().as_str(),
                ui.get_script_text().as_str(),
            );
        }
    });

    let weak = ui.as_weak();
    ui.on_shortcut_action(move |action| {
        if let Some(ui) = weak.upgrade() {
            match action.as_str() {
                "run" => ui.invoke_run_script(ui.get_script_path()),
                "stop" => ui.invoke_stop_script(),
                "record-toggle" => {
                    if ui.get_status_text().as_str().starts_with("Recording") {
                        ui.invoke_stop_recording();
                    } else {
                        ui.invoke_start_recording(ui.get_script_path());
                    }
                }
                "settings" => ui.set_active_page("settings".into()),
                _ => {}
            }
        }
    });

    let weak = ui.as_weak();
    ui.on_resize_sidebar(move |delta| {
        if let Some(ui) = weak.upgrade() {
            ui.set_sidebar_width((ui.get_sidebar_width() + delta).clamp(180.0, 420.0));
        }
    });

    let weak = ui.as_weak();
    let st = state.clone();
    ui.on_toggle_tree_node(move |path| {
        let weak = weak.clone();
        let st = st.clone();
        run_ui_task(weak, move |ui| {
            let path = path.to_string();
            let mut expanded = st.expanded_dirs.lock();
            if !expanded.insert(path.clone()) {
                expanded.remove(&path);
            }
            drop(expanded);
            refresh_workspace_views(ui, &st)?;
            Ok(())
        });
    });

    let weak = ui.as_weak();
    let st = state.clone();
    ui.on_file_menu_action(move |action, path| {
        if let Some(ui) = weak.upgrade() {
            match action.as_str() {
                "new-file" | "new-folder" | "rename" | "duplicate" => {
                    ui.set_pending_file_action(action.clone());
                    ui.set_pending_file_path(path.clone());
                    ui.set_file_action_target(
                        suggest_file_target(path.as_str(), action.as_str()).into(),
                    );
                }
                "cut" | "copy" | "paste" | "delete" | "open-system" => {
                    ui.invoke_apply_file_action(action, path, "".into())
                }
                "open" => {
                    let is_dir = st
                        .workspace
                        .lock()
                        .resolve_existing(path.as_str())
                        .map(|p| p.is_dir())
                        .unwrap_or(false);
                    if is_dir {
                        ui.invoke_toggle_tree_node(path);
                    } else {
                        ui.invoke_load_script(path);
                    }
                }
                _ => {}
            }
        }
    });

    let weak = ui.as_weak();
    let st = state.clone();
    ui.on_apply_file_action(move |action, path, target| {
        let weak = weak.clone();
        let st = st.clone();
        run_ui_task(weak, move |ui| {
            apply_file_action(&st, ui, action.as_str(), path.as_str(), target.as_str())?;
            ui.set_pending_file_action("".into());
            ui.set_pending_file_path("".into());
            ui.set_file_action_target("".into());
            Ok(())
        });
    });

    let weak = ui.as_weak();
    let st = state.clone();
    ui.on_select_tab(move |path| {
        let weak = weak.clone();
        let st = st.clone();
        run_ui_task(weak, move |ui| {
            let path = path.to_string();
            if ui.get_script_path().as_str() == path {
                return Ok(());
            }
            let open_text = { st.open_docs.lock().get(&path).cloned() };
            if let Some(text) = open_text {
                show_document(&st, ui, &path, &text, format!("Loaded {path}"));
            }
            Ok(())
        });
    });

    let weak = ui.as_weak();
    let st = state.clone();
    ui.on_close_tab(move |path| {
        let weak = weak.clone();
        let st = st.clone();
        run_ui_task(weak, move |ui| {
            close_tab(&st, ui, path.as_str())?;
            Ok(())
        });
    });

    let weak = ui.as_weak();
    let st = state;
    ui.on_update_open_doc(move |path, text| {
        let path = path.to_string();
        let text = text.to_string();
        st.open_docs.lock().insert(path.clone(), text.clone());
        st.analysis_cache.lock().remove(&path);
        let dirty = is_dirty(&st, &path, &text);
        if let Some(ui) = weak.upgrade() {
            ui.set_script_dirty(dirty);
            set_open_tabs(&ui, &st);
        }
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
    let script = ws.read_script("scripts/main.star")?;
    ui.set_script_text(script.clone().into());
    st_reset_documents(state, "scripts/main.star", script.clone());
    refresh_workspace_views(ui, state)?;
    refresh_analysis_for_path(state, ui, "scripts/main.star", &script);
    ui.set_status_text("Workspace opened".into());
    wire_event_pump(ui, rx);
    Ok(())
}

fn st_reset_documents(state: &AppState, path: &str, text: String) {
    *state.open_tabs.lock() = vec![path.to_string()];
    *state.open_docs.lock() = HashMap::from([(path.to_string(), text)]);
    let saved = state.open_docs.lock().clone();
    *state.saved_docs.lock() = saved;
    state.analysis_cache.lock().clear();
    *state.expanded_dirs.lock() = HashSet::from(["scripts".to_string()]);
}

fn refresh_workspace_views(ui: &AppWindow, state: &AppState) -> Result<()> {
    let ws = state.workspace.lock().clone();
    let scripts = ws.list_scripts()?;
    set_scripts_text(ui, scripts);
    set_open_tabs(ui, state);
    set_file_tree(ui, &ws, &state.expanded_dirs.lock())?;
    Ok(())
}

fn set_scripts_text(ui: &AppWindow, scripts: Vec<String>) {
    ui.set_scripts_text(scripts.join("\n").into());
}

fn set_open_tabs(ui: &AppWindow, state: &AppState) {
    let docs = state.open_docs.lock();
    let saved = state.saved_docs.lock();
    let rows: Vec<OpenTab> = state
        .open_tabs
        .lock()
        .iter()
        .map(|path| OpenTab {
            path: path.clone().into(),
            dirty: docs
                .get(path)
                .zip(saved.get(path))
                .map(|(doc, saved)| doc != saved)
                .unwrap_or(false),
        })
        .collect();
    ui.set_open_tabs(ModelRc::new(VecModel::from(rows)));
}

fn add_open_tab(state: &AppState, rel: &str) {
    let mut tabs = state.open_tabs.lock();
    if !tabs.iter().any(|tab| tab == rel) {
        tabs.push(rel.to_string());
    }
}

fn close_tab(state: &AppState, ui: &AppWindow, rel: &str) -> Result<()> {
    {
        let mut tabs = state.open_tabs.lock();
        tabs.retain(|tab| tab != rel);
        if tabs.is_empty() {
            tabs.push("scripts/main.star".to_string());
        }
    }
    state.open_docs.lock().remove(rel);
    state.saved_docs.lock().remove(rel);
    set_open_tabs(ui, state);

    if ui.get_script_path().as_str() == rel {
        let next = state
            .open_tabs
            .lock()
            .first()
            .cloned()
            .unwrap_or_else(|| "scripts/main.star".to_string());
        let open_text = { state.open_docs.lock().get(&next).cloned() };
        let text = if let Some(text) = open_text {
            text
        } else {
            let text = state.workspace.lock().read_script(&next)?;
            state.open_docs.lock().insert(next.clone(), text.clone());
            text
        };
        show_document(state, ui, &next, &text, format!("Loaded {next}"));
    }
    Ok(())
}

fn set_file_tree(
    ui: &AppWindow,
    workspace: &Workspace,
    expanded_dirs: &HashSet<String>,
) -> Result<()> {
    let root = workspace.root().join("scripts");
    let mut nodes = Vec::new();
    collect_file_nodes(workspace, &root, 0, expanded_dirs, &mut nodes)?;
    ui.set_file_nodes(ModelRc::new(VecModel::from(nodes)));
    Ok(())
}

fn collect_file_nodes(
    workspace: &Workspace,
    dir: &std::path::Path,
    depth: i32,
    expanded_dirs: &HashSet<String>,
    out: &mut Vec<FileNode>,
) -> Result<()> {
    if !dir.exists() {
        return Ok(());
    }

    let rel = dir
        .strip_prefix(workspace.root())?
        .to_string_lossy()
        .replace('\\', "/");
    let name = dir
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("scripts")
        .to_string();
    let expanded = expanded_dirs.contains(&rel);
    out.push(FileNode {
        path: rel.clone().into(),
        name: name.into(),
        depth,
        is_dir: true,
        expanded,
    });

    if !expanded {
        return Ok(());
    }

    let mut dirs = Vec::new();
    let mut files = Vec::new();
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        if path.is_dir() {
            dirs.push(path);
        } else if path.extension().and_then(|s| s.to_str()) == Some("star") {
            files.push(path);
        }
    }
    dirs.sort();
    files.sort();

    for dir in dirs {
        collect_file_nodes(workspace, &dir, depth + 1, expanded_dirs, out)?;
    }
    for file in files {
        let rel = file
            .strip_prefix(workspace.root())?
            .to_string_lossy()
            .replace('\\', "/");
        let name = file
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or_default()
            .to_string();
        out.push(FileNode {
            path: rel.into(),
            name: name.into(),
            depth: depth + 1,
            is_dir: false,
            expanded: false,
        });
    }
    Ok(())
}

fn refresh_analysis(ui: &AppWindow, text: &str, dark: bool) {
    let markup = highlight_starlark(text, dark);
    let highlighted =
        StyledText::from_markdown(&markup).unwrap_or_else(|_| StyledText::from_plain_text(text));
    ui.set_highlight_markup(highlighted);
    ui.set_code_line_count(line_count_for(text));
    ui.set_line_numbers_text(line_numbers_for(text).into());
    ui.set_diagnostics_text(diagnose_starlark(text).into());
}

fn refresh_analysis_for_path(state: &AppState, ui: &AppWindow, path: &str, text: &str) {
    let dark = ui.get_dark_theme();
    let cached = state.analysis_cache.lock().get(path).cloned();
    if let Some(snapshot) = cached {
        if snapshot.text == text && snapshot.dark == dark {
            ui.set_highlight_markup(snapshot.highlighted);
            ui.set_code_line_count(snapshot.line_count);
            ui.set_line_numbers_text(snapshot.line_numbers.into());
            ui.set_diagnostics_text(snapshot.diagnostics.into());
            return;
        }
    }

    let markup = highlight_starlark(text, dark);
    let highlighted =
        StyledText::from_markdown(&markup).unwrap_or_else(|_| StyledText::from_plain_text(text));
    let line_count = line_count_for(text);
    let line_numbers = line_numbers_for(text);
    let diagnostics = diagnose_starlark(text);

    ui.set_highlight_markup(highlighted.clone());
    ui.set_code_line_count(line_count);
    ui.set_line_numbers_text(line_numbers.clone().into());
    ui.set_diagnostics_text(diagnostics.clone().into());
    state.analysis_cache.lock().insert(
        path.to_string(),
        AnalysisSnapshot {
            text: text.to_string(),
            dark,
            highlighted,
            diagnostics,
            line_numbers,
            line_count,
        },
    );
}

fn line_numbers_for(text: &str) -> String {
    let count = line_count_for(text);
    (1..=count)
        .map(|line| format!("{line:>4}"))
        .collect::<Vec<_>>()
        .join("\n")
}

fn line_count_for(text: &str) -> i32 {
    text.split('\n').count().max(1) as i32
}

fn show_document(
    state: &AppState,
    ui: &AppWindow,
    rel: &str,
    text: &str,
    status: impl Into<SharedString>,
) {
    add_open_tab(state, rel);
    set_open_tabs(ui, state);
    ui.set_script_path(rel.into());
    ui.set_script_text(text.into());
    ui.set_script_dirty(is_dirty(state, rel, text));
    refresh_analysis_for_path(state, ui, rel, text);
    ui.set_status_text(status.into());
}

fn is_dirty(state: &AppState, rel: &str, text: &str) -> bool {
    state
        .saved_docs
        .lock()
        .get(rel)
        .map(|saved| saved != text)
        .unwrap_or(false)
}

fn generated_recording_script_path() -> String {
    let stamp = chrono::Local::now().format("%Y-%m-%dT%H-%M-%S");
    format!("scripts/recordings/recording_{stamp}.star")
}

fn suggest_file_target(path: &str, action: &str) -> String {
    let source = Path::new(path);
    if action == "new-file" {
        let parent = if path.ends_with(".star") {
            source
                .parent()
                .and_then(|p| p.to_str())
                .unwrap_or("scripts")
        } else {
            path
        };
        return format!("{parent}/new_script.star").replace('\\', "/");
    }
    if action == "new-folder" {
        let parent = if path.ends_with(".star") {
            source
                .parent()
                .and_then(|p| p.to_str())
                .unwrap_or("scripts")
        } else {
            path
        };
        return format!("{parent}/new_folder").replace('\\', "/");
    }

    let parent = source
        .parent()
        .and_then(|p| p.to_str())
        .unwrap_or("scripts");
    let stem = source
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("script");
    let ext = source.extension().and_then(|s| s.to_str()).unwrap_or("");
    let suffix = if action == "rename" {
        "renamed"
    } else {
        "copy"
    };
    if ext.is_empty() {
        format!("{parent}/{stem}_{suffix}").replace('\\', "/")
    } else {
        format!("{parent}/{stem}_{suffix}.{ext}").replace('\\', "/")
    }
}

fn normalize_target_path(source: &str, target: &str) -> String {
    let target = target.trim();
    if target.contains('/') || target.contains('\\') {
        return target.replace('\\', "/");
    }
    let parent = std::path::Path::new(source)
        .parent()
        .and_then(|p| p.to_str())
        .unwrap_or("scripts");
    format!("{parent}/{target}").replace('\\', "/")
}

fn apply_file_action(
    state: &AppState,
    ui: &AppWindow,
    action: &str,
    path: &str,
    target: &str,
) -> Result<()> {
    let ws = state.workspace.lock().clone();
    match action {
        "new-file" => {
            let target = normalize_new_file_target(path, target);
            let to = ws.resolve_for_write(&target)?;
            if to.exists() {
                anyhow::bail!("target already exists: {target}");
            }
            fs::write(&to, "# New DeskPilot script\n\n")?;
            state
                .open_docs
                .lock()
                .insert(target.clone(), "# New DeskPilot script\n\n".to_string());
            state
                .saved_docs
                .lock()
                .insert(target.clone(), "# New DeskPilot script\n\n".to_string());
            show_document(
                state,
                ui,
                &target,
                "# New DeskPilot script\n\n",
                format!("Created {target}"),
            );
        }
        "new-folder" => {
            let target = normalize_target_path(path, target);
            let to = ws.resolve_for_write(&target)?;
            fs::create_dir_all(&to)?;
            state.expanded_dirs.lock().insert(target.clone());
            ui.set_status_text(format!("Created {target}").into());
        }
        "rename" => {
            let target = normalize_target_path(path, target);
            let from = ws.resolve_existing(path)?;
            let to = ws.resolve_for_write(&target)?;
            fs::rename(from, to)?;
            remap_open_paths(state, ui, path, &target);
            ui.set_status_text(format!("Renamed {path}").into());
        }
        "duplicate" => {
            let target = normalize_target_path(path, target);
            let from = ws.resolve_existing(path)?;
            let to = ws.resolve_for_write(&target)?;
            copy_path(&from, &to)?;
            ui.set_status_text(format!("Duplicated {target}").into());
        }
        "cut" => {
            *state.file_clipboard.lock() = Some(FileClipboard {
                path: path.to_string(),
                cut: true,
            });
            ui.set_status_text(format!("Cut {path}").into());
        }
        "copy" => {
            *state.file_clipboard.lock() = Some(FileClipboard {
                path: path.to_string(),
                cut: false,
            });
            ui.set_status_text(format!("Copied {path}").into());
        }
        "paste" => {
            let Some(clip) = state.file_clipboard.lock().clone() else {
                ui.set_status_text("Clipboard is empty".into());
                return Ok(());
            };
            let dest_dir = destination_dir_for_paste(&ws, path)?;
            let source = ws.resolve_existing(&clip.path)?;
            let name = Path::new(&clip.path)
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("item");
            let mut target = join_rel(&dest_dir, name);
            if !clip.cut {
                target = unique_copy_target(&ws, &target)?;
            }
            let to = ws.resolve_for_write(&target)?;
            if clip.cut {
                fs::rename(&source, &to)?;
                remap_open_paths(state, ui, &clip.path, &target);
                *state.file_clipboard.lock() = None;
                ui.set_status_text(format!("Moved {target}").into());
            } else {
                copy_path(&source, &to)?;
                ui.set_status_text(format!("Pasted {target}").into());
            }
        }
        "delete" => {
            let file = ws.resolve_existing(path)?;
            if file.is_dir() {
                fs::remove_dir_all(file)?;
                remove_open_paths_under(state, ui, path)?;
            } else {
                fs::remove_file(file)?;
                close_tab(state, ui, path)?;
            }
            ui.set_status_text(format!("Deleted {path}").into());
        }
        "open-system" => {
            let file = ws.resolve_existing(path)?;
            open_in_file_manager(&file)?;
            ui.set_status_text(format!("Opened {path}").into());
        }
        _ => {}
    }
    refresh_workspace_views(ui, state)?;
    Ok(())
}

fn normalize_new_file_target(source: &str, target: &str) -> String {
    let mut target = normalize_target_path(source, target);
    if Path::new(&target).extension().is_none() {
        target.push_str(".star");
    }
    target
}

fn destination_dir_for_paste(workspace: &Workspace, path: &str) -> Result<String> {
    let full = workspace.resolve_existing(path)?;
    if full.is_dir() {
        Ok(path.replace('\\', "/"))
    } else {
        Ok(Path::new(path)
            .parent()
            .and_then(|p| p.to_str())
            .unwrap_or("scripts")
            .replace('\\', "/"))
    }
}

fn join_rel(dir: &str, name: &str) -> String {
    if dir.is_empty() {
        name.replace('\\', "/")
    } else {
        format!("{}/{}", dir.trim_end_matches('/'), name).replace('\\', "/")
    }
}

fn unique_copy_target(workspace: &Workspace, target: &str) -> Result<String> {
    let target_path = Path::new(target);
    let parent = target_path
        .parent()
        .and_then(|p| p.to_str())
        .unwrap_or("scripts");
    let stem = target_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("item");
    let ext = target_path.extension().and_then(|s| s.to_str());

    let candidate = if let Some(ext) = ext {
        format!("{parent}/{stem}_copy.{ext}")
    } else {
        format!("{parent}/{stem}_copy")
    }
    .replace('\\', "/");
    if !workspace.resolve_for_write(&candidate)?.exists() {
        return Ok(candidate);
    }

    for i in 2..1000 {
        let candidate = if let Some(ext) = ext {
            format!("{parent}/{stem}_copy_{i}.{ext}")
        } else {
            format!("{parent}/{stem}_copy_{i}")
        }
        .replace('\\', "/");
        if !workspace.resolve_for_write(&candidate)?.exists() {
            return Ok(candidate);
        }
    }
    anyhow::bail!("could not create unique copy target for {target}");
}

fn copy_path(from: &Path, to: &Path) -> Result<()> {
    if to.exists() {
        anyhow::bail!("target already exists: {}", to.display());
    }
    if from.is_dir() {
        copy_dir_all(from, to)
    } else {
        if let Some(parent) = to.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::copy(from, to)?;
        Ok(())
    }
}

fn copy_dir_all(from: &Path, to: &Path) -> Result<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let src = entry.path();
        let dst = to.join(entry.file_name());
        if src.is_dir() {
            copy_dir_all(&src, &dst)?;
        } else {
            fs::copy(&src, &dst)?;
        }
    }
    Ok(())
}

fn remap_open_paths(state: &AppState, ui: &AppWindow, from: &str, to: &str) {
    remap_map_keys(&mut state.open_docs.lock(), from, to);
    remap_map_keys(&mut state.saved_docs.lock(), from, to);
    remap_map_keys(&mut state.analysis_cache.lock(), from, to);

    {
        let mut tabs = state.open_tabs.lock();
        for tab in tabs.iter_mut() {
            if let Some(next) = remap_path(tab, from, to) {
                *tab = next;
            }
        }
    }

    if let Some(next) = remap_path(ui.get_script_path().as_str(), from, to) {
        ui.set_script_path(next.into());
    }
    set_open_tabs(ui, state);
}

fn remap_map_keys<T>(map: &mut HashMap<String, T>, from: &str, to: &str) {
    let keys: Vec<String> = map.keys().cloned().collect();
    for key in keys {
        if let Some(next) = remap_path(&key, from, to) {
            if let Some(value) = map.remove(&key) {
                map.insert(next, value);
            }
        }
    }
}

fn remap_path(path: &str, from: &str, to: &str) -> Option<String> {
    if path == from {
        Some(to.to_string())
    } else {
        let prefix = format!("{}/", from.trim_end_matches('/'));
        path.strip_prefix(&prefix)
            .map(|rest| format!("{}/{}", to.trim_end_matches('/'), rest))
    }
}

fn remove_open_paths_under(state: &AppState, ui: &AppWindow, path: &str) -> Result<()> {
    let removed_current = path_is_under(ui.get_script_path().as_str(), path);
    state
        .open_docs
        .lock()
        .retain(|key, _| !path_is_under(key, path));
    state
        .saved_docs
        .lock()
        .retain(|key, _| !path_is_under(key, path));
    state
        .analysis_cache
        .lock()
        .retain(|key, _| !path_is_under(key, path));
    state
        .open_tabs
        .lock()
        .retain(|tab| !path_is_under(tab, path));
    set_open_tabs(ui, state);

    if removed_current {
        let next = state.open_tabs.lock().first().cloned().or_else(|| {
            state
                .workspace
                .lock()
                .list_scripts()
                .ok()
                .and_then(|scripts| scripts.into_iter().next())
        });
        if let Some(next) = next {
            let text = state.workspace.lock().read_script(&next)?;
            state.open_docs.lock().insert(next.clone(), text.clone());
            state.saved_docs.lock().insert(next.clone(), text.clone());
            show_document(state, ui, &next, &text, format!("Loaded {next}"));
        } else {
            ui.set_script_path("".into());
            ui.set_script_text("".into());
            ui.set_script_dirty(false);
            refresh_analysis_for_path(state, ui, "", "");
        }
    }
    Ok(())
}

fn path_is_under(path: &str, root: &str) -> bool {
    path == root
        || path
            .strip_prefix(root.trim_end_matches('/'))
            .map(|rest| rest.starts_with('/'))
            .unwrap_or(false)
}

fn open_in_file_manager(path: &Path) -> Result<()> {
    #[cfg(target_os = "windows")]
    {
        if path.is_dir() {
            Command::new("explorer").arg(path).spawn()?;
        } else {
            Command::new("explorer")
                .arg(format!("/select,{}", path.to_string_lossy()))
                .spawn()?;
        }
    }

    #[cfg(target_os = "macos")]
    {
        if path.is_dir() {
            Command::new("open").arg(path).spawn()?;
        } else {
            Command::new("open").args(["-R"]).arg(path).spawn()?;
        }
    }

    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        let target = if path.is_dir() {
            path
        } else {
            path.parent().unwrap_or(path)
        };
        Command::new("xdg-open").arg(target).spawn()?;
    }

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
                    ui.set_status_text(text.clone().into());
                    let current = ui.get_diagnostics_text().to_string();
                    let next = if current.is_empty() {
                        text
                    } else {
                        format!("{current}\n{text}")
                    };
                    ui.set_diagnostics_text(limit_lines(&next, 120).into());
                }
            });
        }
    });
}

fn start_configured_hotkeys(ui: &AppWindow, state: &AppState, tx: mpsc::Sender<HotkeyAction>) {
    let bindings = vec![
        HotkeyBinding {
            action: HotkeyAction::Run,
            shortcut: ui.get_shortcut_run().to_string(),
        },
        HotkeyBinding {
            action: HotkeyAction::Stop,
            shortcut: ui.get_shortcut_stop().to_string(),
        },
        HotkeyBinding {
            action: HotkeyAction::ToggleRecording,
            shortcut: ui.get_shortcut_record().to_string(),
        },
    ];

    match state.platform.hotkeys.start_hotkeys(bindings, tx) {
        Ok(registration) => {
            *state.hotkey_registration.lock() = Some(registration);
        }
        Err(e) => {
            ui.set_status_text(format!("Hotkeys unavailable: {e:#}").into());
        }
    }
}

fn wire_hotkey_pump(ui: &AppWindow, rx: mpsc::Receiver<HotkeyAction>) {
    let weak = ui.as_weak();
    thread::spawn(move || {
        while let Ok(action) = rx.recv() {
            let weak = weak.clone();
            let _ = slint::invoke_from_event_loop(move || {
                if let Some(ui) = weak.upgrade() {
                    match action {
                        HotkeyAction::Run => ui.invoke_shortcut_action("run".into()),
                        HotkeyAction::Stop => ui.invoke_shortcut_action("stop".into()),
                        HotkeyAction::ToggleRecording => {
                            ui.invoke_shortcut_action("record-toggle".into())
                        }
                    }
                }
            });
        }
    });
}

fn limit_lines(text: &str, max_lines: usize) -> String {
    let lines: Vec<&str> = text.lines().collect();
    if lines.len() <= max_lines {
        return text.to_string();
    }
    lines[lines.len() - max_lines..].join("\n")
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
