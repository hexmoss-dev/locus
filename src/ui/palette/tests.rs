use super::*;

fn linear(channel: f32) -> f32 {
    if channel <= 0.03928 {
        channel / 12.92
    } else {
        ((channel + 0.055) / 1.055).powf(2.4)
    }
}

fn luminance(color: Color) -> f32 {
    0.2126 * linear(color[0]) + 0.7152 * linear(color[1]) + 0.0722 * linear(color[2])
}

fn contrast(a: Color, b: Color) -> f32 {
    let la = luminance(a);
    let lb = luminance(b);
    let (hi, lo) = if la > lb { (la, lb) } else { (lb, la) };
    (hi + 0.05) / (lo + 0.05)
}

fn rgb_distance(a: Color, b: Color) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

#[test]
fn graph_colors_contrast_against_light_and_dark_cards() {
    let light = Palette::for_scheme(Scheme::Light);
    let dark = Palette::for_scheme(Scheme::Dark);
    let white = [1.0, 1.0, 1.0, 1.0];
    let dark_card = [0.12, 0.12, 0.12, 1.0];

    for color in [
        light.cpu,
        light.memory,
        light.swap,
        light.disk_read,
        light.disk_write,
        light.net_down,
        light.net_up,
        light.gpu,
        light.gpu_vram,
    ] {
        assert!(
            contrast(color, white) >= 3.5,
            "light color {color:?} lacks contrast against white card"
        );
    }

    for color in [
        dark.cpu,
        dark.memory,
        dark.swap,
        dark.disk_read,
        dark.disk_write,
        dark.net_down,
        dark.net_up,
        dark.gpu,
        dark.gpu_vram,
    ] {
        assert!(
            contrast(color, dark_card) >= 4.0,
            "dark color {color:?} lacks contrast against dark card"
        );
    }

    for (primary, secondary) in [
        (light.memory, light.swap),
        (light.disk_read, light.disk_write),
        (light.net_down, light.net_up),
        (light.gpu, light.gpu_vram),
        (dark.memory, dark.swap),
        (dark.disk_read, dark.disk_write),
        (dark.net_down, dark.net_up),
        (dark.gpu, dark.gpu_vram),
    ] {
        assert!(
            rgb_distance(primary, secondary) >= 0.25,
            "paired colors {primary:?} and {secondary:?} are too close"
        );
    }
}
