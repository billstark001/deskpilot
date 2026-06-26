use serde::{Deserialize, Serialize};
use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Point {
    pub x: i32,
    pub y: i32,
}

impl Point {
    pub const fn new(x: i32, y: i32) -> Self {
        Self { x, y }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Size {
    pub width: u32,
    pub height: u32,
}

impl Size {
    pub const fn new(width: u32, height: u32) -> Self {
        Self { width, height }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

impl Rect {
    pub const fn new(x: i32, y: i32, width: u32, height: u32) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.width == 0 || self.height == 0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rgba {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Rgba {
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b, a: 255 }
    }
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImageFrame {
    pub width: u32,
    pub height: u32,
    /// RGBA8, row-major, top-left origin.
    pub rgba: Vec<u8>,
}

impl fmt::Debug for ImageFrame {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ImageFrame")
            .field("width", &self.width)
            .field("height", &self.height)
            .field("rgba_len", &self.rgba.len())
            .finish()
    }
}

impl ImageFrame {
    pub fn new(width: u32, height: u32, rgba: Vec<u8>) -> anyhow::Result<Self> {
        let expected = width as usize * height as usize * 4;
        if rgba.len() != expected {
            anyhow::bail!(
                "invalid RGBA buffer length: expected {expected}, got {}",
                rgba.len()
            );
        }
        Ok(Self {
            width,
            height,
            rgba,
        })
    }

    pub fn blank(width: u32, height: u32, color: Rgba) -> Self {
        let mut rgba = vec![0; width as usize * height as usize * 4];
        for px in rgba.chunks_exact_mut(4) {
            px[0] = color.r;
            px[1] = color.g;
            px[2] = color.b;
            px[3] = color.a;
        }
        Self {
            width,
            height,
            rgba,
        }
    }

    pub fn pixel(&self, x: i32, y: i32) -> Option<Rgba> {
        if x < 0 || y < 0 || x as u32 >= self.width || y as u32 >= self.height {
            return None;
        }
        let idx = ((y as u32 * self.width + x as u32) * 4) as usize;
        Some(Rgba {
            r: self.rgba[idx],
            g: self.rgba[idx + 1],
            b: self.rgba[idx + 2],
            a: self.rgba[idx + 3],
        })
    }

    pub fn crop(&self, rect: Rect) -> anyhow::Result<Self> {
        if rect.x < 0 || rect.y < 0 {
            anyhow::bail!("crop rect must not start outside frame: {rect:?}");
        }
        let x = rect.x as u32;
        let y = rect.y as u32;
        if x + rect.width > self.width || y + rect.height > self.height {
            anyhow::bail!(
                "crop rect exceeds frame: rect={rect:?}, frame={}x{}",
                self.width,
                self.height
            );
        }
        let mut out = vec![0u8; rect.width as usize * rect.height as usize * 4];
        for row in 0..rect.height {
            let src_start = (((y + row) * self.width + x) * 4) as usize;
            let src_end = src_start + rect.width as usize * 4;
            let dst_start = (row * rect.width * 4) as usize;
            out[dst_start..dst_start + rect.width as usize * 4]
                .copy_from_slice(&self.rgba[src_start..src_end]);
        }
        Ok(Self {
            width: rect.width,
            height: rect.height,
            rgba: out,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum KeyCode {
    Char(char),
    Shift,
    Ctrl,
    Alt,
    Meta,
    Tab,
    Escape,
    Enter,
    Space,
    Backspace,
    Delete,
    ArrowUp,
    ArrowDown,
    ArrowLeft,
    ArrowRight,
    F(u8),
}

impl std::str::FromStr for KeyCode {
    type Err = anyhow::Error;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let upper = s.trim().to_ascii_uppercase();
        Ok(match upper.as_str() {
            "SHIFT" => KeyCode::Shift,
            "CTRL" | "CONTROL" => KeyCode::Ctrl,
            "ALT" => KeyCode::Alt,
            "META" | "WIN" | "CMD" | "COMMAND" => KeyCode::Meta,
            "TAB" => KeyCode::Tab,
            "ESC" | "ESCAPE" => KeyCode::Escape,
            "ENTER" | "RETURN" => KeyCode::Enter,
            "SPACE" => KeyCode::Space,
            "BACKSPACE" => KeyCode::Backspace,
            "DELETE" | "DEL" => KeyCode::Delete,
            "UP" | "ARROWUP" => KeyCode::ArrowUp,
            "DOWN" | "ARROWDOWN" => KeyCode::ArrowDown,
            "LEFT" | "ARROWLEFT" => KeyCode::ArrowLeft,
            "RIGHT" | "ARROWRIGHT" => KeyCode::ArrowRight,
            _ if upper.starts_with('F') => {
                let n = upper[1..].parse::<u8>()?;
                if !(1..=24).contains(&n) {
                    anyhow::bail!("function key out of range: {s}");
                }
                KeyCode::F(n)
            }
            _ => {
                let mut chars = s.chars();
                match (chars.next(), chars.next()) {
                    (Some(ch), None) => KeyCode::Char(ch),
                    _ => anyhow::bail!("unrecognized key: {s}"),
                }
            }
        })
    }
}

impl fmt::Display for KeyCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            KeyCode::Char(c) => write!(f, "{}", c),
            KeyCode::Shift => write!(f, "SHIFT"),
            KeyCode::Ctrl => write!(f, "CTRL"),
            KeyCode::Alt => write!(f, "ALT"),
            KeyCode::Meta => write!(f, "META"),
            KeyCode::Tab => write!(f, "TAB"),
            KeyCode::Escape => write!(f, "ESC"),
            KeyCode::Enter => write!(f, "ENTER"),
            KeyCode::Space => write!(f, "SPACE"),
            KeyCode::Backspace => write!(f, "BACKSPACE"),
            KeyCode::Delete => write!(f, "DELETE"),
            KeyCode::ArrowUp => write!(f, "UP"),
            KeyCode::ArrowDown => write!(f, "DOWN"),
            KeyCode::ArrowLeft => write!(f, "LEFT"),
            KeyCode::ArrowRight => write!(f, "RIGHT"),
            KeyCode::F(n) => write!(f, "F{n}"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MouseButton {
    Left,
    Right,
    Middle,
}

impl std::str::FromStr for MouseButton {
    type Err = anyhow::Error;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Ok(match s.trim().to_ascii_lowercase().as_str() {
            "left" | "l" => MouseButton::Left,
            "right" | "r" => MouseButton::Right,
            "middle" | "m" => MouseButton::Middle,
            _ => anyhow::bail!("unrecognized mouse button: {s}"),
        })
    }
}

impl fmt::Display for MouseButton {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            MouseButton::Left => write!(f, "left"),
            MouseButton::Right => write!(f, "right"),
            MouseButton::Middle => write!(f, "middle"),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MatchResult {
    pub found: bool,
    pub score: f32,
    pub rect: Option<Rect>,
}

impl MatchResult {
    pub fn not_found(score: f32) -> Self {
        Self {
            found: false,
            score,
            rect: None,
        }
    }

    pub fn found(score: f32, rect: Rect) -> Self {
        Self {
            found: true,
            score,
            rect: Some(rect),
        }
    }

    pub fn center(&self) -> Option<Point> {
        self.rect
            .map(|r| Point::new(r.x + (r.width / 2) as i32, r.y + (r.height / 2) as i32))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn image_frame_validates_buffer_length_and_reads_pixels() {
        let frame = ImageFrame::new(2, 1, vec![10, 20, 30, 255, 40, 50, 60, 255]).unwrap();

        assert_eq!(frame.pixel(0, 0), Some(Rgba::rgb(10, 20, 30)));
        assert_eq!(frame.pixel(1, 0), Some(Rgba::rgb(40, 50, 60)));
        assert_eq!(frame.pixel(2, 0), None);
        assert!(ImageFrame::new(2, 2, vec![0; 4]).is_err());
    }

    #[test]
    fn key_and_mouse_values_parse_supported_forms() {
        assert_eq!("ctrl".parse::<KeyCode>().unwrap(), KeyCode::Ctrl);
        assert_eq!("F12".parse::<KeyCode>().unwrap(), KeyCode::F(12));
        assert_eq!("a".parse::<KeyCode>().unwrap(), KeyCode::Char('a'));
        assert!("F25".parse::<KeyCode>().is_err());
        assert_eq!("left".parse::<MouseButton>().unwrap(), MouseButton::Left);
        assert!("side".parse::<MouseButton>().is_err());
    }

    #[test]
    fn match_result_reports_center() {
        let result = MatchResult::found(1.0, Rect::new(10, 20, 8, 6));
        assert_eq!(result.center(), Some(Point::new(14, 23)));
        assert_eq!(MatchResult::not_found(0.2).center(), None);
    }
}
