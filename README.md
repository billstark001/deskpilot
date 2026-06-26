# DeskPilot

DeskPilot is a desktop automation tool built in Rust. It runs small Starlark scripts that can press keys, move or click the mouse, capture the screen, and use constrained image matching helpers.

Current version: `0.1.0`

## Scope

DeskPilot keeps a cross-platform architecture, but the first product-ready target is Windows:

- `deskpilot`: Slint desktop app.
- `deskpilot-core`: workspace, script runtime, recorder, adapters, and vision abstractions.
- `deskpilot-windows`: Windows input, capture, and recording adapter.
- `deskpilot-mac`: macOS adapter scaffold retained for future Accessibility, CGEvent, ScreenCaptureKit, and event tap implementation.

Windows is the only supported runtime target for `0.1.0`. macOS is kept compiling as an adapter scaffold so the platform boundary does not disappear.

## Safety Notes

Desktop automation can affect the active user session. Test scripts in a non-critical workspace first, keep a way to stop the script, and avoid using DeskPilot against security-sensitive, anti-cheat, or sandboxed applications. Input injection can also be limited by OS permissions, integrity levels, remote sessions, foreground-window restrictions, and security prompts.

## Requirements

- Windows 10 or newer for supported runtime use.
- Rust stable toolchain.
- Optional: OpenCV, only if building with `--features opencv-backend`.

The default build uses a pure Rust image matching fallback and does not require OpenCV.

## Build and Run

```powershell
cargo run -p deskpilot
```

With OpenCV support:

```powershell
cargo run -p deskpilot --features opencv-backend
```

The default workspace is:

```text
%LOCALAPPDATA%\DeskPilot
```

## Workspace Layout

```text
DeskPilot/
  scripts/
    main.star
    lib/helpers.star
  assets/
    button.png
  recordings/
```

Scripts may use `load()`, but load paths are restricted to files inside the workspace.

## Script API

```python
log("hello")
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

## Testing

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

CI runs the full quality gate on Windows and a compile/test compatibility gate on macOS.

## Release

Tag a version to build a Windows release artifact:

```powershell
git tag v0.1.0
git push origin v0.1.0
```

The release workflow builds `deskpilot.exe`, packages it with this README and license files when present, and uploads a zip artifact to the GitHub release.
