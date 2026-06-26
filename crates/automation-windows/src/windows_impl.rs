use anyhow::{Context, Result};
use deskpilot_core::{
    CaptureAdapter, HotkeyAction, HotkeyAdapter, HotkeyBinding, HotkeyRegistration, ImageFrame,
    InputAdapter, KeyCode, MouseButton, PlatformBundle, RecordedEvent, RecordedEventKind,
    RecorderAdapter, RecordingSession, Rect,
};
use std::collections::HashSet;
use std::mem::{size_of, zeroed};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{LPARAM, POINT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, GetDC, GetDIBits,
    ReleaseDC, SelectObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, CAPTUREBLT, DIB_RGB_COLORS,
    HBITMAP, HGDIOBJ, SRCCOPY,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, RegisterHotKey, SendInput, UnregisterHotKey, HOT_KEY_MODIFIERS, INPUT,
    INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBDINPUT, KEYBD_EVENT_FLAGS, KEYEVENTF_KEYUP, MOD_ALT,
    MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, MOD_WIN, MOUSEEVENTF_ABSOLUTE, MOUSEEVENTF_LEFTDOWN,
    MOUSEEVENTF_LEFTUP, MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP, MOUSEEVENTF_MOVE,
    MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP, MOUSEINPUT, VIRTUAL_KEY, VK_BACK, VK_CONTROL,
    VK_DELETE, VK_DOWN, VK_ESCAPE, VK_F1, VK_LBUTTON, VK_LEFT, VK_LWIN, VK_MBUTTON, VK_MENU,
    VK_RBUTTON, VK_RETURN, VK_RIGHT, VK_SHIFT, VK_SPACE, VK_TAB, VK_UP,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetCursorPos, GetMessageW, GetSystemMetrics, PostThreadMessageW, MSG, SM_CXSCREEN,
    SM_CXVIRTUALSCREEN, SM_CYSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN,
    WM_HOTKEY, WM_QUIT,
};

#[derive(Debug, Clone, Default)]
pub struct WindowsPlatform;

impl WindowsPlatform {
    pub fn new() -> Result<Self> {
        Ok(Self)
    }

    pub fn bundle() -> Result<PlatformBundle> {
        let p = Arc::new(Self::new()?);
        Ok(PlatformBundle {
            input: p.clone(),
            capture: p.clone(),
            recorder: p.clone(),
            hotkeys: p,
        })
    }
}

impl InputAdapter for WindowsPlatform {
    fn key_down(&self, key: KeyCode) -> Result<()> {
        send_key(key, false)
    }

    fn key_up(&self, key: KeyCode) -> Result<()> {
        send_key(key, true)
    }

    fn mouse_move_abs(&self, x: i32, y: i32) -> Result<()> {
        let screen_w = unsafe { GetSystemMetrics(SM_CXSCREEN) }.max(1);
        let screen_h = unsafe { GetSystemMetrics(SM_CYSCREEN) }.max(1);
        let nx = (x * 65535 / screen_w).clamp(0, 65535);
        let ny = (y * 65535 / screen_h).clamp(0, 65535);
        send_mouse(nx, ny, 0, MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE)
    }

    fn mouse_move_rel(&self, dx: i32, dy: i32) -> Result<()> {
        send_mouse(dx, dy, 0, MOUSEEVENTF_MOVE)
    }

    fn mouse_down(&self, button: MouseButton) -> Result<()> {
        let flags = match button {
            MouseButton::Left => MOUSEEVENTF_LEFTDOWN,
            MouseButton::Right => MOUSEEVENTF_RIGHTDOWN,
            MouseButton::Middle => MOUSEEVENTF_MIDDLEDOWN,
        };
        send_mouse(0, 0, 0, flags)
    }

    fn mouse_up(&self, button: MouseButton) -> Result<()> {
        let flags = match button {
            MouseButton::Left => MOUSEEVENTF_LEFTUP,
            MouseButton::Right => MOUSEEVENTF_RIGHTUP,
            MouseButton::Middle => MOUSEEVENTF_MIDDLEUP,
        };
        send_mouse(0, 0, 0, flags)
    }
}

impl CaptureAdapter for WindowsPlatform {
    fn capture(&self, region: Option<Rect>) -> Result<ImageFrame> {
        capture_gdi(region)
    }
}

impl RecorderAdapter for WindowsPlatform {
    fn start_recording(
        &self,
        tx: mpsc::Sender<RecordedEvent>,
    ) -> Result<Box<dyn RecordingSession>> {
        let stop = Arc::new(AtomicBool::new(false));
        let thread_stop = stop.clone();
        let join = thread::spawn(move || recorder_loop(tx, thread_stop));
        Ok(Box::new(WindowsRecordingSession {
            stop,
            join: Some(join),
        }))
    }
}

impl HotkeyAdapter for WindowsPlatform {
    fn start_hotkeys(
        &self,
        bindings: Vec<HotkeyBinding>,
        tx: mpsc::Sender<HotkeyAction>,
    ) -> Result<Box<dyn HotkeyRegistration>> {
        let (thread_tx, thread_rx) = mpsc::channel();
        let join = thread::spawn(move || hotkey_loop(bindings, tx, thread_tx));
        let thread_id = thread_rx
            .recv()
            .context("failed to start Windows hotkey thread")?;
        Ok(Box::new(WindowsHotkeyRegistration {
            thread_id,
            join: Some(join),
        }))
    }
}

struct WindowsHotkeyRegistration {
    thread_id: u32,
    join: Option<JoinHandle<()>>,
}

impl HotkeyRegistration for WindowsHotkeyRegistration {
    fn stop(&mut self) -> Result<()> {
        unsafe {
            let _ = PostThreadMessageW(self.thread_id, WM_QUIT, WPARAM(0), LPARAM(0));
        }
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
        Ok(())
    }
}

struct WindowsRecordingSession {
    stop: Arc<AtomicBool>,
    join: Option<JoinHandle<()>>,
}

impl RecordingSession for WindowsRecordingSession {
    fn stop(&mut self) -> Result<()> {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
        Ok(())
    }
}

fn send_key(key: KeyCode, up: bool) -> Result<()> {
    let vk =
        vk_from_key(&key).with_context(|| format!("unsupported key for Windows adapter: {key}"))?;
    let flags = if up {
        KEYEVENTF_KEYUP
    } else {
        KEYBD_EVENT_FLAGS(0)
    };
    let input = INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VIRTUAL_KEY(vk),
                wScan: 0,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: LPARAM(0).0 as usize,
            },
        },
    };
    let sent = unsafe { SendInput(&[input], size_of::<INPUT>() as i32) };
    if sent != 1 {
        anyhow::bail!("SendInput key failed; sent {sent}");
    }
    Ok(())
}

fn send_mouse(
    dx: i32,
    dy: i32,
    data: u32,
    flags: windows::Win32::UI::Input::KeyboardAndMouse::MOUSE_EVENT_FLAGS,
) -> Result<()> {
    let input = INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dx,
                dy,
                mouseData: data,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: LPARAM(0).0 as usize,
            },
        },
    };
    let sent = unsafe { SendInput(&[input], size_of::<INPUT>() as i32) };
    if sent != 1 {
        anyhow::bail!("SendInput mouse failed; sent {sent}");
    }
    Ok(())
}

fn vk_from_key(key: &KeyCode) -> Option<u16> {
    Some(match key {
        KeyCode::Char(ch) => {
            let c = ch.to_ascii_uppercase();
            if c.is_ascii_alphanumeric() {
                c as u16
            } else {
                return None;
            }
        }
        KeyCode::Shift => VK_SHIFT.0,
        KeyCode::Ctrl => VK_CONTROL.0,
        KeyCode::Alt => VK_MENU.0,
        KeyCode::Meta => VK_LWIN.0,
        KeyCode::Tab => VK_TAB.0,
        KeyCode::Escape => VK_ESCAPE.0,
        KeyCode::Enter => VK_RETURN.0,
        KeyCode::Space => VK_SPACE.0,
        KeyCode::Backspace => VK_BACK.0,
        KeyCode::Delete => VK_DELETE.0,
        KeyCode::ArrowUp => VK_UP.0,
        KeyCode::ArrowDown => VK_DOWN.0,
        KeyCode::ArrowLeft => VK_LEFT.0,
        KeyCode::ArrowRight => VK_RIGHT.0,
        KeyCode::F(n) => VK_F1.0 + (*n as u16) - 1,
    })
}

fn capture_gdi(region: Option<Rect>) -> Result<ImageFrame> {
    let vx = unsafe { GetSystemMetrics(SM_XVIRTUALSCREEN) };
    let vy = unsafe { GetSystemMetrics(SM_YVIRTUALSCREEN) };
    let vw = unsafe { GetSystemMetrics(SM_CXVIRTUALSCREEN) } as u32;
    let vh = unsafe { GetSystemMetrics(SM_CYVIRTUALSCREEN) } as u32;
    let rect = region.unwrap_or(Rect::new(vx, vy, vw, vh));
    if rect.width == 0 || rect.height == 0 {
        anyhow::bail!("capture region is empty");
    }

    unsafe {
        let screen_dc = GetDC(None);
        if screen_dc.0.is_null() {
            anyhow::bail!("GetDC failed");
        }
        let mem_dc = CreateCompatibleDC(Some(screen_dc));
        if mem_dc.0.is_null() {
            ReleaseDC(None, screen_dc);
            anyhow::bail!("CreateCompatibleDC failed");
        }
        let bitmap: HBITMAP =
            CreateCompatibleBitmap(screen_dc, rect.width as i32, rect.height as i32);
        if bitmap.0.is_null() {
            let _ = DeleteDC(mem_dc);
            ReleaseDC(None, screen_dc);
            anyhow::bail!("CreateCompatibleBitmap failed");
        }
        let old = SelectObject(mem_dc, HGDIOBJ(bitmap.0));
        let bitblt = BitBlt(
            mem_dc,
            0,
            0,
            rect.width as i32,
            rect.height as i32,
            Some(screen_dc),
            rect.x,
            rect.y,
            SRCCOPY | CAPTUREBLT,
        );
        if let Err(e) = bitblt {
            SelectObject(mem_dc, old);
            let _ = DeleteObject(HGDIOBJ(bitmap.0));
            let _ = DeleteDC(mem_dc);
            ReleaseDC(None, screen_dc);
            anyhow::bail!("BitBlt failed: {e}");
        }

        let mut bmi: BITMAPINFO = zeroed();
        bmi.bmiHeader = BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: rect.width as i32,
            biHeight: -(rect.height as i32),
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..zeroed()
        };
        let mut bgra = vec![0u8; rect.width as usize * rect.height as usize * 4];
        let got = GetDIBits(
            mem_dc,
            bitmap,
            0,
            rect.height,
            Some(bgra.as_mut_ptr() as *mut _),
            &mut bmi,
            DIB_RGB_COLORS,
        );

        SelectObject(mem_dc, old);
        let _ = DeleteObject(HGDIOBJ(bitmap.0));
        let _ = DeleteDC(mem_dc);
        ReleaseDC(None, screen_dc);

        if got == 0 {
            anyhow::bail!("GetDIBits failed");
        }

        // GDI gives BGRA. Convert to RGBA.
        for px in bgra.chunks_exact_mut(4) {
            px.swap(0, 2);
            px[3] = 255;
        }
        ImageFrame::new(rect.width, rect.height, bgra)
    }
}

fn recorder_loop(tx: mpsc::Sender<RecordedEvent>, stop: Arc<AtomicBool>) {
    let mut last_keys: HashSet<u16> = HashSet::new();
    let mut last_pos: Option<(i32, i32)> = None;
    let mut last_buttons = [false; 3];

    while !stop.load(Ordering::SeqCst) {
        let now = Instant::now();
        for vk in recordable_keys() {
            let down = unsafe { (GetAsyncKeyState(vk as i32) as u16 & 0x8000) != 0 };
            if down && !last_keys.contains(&vk) {
                if let Some(key) = key_from_vk(vk) {
                    let _ = tx.send(RecordedEvent {
                        at: now,
                        kind: RecordedEventKind::KeyPress { key },
                    });
                }
                last_keys.insert(vk);
            } else if !down {
                last_keys.remove(&vk);
            }
        }

        let mut point = POINT::default();
        if unsafe { GetCursorPos(&mut point).is_ok() } {
            let pos = (point.x, point.y);
            if last_pos.map(|p| distance2(p, pos) >= 25).unwrap_or(true) {
                let _ = tx.send(RecordedEvent {
                    at: now,
                    kind: RecordedEventKind::MouseMoveAbs { x: pos.0, y: pos.1 },
                });
                last_pos = Some(pos);
            }
        }

        let button_vks = [VK_LBUTTON.0, VK_RBUTTON.0, VK_MBUTTON.0];
        let buttons = [MouseButton::Left, MouseButton::Right, MouseButton::Middle];
        for i in 0..3 {
            let down = unsafe { (GetAsyncKeyState(button_vks[i] as i32) as u16 & 0x8000) != 0 };
            if !down && last_buttons[i] {
                let _ = tx.send(RecordedEvent {
                    at: now,
                    kind: RecordedEventKind::MouseClick { button: buttons[i] },
                });
            }
            last_buttons[i] = down;
        }

        thread::sleep(Duration::from_millis(16));
    }
}

fn distance2(a: (i32, i32), b: (i32, i32)) -> i32 {
    let dx = a.0 - b.0;
    let dy = a.1 - b.1;
    dx * dx + dy * dy
}

fn recordable_keys() -> Vec<u16> {
    let mut out = Vec::new();
    out.extend(b'0' as u16..=b'9' as u16);
    out.extend(b'A' as u16..=b'Z' as u16);
    out.extend([
        VK_TAB.0,
        VK_ESCAPE.0,
        VK_RETURN.0,
        VK_SPACE.0,
        VK_BACK.0,
        VK_DELETE.0,
        VK_UP.0,
        VK_DOWN.0,
        VK_LEFT.0,
        VK_RIGHT.0,
    ]);
    for n in 0..24 {
        out.push(VK_F1.0 + n);
    }
    out
}

fn key_from_vk(vk: u16) -> Option<KeyCode> {
    if (b'0' as u16..=b'9' as u16).contains(&vk) || (b'A' as u16..=b'Z' as u16).contains(&vk) {
        return Some(KeyCode::Char(char::from_u32(vk as u32)?));
    }
    Some(match vk {
        v if v == VK_TAB.0 => KeyCode::Tab,
        v if v == VK_ESCAPE.0 => KeyCode::Escape,
        v if v == VK_RETURN.0 => KeyCode::Enter,
        v if v == VK_SPACE.0 => KeyCode::Space,
        v if v == VK_BACK.0 => KeyCode::Backspace,
        v if v == VK_DELETE.0 => KeyCode::Delete,
        v if v == VK_UP.0 => KeyCode::ArrowUp,
        v if v == VK_DOWN.0 => KeyCode::ArrowDown,
        v if v == VK_LEFT.0 => KeyCode::ArrowLeft,
        v if v == VK_RIGHT.0 => KeyCode::ArrowRight,
        v if (VK_F1.0..=VK_F1.0 + 23).contains(&v) => KeyCode::F((v - VK_F1.0 + 1) as u8),
        _ => return None,
    })
}

fn hotkey_loop(
    bindings: Vec<HotkeyBinding>,
    tx: mpsc::Sender<HotkeyAction>,
    ready_tx: mpsc::Sender<u32>,
) {
    let thread_id = unsafe { windows::Win32::System::Threading::GetCurrentThreadId() };
    let mut registered = Vec::new();

    for (index, binding) in bindings.into_iter().enumerate() {
        let Ok((mods, vk)) = parse_hotkey(&binding.shortcut) else {
            continue;
        };
        let id = 0x4400 + index as i32;
        let ok = unsafe { RegisterHotKey(None, id, mods | MOD_NOREPEAT, vk).is_ok() };
        if ok {
            registered.push((id, binding.action));
        }
    }

    let _ = ready_tx.send(thread_id);

    let mut msg = MSG::default();
    while unsafe { GetMessageW(&mut msg, None, 0, 0).into() } {
        if msg.message == WM_HOTKEY {
            if let Some((_, action)) = registered.iter().find(|(id, _)| *id == msg.wParam.0 as i32)
            {
                let _ = tx.send(*action);
            }
        }
    }

    for (id, _) in registered {
        unsafe {
            let _ = UnregisterHotKey(None, id);
        }
    }
}

fn parse_hotkey(shortcut: &str) -> Result<(HOT_KEY_MODIFIERS, u32)> {
    let mut mods = HOT_KEY_MODIFIERS(0);
    let mut key = None;

    for raw in shortcut.split('+') {
        let part = raw.trim().to_ascii_uppercase();
        match part.as_str() {
            "CTRL" | "CONTROL" => mods |= MOD_CONTROL,
            "SHIFT" => mods |= MOD_SHIFT,
            "ALT" => mods |= MOD_ALT,
            "WIN" | "META" | "CMD" | "COMMAND" => mods |= MOD_WIN,
            "." | "PERIOD" => key = Some(0xBE),
            "," | "COMMA" => key = Some(0xBC),
            _ if part.len() == 1 => key = part.bytes().next().map(u32::from),
            _ if part.starts_with('F') => {
                let n = part[1..].parse::<u32>()?;
                if !(1..=24).contains(&n) {
                    anyhow::bail!("function key out of range: {shortcut}");
                }
                key = Some(u32::from(VK_F1.0) + n - 1);
            }
            _ => anyhow::bail!("unsupported hotkey token '{part}' in {shortcut}"),
        }
    }

    let vk = key.with_context(|| format!("hotkey has no key: {shortcut}"))?;
    Ok((mods, vk))
}
