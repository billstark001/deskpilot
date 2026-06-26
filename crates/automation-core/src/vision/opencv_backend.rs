use super::{BasicVision, VisionAdapter};
use crate::types::{ImageFrame, MatchResult, Rect, Rgba};
use anyhow::Result;
use opencv::core::{self, Mat, Point as CvPoint, Rect as CvRect};
use opencv::imgproc;
use opencv::prelude::*;

#[derive(Debug, Clone, Default)]
pub struct OpenCvVision {
    fallback: BasicVision,
}

impl OpenCvVision {
    pub fn new() -> Self {
        Self {
            fallback: BasicVision,
        }
    }
}

fn frame_to_mat(frame: &ImageFrame) -> opencv::Result<Mat> {
    let mat_1d = Mat::from_slice(&frame.rgba)?;
    let mat = mat_1d.reshape(4, frame.height as i32)?;
    mat.try_clone()
}

fn normalized_region(frame: &ImageFrame, region: Option<Rect>) -> Rect {
    match region {
        Some(r) if !r.is_empty() => r,
        _ => Rect::new(0, 0, frame.width, frame.height),
    }
}

impl VisionAdapter for OpenCvVision {
    fn pixel_matches(
        &self,
        frame: &ImageFrame,
        x: i32,
        y: i32,
        expected: Rgba,
        tolerance: u8,
    ) -> Result<bool> {
        self.fallback
            .pixel_matches(frame, x, y, expected, tolerance)
    }

    fn region_average_matches(
        &self,
        frame: &ImageFrame,
        region: Rect,
        expected: Rgba,
        tolerance: u8,
    ) -> Result<bool> {
        self.fallback
            .region_average_matches(frame, region, expected, tolerance)
    }

    fn template_match(
        &self,
        frame: &ImageFrame,
        template: &ImageFrame,
        region: Option<Rect>,
        threshold: f32,
    ) -> Result<MatchResult> {
        let region = normalized_region(frame, region);
        if region.x < 0
            || region.y < 0
            || region.x as u32 + region.width > frame.width
            || region.y as u32 + region.height > frame.height
        {
            anyhow::bail!(
                "search region exceeds frame: region={region:?}, frame={}x{}",
                frame.width,
                frame.height
            );
        }
        if template.width == 0
            || template.height == 0
            || template.width > region.width
            || template.height > region.height
        {
            return Ok(MatchResult::not_found(0.0));
        }

        let frame_mat = frame_to_mat(frame)?;
        let templ_mat = frame_to_mat(template)?;
        let roi = Mat::roi(
            &frame_mat,
            CvRect::new(
                region.x,
                region.y,
                region.width as i32,
                region.height as i32,
            ),
        )?;

        let result_cols = region.width as i32 - template.width as i32 + 1;
        let result_rows = region.height as i32 - template.height as i32 + 1;
        let mut result = Mat::zeros(result_rows, result_cols, core::CV_32FC1)?.to_mat()?;

        imgproc::match_template(
            &roi,
            &templ_mat,
            &mut result,
            imgproc::TM_CCOEFF_NORMED,
            &core::no_array(),
        )?;

        let mut min_val = 0.0f64;
        let mut max_val = 0.0f64;
        let mut min_loc = CvPoint::default();
        let mut max_loc = CvPoint::default();
        core::min_max_loc(
            &result,
            Some(&mut min_val),
            Some(&mut max_val),
            Some(&mut min_loc),
            Some(&mut max_loc),
            &core::no_array(),
        )?;

        let score = max_val as f32;
        let rect = Rect::new(
            region.x + max_loc.x,
            region.y + max_loc.y,
            template.width,
            template.height,
        );
        if score >= threshold {
            Ok(MatchResult::found(score, rect))
        } else {
            Ok(MatchResult::not_found(score))
        }
    }
}
