//! Helpers for comparing PNG captures against golden images.

use std::path::Path;

#[derive(Debug, Clone)]
pub struct Image {
    pub width: u32,
    pub height: u32,
    pub rgb: Vec<u8>,
}

#[derive(Debug, Clone, Default)]
pub struct DiffReport {
    /// Number of pixels where any channel differs by more than the tolerance.
    pub pixels_different: u32,
    /// Largest single-channel absolute delta seen.
    pub max_channel_delta: u8,
    /// Mean-squared error across all channels (lower is closer).
    pub mse: f32,
}

#[derive(Debug)]
pub enum DiffError {
    Io(std::io::Error),
    Decode(String),
    DimensionMismatch { a: (u32, u32), b: (u32, u32) },
    TooDifferent { report: DiffReport, tolerance: u32 },
}

impl std::fmt::Display for DiffError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            DiffError::Io(e) => write!(f, "{e}"),
            DiffError::Decode(s) => write!(f, "png decode: {s}"),
            DiffError::DimensionMismatch { a, b } => {
                write!(f, "dimensions differ: {:?} vs {:?}", a, b)
            }
            DiffError::TooDifferent { report, tolerance } => write!(
                f,
                "image differs: {} pixels above tolerance {} (max channel Δ={}, mse={:.4})",
                report.pixels_different, tolerance, report.max_channel_delta, report.mse
            ),
        }
    }
}

impl std::error::Error for DiffError {}

impl From<std::io::Error> for DiffError {
    fn from(e: std::io::Error) -> Self {
        DiffError::Io(e)
    }
}

pub fn load(path: &Path) -> Result<Image, DiffError> {
    let file = std::fs::File::open(path)?;
    let decoder = png::Decoder::new(std::io::BufReader::new(file));
    let mut reader = decoder
        .read_info()
        .map_err(|e| DiffError::Decode(e.to_string()))?;
    let info = reader.info().clone();
    let mut buf = vec![0u8; reader.output_buffer_size()];
    let frame = reader
        .next_frame(&mut buf)
        .map_err(|e| DiffError::Decode(e.to_string()))?;
    let bytes = &buf[..frame.buffer_size()];
    // Normalize to RGB8.
    let rgb = match info.color_type {
        png::ColorType::Rgb => bytes.to_vec(),
        png::ColorType::Rgba => {
            let mut out = Vec::with_capacity((info.width * info.height * 3) as usize);
            for chunk in bytes.chunks_exact(4) {
                out.extend_from_slice(&chunk[..3]);
            }
            out
        }
        other => {
            return Err(DiffError::Decode(format!(
                "unsupported color type {other:?}"
            )))
        }
    };
    Ok(Image {
        width: info.width,
        height: info.height,
        rgb,
    })
}

impl Image {
    pub fn diff(&self, other: &Image, channel_tolerance: u8) -> Result<DiffReport, DiffError> {
        if (self.width, self.height) != (other.width, other.height) {
            return Err(DiffError::DimensionMismatch {
                a: (self.width, self.height),
                b: (other.width, other.height),
            });
        }
        let mut report = DiffReport::default();
        let mut sse: u64 = 0;
        for (a, b) in self.rgb.chunks_exact(3).zip(other.rgb.chunks_exact(3)) {
            let mut pixel_diff = false;
            for ch in 0..3 {
                let delta = (a[ch] as i16 - b[ch] as i16).unsigned_abs() as u8;
                if delta > report.max_channel_delta {
                    report.max_channel_delta = delta;
                }
                if delta > channel_tolerance {
                    pixel_diff = true;
                }
                sse += (delta as u64) * (delta as u64);
            }
            if pixel_diff {
                report.pixels_different += 1;
            }
        }
        let n = (self.rgb.len()) as f32;
        report.mse = sse as f32 / n.max(1.0);
        Ok(report)
    }
}

/// Compare `actual` against `golden` in PNG form. Returns Ok if the number of
/// pixels that exceed `channel_tolerance` is at most `pixel_tolerance`.
///
/// Designed for pytest-style golden-image tests: `?` it inside a `#[test]`
/// and fail fast with a descriptive error.
pub fn assert_matches_golden(
    actual: &Path,
    golden: &Path,
    channel_tolerance: u8,
    pixel_tolerance: u32,
) -> Result<DiffReport, DiffError> {
    let a = load(actual)?;
    let b = load(golden)?;
    let report = a.diff(&b, channel_tolerance)?;
    if report.pixels_different > pixel_tolerance {
        return Err(DiffError::TooDifferent {
            report,
            tolerance: pixel_tolerance,
        });
    }
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn solid(w: u32, h: u32, rgb: [u8; 3]) -> Image {
        let mut buf = Vec::with_capacity((w * h * 3) as usize);
        for _ in 0..(w * h) {
            buf.extend_from_slice(&rgb);
        }
        Image {
            width: w,
            height: h,
            rgb: buf,
        }
    }

    #[test]
    fn identical_images_have_zero_diff() {
        let a = solid(4, 4, [10, 20, 30]);
        let b = solid(4, 4, [10, 20, 30]);
        let r = a.diff(&b, 0).unwrap();
        assert_eq!(r.pixels_different, 0);
        assert_eq!(r.max_channel_delta, 0);
        assert_eq!(r.mse, 0.0);
    }

    #[test]
    fn small_delta_under_tolerance_passes() {
        let a = solid(4, 4, [100, 100, 100]);
        let b = solid(4, 4, [102, 100, 100]);
        let r = a.diff(&b, 5).unwrap();
        assert_eq!(r.pixels_different, 0);
        assert_eq!(r.max_channel_delta, 2);
    }

    #[test]
    fn large_delta_counts_all_pixels() {
        let a = solid(2, 2, [0, 0, 0]);
        let b = solid(2, 2, [255, 255, 255]);
        let r = a.diff(&b, 0).unwrap();
        assert_eq!(r.pixels_different, 4);
        assert_eq!(r.max_channel_delta, 255);
    }

    #[test]
    fn dimension_mismatch_errors() {
        let a = solid(2, 2, [0, 0, 0]);
        let b = solid(3, 2, [0, 0, 0]);
        assert!(matches!(
            a.diff(&b, 0),
            Err(DiffError::DimensionMismatch { .. })
        ));
    }
}
