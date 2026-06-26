# Architecture

DeskPilot 0.1.0 keeps a cross-platform architecture while making Windows the only supported runtime target for the first release. The crate names describe the product surface, while the existing directory names remain stable to avoid unnecessary repository churn.

```text
deskpilot (Slint app)
  └─ deskpilot-core
       ├─ Workspace: scripts/assets/recordings under one root
       ├─ StarlarkRunner: parse/evaluate `.star`, resolve `load()` inside workspace
       ├─ AutomationEngine: cancellation, action methods, capture/CV bridge, last-match state
       ├─ VisionAdapter: pixel / region average / template match only
       ├─ InputAdapter: key/mouse injection
       ├─ CaptureAdapter: screen capture
       └─ RecorderAdapter: emits RecordedEvent -> ScriptRecorder writes `.star`

platform crates
  ├─ deskpilot-windows: SendInput + GDI capture + polling recorder
  └─ deskpilot-mac: adapter scaffold for future macOS support
```

## Script Boundary

Scripts can call only host functions registered by `StarlarkRunner`. They cannot access arbitrary Rust APIs, the filesystem outside the workspace, or arbitrary OpenCV APIs.

The image-matching surface is intentionally small:

- `pixel_matches(x, y, r, g, b, tolerance)`
- `region_avg_matches(x, y, w, h, r, g, b, tolerance)`
- `template_match(path, x, y, w, h, threshold)`
- `move_to_last_match_center()`

The OpenCV implementation is optional and hidden behind `VisionAdapter`, so the default pure Rust backend remains testable in CI.

## Windows Adapter

Implemented:

- Key down/up and mouse events through `SendInput`.
- Screen capture through GDI `BitBlt` + `GetDIBits`.
- Recording through `GetAsyncKeyState` + cursor polling.

Known limitations:

- Polling recorder does not capture exact key hold durations.
- Absolute mouse coordinates are mapped to the primary screen for input injection, while capture uses the virtual screen.
- DPI scaling and per-monitor coordinate normalization need further hardening.
- Native low-level hooks would be better for recorder v2.

## macOS Adapter

The macOS crate is intentionally retained but not product-ready in `0.1.0`.

Implementation path:

- Input: CoreGraphics `CGEventCreateKeyboardEvent`, `CGEventCreateMouseEvent`, `CGEventPost`.
- Permission: Accessibility trust prompt through `AXIsProcessTrustedWithOptions`.
- Capture: ScreenCaptureKit.
- Recording: CGEvent tap, with permission handling and filtering self-generated events.

## Test Strategy

CI exercises deterministic logic:

- workspace creation and path containment;
- Starlark loading and host API dispatch with noop adapters;
- image frame, basic vision, and type parsing behavior;
- formatting, clippy, tests, and Windows release build.

Desktop input injection and live screen capture are kept out of unit tests because they depend on the active session and OS security context.
