//! Device chart colors and heat-cell tinting tuned for light and dark themes.

use meridian_toolkit::canvas::Color;
use meridian_toolkit::{Paint, style::Style};

pub const CPU_COLOR: Color = [0.22, 0.56, 0.96, 1.0];
pub const MEMORY_COLOR: Color = [0.62, 0.36, 0.94, 1.0];
pub const SWAP_COLOR: Color = [0.80, 0.48, 0.96, 1.0];
pub const DISK_READ_COLOR: Color = [0.16, 0.72, 0.56, 1.0];
pub const DISK_WRITE_COLOR: Color = [0.36, 0.84, 0.68, 1.0];
pub const NET_DOWN_COLOR: Color = [0.94, 0.56, 0.18, 1.0];
pub const NET_UP_COLOR: Color = [0.98, 0.74, 0.32, 1.0];
pub const GPU_COLOR: Color = [0.90, 0.32, 0.58, 1.0];
pub const GPU_VRAM_COLOR: Color = [0.96, 0.52, 0.72, 1.0];

pub const SEGMENT_ACTIVE: Color = MEMORY_COLOR;
pub const SEGMENT_CACHED: Color = [0.24, 0.68, 0.88, 1.0];
pub const SEGMENT_FREE_ALPHA: f32 = 0.12;

/// Translucent heat tint for process table cells (0.0..=1.0).
pub fn heat_paint(share: f64, style: &Style) -> Option<Paint> {
    let clamped = share.clamp(0.0, 1.0) as f32;
    if clamped < 0.015 {
        return None;
    }
    // Gentle amber-to-warm-red ramp that stays legible under both light and dark text.
    let (r, g, b) = if clamped < 0.45 {
        (0.95, 0.68, 0.18)
    } else if clamped < 0.75 {
        (0.94, 0.46, 0.16)
    } else {
        (0.90, 0.24, 0.22)
    };
    let is_dark = style.dialog.background[0] < 0.5;
    let max_alpha = if is_dark { 0.34 } else { 0.26 };
    let min_alpha = if is_dark { 0.07 } else { 0.06 };
    let alpha = min_alpha + (max_alpha - min_alpha) * clamped.sqrt();
    Some(Paint::Color([r, g, b, alpha]))
}
