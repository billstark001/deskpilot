mod basic;

#[cfg(feature = "opencv-backend")]
mod opencv_backend;

pub use basic::BasicVision;

#[cfg(feature = "opencv-backend")]
pub use opencv_backend::OpenCvVision;

use crate::types::{ImageFrame, MatchResult, Rect, Rgba};
use anyhow::Result;
use std::path::Path;

pub trait VisionAdapter: Send + Sync {
    fn pixel_matches(
        &self,
        frame: &ImageFrame,
        x: i32,
        y: i32,
        expected: Rgba,
        tolerance: u8,
    ) -> Result<bool>;

    fn region_average_matches(
        &self,
        frame: &ImageFrame,
        region: Rect,
        expected: Rgba,
        tolerance: u8,
    ) -> Result<bool>;

    fn template_match(
        &self,
        frame: &ImageFrame,
        template: &ImageFrame,
        region: Option<Rect>,
        threshold: f32,
    ) -> Result<MatchResult>;
}

pub fn load_rgba_image(path: impl AsRef<Path>) -> Result<ImageFrame> {
    let img = image::open(path.as_ref())?.to_rgba8();
    ImageFrame::new(img.width(), img.height(), img.into_raw())
}

pub fn color_distance_linf(a: Rgba, b: Rgba) -> u8 {
    let dr = a.r.abs_diff(b.r);
    let dg = a.g.abs_diff(b.g);
    let db = a.b.abs_diff(b.b);
    dr.max(dg).max(db)
}
