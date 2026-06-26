# Architecture

```text
automation-gui (Slint)
  └─ automation-core
       ├─ Workspace: scripts/assets/recordings under one root
       ├─ StarlarkRunner: parse/evaluate `.star`, resolve `load()` inside workspace
       ├─ AutomationEngine: cancellation, action methods, capture/CV bridge, last-match state
       ├─ VisionAdapter: pixel / region average / template match only
       ├─ InputAdapter: key/mouse injection
       ├─ CaptureAdapter: screen capture
       └─ RecorderAdapter: emits RecordedEvent -> ScriptRecorder writes `.star`

platform crates
  ├─ automation-windows: SendInput + GDI capture + polling recorder
  └─ automation-mac: trait implementation stubs with explicit TODO errors
```

## Why CV is not exposed directly

Scripts can call only these host functions:

- `pixel_matches(x, y, r, g, b, tolerance)`
- `region_avg_matches(x, y, w, h, r, g, b, tolerance)`
- `template_match(path, x, y, w, h, threshold)`
- `move_to_last_match_center()`

The OpenCV implementation is hidden behind `VisionAdapter`, so later you can replace it with a C++ plugin, a pure Rust backend, or a GPU backend without changing the Starlark surface.

## Windows adapter status

Implemented:

- Key down/up and mouse events through `SendInput`.
- Screen capture through GDI `BitBlt` + `GetDIBits`.
- Recording through `GetAsyncKeyState` + cursor polling.

Known limitations:

- Polling recorder does not capture exact key hold durations.
- Absolute mouse coordinates are mapped to the primary screen in input injection, while capture uses the virtual screen.
- DPI scaling and per-monitor coordinate normalization should be hardened before production use.
- Native low-level hooks would be better for recorder v2.

## macOS adapter status

Interfaces are implemented but methods return explicit errors. Suggested implementation path:

- Input: CoreGraphics `CGEventCreateKeyboardEvent`, `CGEventCreateMouseEvent`, `CGEventPost`.
- Permission: Accessibility trust prompt through `AXIsProcessTrustedWithOptions`.
- Capture: ScreenCaptureKit.
- Recording: CGEvent tap, with permission handling and filtering self-generated events.
