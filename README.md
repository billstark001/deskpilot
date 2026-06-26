# DeskPilot

DeskPilot is a Rust desktop automation tool for running small Starlark scripts against the active desktop session. It can synthesize keyboard and mouse input, capture the screen, run constrained image checks, and record user input into new script files.

Current version: `0.1.0`

## Status

DeskPilot is an early desktop application with a stable crate boundary and a Windows-first runtime target.

- `deskpilot` is the Slint desktop application.
- `deskpilot-core` contains the workspace model, script runtime, recorder, event types, adapter traits, and vision abstractions.
- `deskpilot-windows` implements Windows input, capture, recording, and global hotkey adapters.
- `deskpilot-mac` is a compiling platform scaffold for future macOS Accessibility, CGEvent, ScreenCaptureKit, event tap, and hotkey work.

Windows is the supported runtime target for this release. macOS is kept in the workspace so the platform boundary remains explicit.

## Safety

DeskPilot automation affects the active user session. Treat scripts like executable code:

- Test scripts in a non-critical workspace first.
- Keep a stop hotkey available before running a new script.
- Avoid using automation against security-sensitive, anti-cheat, or sandboxed applications.
- Be aware that operating systems can block input injection or capture in elevated windows, remote sessions, secure desktops, permission prompts, and protected apps.

## Requirements

- Rust stable toolchain.
- Windows 10 or newer for supported runtime use.
- Optional: OpenCV, only when building with `--features opencv-backend`.

The default build uses a simple pure-Rust image matching backend and does not require OpenCV.

## Build And Run

```powershell
cargo run -p deskpilot
```

With OpenCV support:

```powershell
cargo run -p deskpilot --features opencv-backend
```

Quality checks:

```powershell
cargo fmt --all -- --check
cargo check --workspace
cargo test --workspace
```

Optional stricter lint pass:

```powershell
cargo clippy --workspace --all-targets -- -D warnings
```

## Workspace

The default workspace is created under:

```text
%LOCALAPPDATA%\DeskPilot
```

Workspace layout:

```text
DeskPilot/
  scripts/
    main.star
    lib/
      helpers.star
    recordings/
      recording_2026-06-26T20-30-45.star
  assets/
    button.png
  recordings/
```

The `scripts/` tree is shown in the editor sidebar. Empty folders are supported. Script loads are restricted to paths inside the workspace.

## Desktop App

The app has four top-level pages:

- Editor: script tree, open tabs, code editor, diagnostics, run log, and file actions.
- Workspace: workspace path and discovered script list.
- Settings: language, theme, hotkeys, and editor options.
- About: version and safety summary.

The editor supports:

- Multiple open script tabs.
- Dirty state markers on modified tabs.
- Save, run, stop, highlight/check, record, stop recording, and refresh actions.
- Starlark syntax highlighting with line numbers.
- Right-click file tree operations.

## File Tree Operations

Right-click a file or folder in the editor sidebar to access file actions.

Supported operations:

- Open: opens a script in DeskPilot or expands/collapses a folder.
- New File: creates a new `.star` file below the selected folder.
- New Folder: creates a folder below the selected folder.
- Rename: moves the selected file or folder to a new target path.
- Duplicate: copies the selected file or folder to a new target path.
- Cut / Copy / Paste: stores a workspace-local file operation and pastes into a selected folder.
- Delete: removes the selected file or folder.
- Open in Explorer/Finder: reveals the selected item in the system file manager.

Operations are resolved through the workspace path guard, so parent-directory escapes are rejected.

## Recording

Recording never overwrites the current script. Starting a recording creates a new generated script path under:

```text
scripts/recordings/
```

Generated file names use a file-system-safe ISO-like timestamp:

```text
scripts/recordings/recording_YYYY-MM-DDTHH-MM-SS.star
```

When recording stops, DeskPilot refreshes the file tree and opens the newly generated script.

## Hotkeys

Global hotkey registration lives in the platform adapter crates, not the GUI crate. The GUI owns user-facing configuration and passes configured bindings to the active platform adapter.

Default bindings:

```text
Ctrl+R          Run current script
Ctrl+.          Stop running script
Ctrl+Shift+R    Start/stop recording
Ctrl+,          Open settings page while the app is focused
```

Only the run, stop, and recording bindings are global platform hotkeys. The settings shortcut is an in-app shortcut.

## Script API

Scripts are written in Starlark. Example:

```python
load("scripts/lib/helpers.star", "tap_key")

log("running example script")
tap_key("A")
wait_ms(150)
move_rel(25, 0)
click("left")
```

Available helpers:

```python
log("message")
wait_ms(200)

press("A", 50)
key_down("CTRL")
key_up("CTRL")

move_abs(500, 500)
move_rel(20, -10)
click("left")

pixel_matches(100, 200, 255, 0, 0, 12)
region_avg_matches(10, 10, 80, 40, 32, 32, 32, 8)
template_match("assets/button.png", 0, 0, 0, 0, 0.92)
move_to_last_match_center()

workspace_path("assets/button.png")
abort_requested()
```

Vision helpers use workspace-local paths and bounded capture regions. The simple backend is intended for lightweight checks; use the OpenCV backend for stronger template matching.

## Architecture Notes

The core crate defines adapter traits instead of depending on platform APIs directly:

- `InputAdapter`
- `CaptureAdapter`
- `RecorderAdapter`
- `HotkeyAdapter`
- `VisionAdapter`

Platform crates implement these traits and return a `PlatformBundle`. The GUI works with the bundle and does not call Win32, macOS, or other platform APIs directly.

The script runtime is intentionally workspace-scoped. `load()` and file helpers resolve through workspace guards to prevent accidental access outside the configured workspace.

## Development Notes

Useful commands:

```powershell
cargo fmt
cargo check --workspace
cargo test --workspace
cargo run -p deskpilot
```

The GUI uses Slint. Layouts should prefer `VerticalLayout`, `HorizontalLayout`, and explicit min/max/stretch constraints over ad-hoc `x`/`y` placement. Padding belongs on layout elements, not plain rectangles.

## Release

Tag a version to build a Windows release artifact:

```powershell
git tag v0.1.0
git push origin v0.1.0
```

The release workflow builds `deskpilot.exe`, packages it with this README and license files when present, and uploads a zip artifact to the GitHub release.
