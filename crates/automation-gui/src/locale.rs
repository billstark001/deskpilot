use anyhow::Result;
use serde::Deserialize;
use slint::{ModelRc, SharedString, VecModel};

use crate::{AppWindow, UiStrings};

#[derive(Debug, Deserialize)]
struct LocaleFile {
    nav_editor: String,
    nav_workspace: String,
    nav_settings: String,
    nav_about: String,
    save: String,
    run: String,
    stop: String,
    check: String,
    record: String,
    end_record: String,
    refresh: String,
    files: String,
    load: String,
    diagnostics: String,
    workspace_settings: String,
    workspace_path: String,
    default_workspace: String,
    open: String,
    known_scripts: String,
    settings: String,
    language: String,
    theme: String,
    light: String,
    dark: String,
    run_script: String,
    stop_script: String,
    record_script: String,
    open_settings: String,
    word_wrap: String,
    about_title: String,
    about_body: String,
    about_safety: String,
    rename: String,
    duplicate: String,
    new_file: String,
    new_folder: String,
    cut: String,
    copy: String,
    paste: String,
    delete_file: String,
    open_system: String,
    collapse: String,
    expand: String,
    target_path: String,
    apply: String,
    cancel: String,
}

pub fn apply_locale(ui: &AppWindow, code: &str) -> Result<()> {
    let locale = load_locale(code)?;
    let tr = UiStrings {
        nav_editor: locale.nav_editor.into(),
        nav_workspace: locale.nav_workspace.into(),
        nav_settings: locale.nav_settings.into(),
        nav_about: locale.nav_about.into(),
        save: locale.save.into(),
        run: locale.run.into(),
        stop: locale.stop.into(),
        check: locale.check.into(),
        record: locale.record.into(),
        end_record: locale.end_record.into(),
        refresh: locale.refresh.into(),
        files: locale.files.into(),
        load: locale.load.into(),
        diagnostics: locale.diagnostics.into(),
        workspace_settings: locale.workspace_settings.into(),
        workspace_path: locale.workspace_path.into(),
        default_workspace: locale.default_workspace.into(),
        open: locale.open.into(),
        known_scripts: locale.known_scripts.into(),
        settings: locale.settings.into(),
        language: locale.language.into(),
        theme: locale.theme.into(),
        light: locale.light.into(),
        dark: locale.dark.into(),
        run_script: locale.run_script.into(),
        stop_script: locale.stop_script.into(),
        record_script: locale.record_script.into(),
        open_settings: locale.open_settings.into(),
        word_wrap: locale.word_wrap.into(),
        about_title: locale.about_title.into(),
        about_body: locale.about_body.into(),
        about_safety: locale.about_safety.into(),
        rename: locale.rename.into(),
        duplicate: locale.duplicate.into(),
        new_file: locale.new_file.into(),
        new_folder: locale.new_folder.into(),
        cut: locale.cut.into(),
        copy: locale.copy.into(),
        paste: locale.paste.into(),
        delete_file: locale.delete_file.into(),
        open_system: locale.open_system.into(),
        collapse: locale.collapse.into(),
        expand: locale.expand.into(),
        target_path: locale.target_path.into(),
        apply: locale.apply.into(),
        cancel: locale.cancel.into(),
    };
    let dark = ui.get_dark_theme();
    ui.set_tr(tr.clone());
    ui.set_language_options(ModelRc::new(VecModel::from(vec![
        SharedString::from("中文"),
        SharedString::from("English"),
    ])));
    ui.set_language_display(language_display_from_code(code).into());
    ui.set_theme_options(ModelRc::new(VecModel::from(vec![
        tr.light.clone(),
        tr.dark.clone(),
    ])));
    ui.set_theme_display(if dark { tr.dark } else { tr.light });
    Ok(())
}

pub fn language_code_from_display(display: &str) -> &'static str {
    match display {
        "English" => "en",
        _ => "zh",
    }
}

pub fn set_theme_options(ui: &AppWindow) {
    let tr = ui.get_tr();
    ui.set_theme_options(ModelRc::new(VecModel::from(vec![
        tr.light.clone(),
        tr.dark.clone(),
    ])));
    ui.set_theme_display(tr.light);
}

fn load_locale(code: &str) -> Result<LocaleFile> {
    let raw = match code {
        "en" => include_str!("../i18n/en.json"),
        _ => include_str!("../i18n/zh.json"),
    };
    Ok(serde_json::from_str(raw)?)
}

fn language_display_from_code(code: &str) -> &'static str {
    match code {
        "en" => "English",
        _ => "中文",
    }
}
