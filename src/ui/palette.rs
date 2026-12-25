//! Device chart colors and heat-cell tinting tuned for light and dark themes.

use meridian_toolkit::canvas::Color;
use meridian_toolkit::{
    Paint,
    style::{Scheme, Style},
};

pub const SEGMENT_FREE_ALPHA: f32 = 0.12;

#[derive(Debug, Clone, Copy)]
pub struct Palette {
    pub cpu: Color,
    pub memory: Color,
    pub swap: Color,
    pub disk_read: Color,
    pub disk_write: Color,
    pub net_down: Color,
    pub net_up: Color,
    pub gpu: Color,
    pub gpu_vram: Color,
    pub segment_active: Color,
    pub segment_cached: Color,
}

impl Palette {
    pub fn for_style(style: &Style) -> Self {
        Self::for_scheme(style.scheme)
    }

    pub fn for_scheme(scheme: Scheme) -> Self {
        match scheme {
            Scheme::Light => Self {
                cpu: [0.12, 0.44, 0.86, 1.0],
                memory: [0.46, 0.20, 0.78, 1.0],
                swap: [0.76, 0.18, 0.48, 1.0],
                disk_read: [0.06, 0.52, 0.36, 1.0],
                disk_write: [0.12, 0.40, 0.72, 1.0],
                net_down: [0.80, 0.38, 0.04, 1.0],
                net_up: [0.72, 0.16, 0.22, 1.0],
                gpu: [0.74, 0.16, 0.42, 1.0],
                gpu_vram: [0.42, 0.24, 0.78, 1.0],
                segment_active: [0.46, 0.20, 0.78, 1.0],
                segment_cached: [0.06, 0.48, 0.68, 1.0],
            },
            Scheme::Dark => Self {
                cpu: [0.28, 0.62, 0.98, 1.0],
                memory: [0.66, 0.42, 0.96, 1.0],
                swap: [0.94, 0.46, 0.72, 1.0],
                disk_read: [0.18, 0.76, 0.56, 1.0],
                disk_write: [0.38, 0.74, 0.98, 1.0],
                net_down: [0.96, 0.58, 0.18, 1.0],
                net_up: [0.96, 0.40, 0.44, 1.0],
                gpu: [0.94, 0.36, 0.62, 1.0],
                gpu_vram: [0.66, 0.52, 0.98, 1.0],
                segment_active: [0.66, 0.42, 0.96, 1.0],
                segment_cached: [0.24, 0.70, 0.90, 1.0],
            },
        }
    }
}

/// Translucent heat tint for process table cells (0.0..=1.0).
pub fn heat_paint(share: f64, style: &Style) -> Option<Paint> {
    let clamped = share.clamp(0.0, 1.0) as f32;
    if clamped < 0.015 {
        return None;
    }
    let (r, g, b) = if clamped < 0.45 {
        (0.95, 0.68, 0.18)
    } else if clamped < 0.75 {
        (0.94, 0.46, 0.16)
    } else {
        (0.90, 0.24, 0.22)
    };
    let is_dark = style.scheme == Scheme::Dark;
    let max_alpha = if is_dark { 0.34 } else { 0.26 };
    let min_alpha = if is_dark { 0.07 } else { 0.06 };
    let alpha = min_alpha + (max_alpha - min_alpha) * clamped.sqrt();
    Some(Paint::Color([r, g, b, alpha]))
}

#[cfg(test)]
mod tests;
