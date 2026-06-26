# Rust Desktop Automation Prototype

这是一个按四层划分的 Rust 原型：

- `automation-core`: 工作区、Starlark 脚本运行时、动作/CV/录制抽象、受限视觉 API。
- `automation-gui`: Slint GUI，负责打开工作区、编辑/运行/停止/录制脚本。
- `automation-windows`: Windows adapter 初版，包含 SendInput、GDI 截图、轮询式输入录制。
- `automation-mac`: macOS adapter 接口占位；结构已固定，后续补 CGEvent/ScreenCaptureKit/Accessibility 权限即可。

## 重要说明

1. 这是架构原型，不是生产级自动化工具。Windows 部分比 macOS 完整，但仍建议先在非关键环境测试。
2. OpenCV 通过 `automation-core` 的 `opencv-backend` feature 接入；Starlark 脚本只暴露受限函数，不暴露任意 OpenCV API。
3. Windows 输入注入会受到系统完整性等级、前台窗口、管理员权限、UAC、游戏/反作弊/沙箱软件限制。
4. macOS 需要后续实现 Accessibility 与 Screen Recording 权限流程。

## 构建

### Windows 推荐

先安装 OpenCV，并设置能被 `opencv` crate 找到的环境变量，例如使用 vcpkg 或系统 OpenCV 安装。

```powershell
cargo run -p automation-gui --features opencv-backend
```

如果暂时没有 OpenCV，可以先用纯 Rust fallback 跑 GUI 与脚本基础能力：

```powershell
cargo run -p automation-gui
```

### macOS / Linux

macOS adapter 当前是接口占位；非 Windows 平台 GUI 会使用 core 内置的 noop platform，便于编辑脚本与验证 Starlark。

```bash
cargo run -p automation-gui
```

## 脚本工作区

默认工作区：

- Windows: `%LOCALAPPDATA%/rust-auto-workspace`
- macOS: `~/Library/Application Support/rust-auto-workspace`
- Linux: `$XDG_DATA_HOME/rust-auto-workspace` 或 `~/.local/share/rust-auto-workspace`

结构：

```text
workspace/
  scripts/
    main.star
    lib/helpers.star
  assets/
    button.png
  recordings/
```

脚本允许使用 Starlark `load()`，但只能加载工作区内的文件。

## Starlark API 初版

```python
log("hello")
wait_ms(200)
press("A", 50)
key_down("CTRL")
key_up("CTRL")
move_abs(500, 500)
move_rel(20, -10)
click("left")

# 当前屏幕截图上的受限 CV 操作
pixel_matches(100, 200, 255, 0, 0, 12)
region_avg_matches(10, 10, 80, 40, 32, 32, 32, 8)

# 在 region 内找模板；x/y/w/h 为 0 时表示全屏
template_match("assets/button.png", 0, 0, 0, 0, 0.92)
move_to_last_match_center()
```

## 录制

GUI 中填写脚本名，例如 `recordings/demo.star`，点击 `Start Rec` 后会记录键盘按下、鼠标移动和点击事件，点击 `Stop Rec` 结束并写入 Starlark 脚本。

Windows 初版使用轮询式 recorder，记录精度与事件语义不等同于低层 hook。后续可替换为 WH_KEYBOARD_LL / WH_MOUSE_LL。
