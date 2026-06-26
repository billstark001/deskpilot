use super::{color_distance_linf, VisionAdapter};
use crate::types::{ImageFrame, MatchResult, Rect, Rgba};
use anyhow::Result;

#[derive(Debug, Clone, Default)]
pub struct BasicVision;

impl BasicVision {
    fn validate_region(frame: &ImageFrame, region: Rect) -> Result<()> {
        if region.x < 0 || region.y < 0 {
            anyhow::bail!("region starts outside frame: {region:?}");
        }
        let x = region.x as u32;
        let y = region.y as u32;
        if x + region.width > frame.width || y + region.height > frame.height {
            anyhow::bail!(
                "region exceeds frame: region={region:?}, frame={}x{}",
                frame.width,
                frame.height
            );
        }
        Ok(())
    }
}

impl VisionAdapter for BasicVision {
    fn pixel_matches(
        &self,
        frame: &ImageFrame,
        x: i32,
        y: i32,
        expected: Rgba,
        tolerance: u8,
    ) -> Result<bool> {
        let Some(actual) = frame.pixel(x, y) else {
            return Ok(false);
        };
        Ok(color_distance_linf(actual, expected) <= tolerance)
    }

    fn region_average_matches(
        &self,
        frame: &ImageFrame,
        region: Rect,
        expected: Rgba,
        tolerance: u8,
    ) -> Result<bool> {
        Self::validate_region(frame, region)?;
        if region.is_empty() {
            return Ok(false);
        }
        let mut r: u64 = 0;
        let mut g: u64 = 0;
        let mut b: u64 = 0;
        let mut n: u64 = 0;
        for yy in region.y..region.y + region.height as i32 {
            for xx in region.x..region.x + region.width as i32 {
                if let Some(px) = frame.pixel(xx, yy) {
                    r += px.r as u64;
                    g += px.g as u64;
                    b += px.b as u64;
                    n += 1;
                }
            }
        }
        let avg = Rgba::rgb((r / n) as u8, (g / n) as u8, (b / n) as u8);
        Ok(color_distance_linf(avg, expected) <= tolerance)
    }

    /// Pure-Rust fallback. It is intentionally simple and slow; use the opencv-backend feature for real work.
    fn template_match(
        &self,
        frame: &ImageFrame,
        template: &ImageFrame,
        region: Option<Rect>,
        threshold: f32,
    ) -> Result<MatchResult> {
        let search = match region {
            Some(r) if !r.is_empty() => r,
            _ => Rect::new(0, 0, frame.width, frame.height),
        };
        Self::validate_region(frame, search)?;
        if template.width == 0
            || template.height == 0
            || template.width > search.width
            || template.height > search.height
        {
            return Ok(MatchResult::not_found(0.0));
        }

        let max_x = search.x + (search.width - template.width) as i32;
        let max_y = search.y + (search.height - template.height) as i32;
        let mut best_score = -1.0f32;
        let mut best_rect = None;

        // Mean absolute RGB error converted to [0, 1] similarity.
        for y in search.y..=max_y {
            for x in search.x..=max_x {
                let mut err: u64 = 0;
                let mut count: u64 = 0;
                for ty in 0..template.height as i32 {
                    for tx in 0..template.width as i32 {
                        let a = frame.pixel(x + tx, y + ty).unwrap();
                        let b = template.pixel(tx, ty).unwrap();
                        err += a.r.abs_diff(b.r) as u64;
                        err += a.g.abs_diff(b.g) as u64;
                        err += a.b.abs_diff(b.b) as u64;
                        count += 3;
                    }
                }
                let mean_err = err as f32 / (count as f32 * 255.0);
                let score = 1.0 - mean_err;
                if score > best_score {
                    best_score = score;
                    best_rect = Some(Rect::new(x, y, template.width, template.height));
                }
            }
        }

        if best_score >= threshold {
            Ok(MatchResult::found(best_score, best_rect.unwrap()))
        } else {
            Ok(MatchResult::not_found(best_score.max(0.0)))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame_with_marker() -> ImageFrame {
        ImageFrame::new(
            4,
            3,
            vec![
                0, 0, 0, 255, 0, 0, 0, 255, 0, 0, 0, 255, 0, 0, 0, 255, 0, 0, 0, 255, 200, 10, 20,
                255, 201, 10, 20, 255, 0, 0, 0, 255, 0, 0, 0, 255, 200, 11, 20, 255, 201, 11, 20,
                255, 0, 0, 0, 255,
            ],
        )
        .unwrap()
    }

    #[test]
    fn pixel_and_average_matching_use_tolerance() {
        let vision = BasicVision;
        let frame = frame_with_marker();

        assert!(vision
            .pixel_matches(&frame, 1, 1, Rgba::rgb(202, 9, 22), 3)
            .unwrap());
        assert!(!vision
            .pixel_matches(&frame, 1, 1, Rgba::rgb(250, 9, 22), 3)
            .unwrap());
        assert!(vision
            .region_average_matches(&frame, Rect::new(1, 1, 2, 2), Rgba::rgb(200, 10, 20), 1)
            .unwrap());
    }

    #[test]
    fn template_match_finds_best_region() {
        let vision = BasicVision;
        let frame = frame_with_marker();
        let template = frame.crop(Rect::new(1, 1, 2, 2)).unwrap();

        let result = vision
            .template_match(&frame, &template, None, 0.99)
            .unwrap();

        assert!(result.found);
        assert_eq!(result.rect, Some(Rect::new(1, 1, 2, 2)));
        assert_eq!(result.center(), Some(crate::types::Point::new(2, 2)));
    }

    #[test]
    fn invalid_region_is_reported() {
        let vision = BasicVision;
        let frame = frame_with_marker();

        let err = vision
            .region_average_matches(&frame, Rect::new(3, 2, 2, 2), Rgba::rgb(0, 0, 0), 0)
            .unwrap_err();
        assert!(err.to_string().contains("region exceeds frame"));
    }
}
