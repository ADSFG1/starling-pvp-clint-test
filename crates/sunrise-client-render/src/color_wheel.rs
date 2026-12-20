//! Reusable HSV colour-wheel math for Starling's in-game colour controls.
//!
//! This module deliberately contains no UI or settings dependencies: the same picker can drive
//! hitbox colours and every HUD section without duplicating colour conversion or pointer math.

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Hsv {
    pub(crate) hue: f32,
    pub(crate) saturation: f32,
    pub(crate) value: f32,
}

/// Converts opaque ARGB into HSV. The input alpha is ignored because these settings are opaque.
pub(crate) fn argb_to_hsv(argb: u32) -> Hsv {
    let r = ((argb >> 16) & 0xFF) as f32 / 255.0;
    let g = ((argb >> 8) & 0xFF) as f32 / 255.0;
    let b = (argb & 0xFF) as f32 / 255.0;
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let delta = max - min;
    let hue = if delta == 0.0 {
        0.0
    } else if max == r {
        ((g - b) / delta).rem_euclid(6.0) / 6.0
    } else if max == g {
        ((b - r) / delta + 2.0) / 6.0
    } else {
        ((r - g) / delta + 4.0) / 6.0
    };
    Hsv {
        hue,
        saturation: if max == 0.0 { 0.0 } else { delta / max },
        value: max,
    }
}

/// Converts HSV to opaque ARGB. Hue wraps; saturation and value are clamped.
pub(crate) fn hsv_to_argb(hsv: Hsv) -> u32 {
    let hue = hsv.hue.rem_euclid(1.0) * 6.0;
    let sector = hue.floor() as i32;
    let fraction = hue - sector as f32;
    let saturation = hsv.saturation.clamp(0.0, 1.0);
    let value = hsv.value.clamp(0.0, 1.0);
    let p = value * (1.0 - saturation);
    let q = value * (1.0 - fraction * saturation);
    let t = value * (1.0 - (1.0 - fraction) * saturation);
    let (r, g, b) = match sector.rem_euclid(6) {
        0 => (value, t, p),
        1 => (q, value, p),
        2 => (p, value, t),
        3 => (p, q, value),
        4 => (t, p, value),
        _ => (value, p, q),
    };
    0xFF00_0000
        | ((r * 255.0).round() as u32) << 16
        | ((g * 255.0).round() as u32) << 8
        | (b * 255.0).round() as u32
}

/// Picks hue and saturation from a circular wheel while preserving the current brightness.
pub(crate) fn wheel_colour_at(
    x: f32,
    y: f32,
    centre_x: f32,
    centre_y: f32,
    radius: f32,
    brightness: f32,
) -> Option<u32> {
    if ![x, y, centre_x, centre_y, radius, brightness]
        .into_iter()
        .all(f32::is_finite)
        || radius <= 0.0
    {
        return None;
    }
    let dx = x - centre_x;
    let dy = y - centre_y;
    let distance = dx.hypot(dy);
    if distance > radius {
        return None;
    }
    let hue = dy.atan2(dx).rem_euclid(std::f32::consts::TAU) / std::f32::consts::TAU;
    Some(hsv_to_argb(Hsv {
        hue,
        saturation: (distance / radius).clamp(0.0, 1.0),
        value: brightness.clamp(0.0, 1.0),
    }))
}

/// Draws a continuous HSV wheel into the settings GUI batch.
///
/// The wheel is rasterized as a small grid of coloured quads. It is only intended for an open
/// settings screen, not the per-frame world HUD. The caller owns pointer capture and uses
/// wheel_colour_at for both press and drag events.
pub(crate) fn draw_wheel(
    batch: &mut crate::hud::HudBatch,
    atlas: &crate::hud::HudAtlas,
    centre_x: f32,
    centre_y: f32,
    radius: f32,
    brightness: f32,
) {
    if ![centre_x, centre_y, radius, brightness]
        .into_iter()
        .all(f32::is_finite)
        || radius <= 0.0
    {
        return;
    }

    // 24 cells across gives a 48-pixel wheel at the usual 2-pixel cell size, without
    // introducing hundreds of tiny draw calls on every game frame (this is settings-only).
    const CELLS: i32 = 24;
    let cell = radius * 2.0 / CELLS as f32;
    for row in 0..CELLS {
        for column in 0..CELLS {
            let x = centre_x - radius + (column as f32 + 0.5) * cell;
            let y = centre_y - radius + (row as f32 + 0.5) * cell;
            if let Some(colour) = wheel_colour_at(
                x,
                y,
                centre_x,
                centre_y,
                radius,
                brightness,
            ) {
                batch.fill(
                    atlas,
                    centre_x - radius + column as f32 * cell,
                    centre_y - radius + row as f32 * cell,
                    cell + 0.05,
                    cell + 0.05,
                    colour,
                );
            }
        }
    }
}

/// Picks brightness from a horizontal strip while preserving hue and saturation.
pub(crate) fn brightness_colour_at(
    x: f32,
    y: f32,
    left: f32,
    centre_y: f32,
    width: f32,
    hue: f32,
    saturation: f32,
) -> Option<u32> {
    if ![x, y, left, centre_y, width, hue, saturation]
        .into_iter()
        .all(f32::is_finite)
        || width <= 0.0
        || (y - centre_y).abs() > 9.0
        || x < left
        || x > left + width
    {
        return None;
    }
    Some(hsv_to_argb(Hsv {
        hue,
        saturation,
        value: ((x - left) / width).clamp(0.0, 1.0),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn primary_colours_round_trip() {
        for colour in [
            0xFFFF_0000,
            0xFF00_FF00,
            0xFF00_00FF,
            0xFFFF_FFFF,
            0xFF00_0000,
        ] {
            assert_eq!(hsv_to_argb(argb_to_hsv(colour)), colour);
        }
    }

    #[test]
    fn wheel_uses_the_circle_for_hue_and_saturation() {
        assert_eq!(
            wheel_colour_at(10.0, 0.0, 0.0, 0.0, 10.0, 1.0),
            Some(0xFFFF_0000)
        );
        assert_eq!(
            wheel_colour_at(0.0, 0.0, 0.0, 0.0, 10.0, 1.0),
            Some(0xFFFF_FFFF)
        );
        assert_eq!(wheel_colour_at(11.0, 0.0, 0.0, 0.0, 10.0, 1.0), None);
    }

    #[test]
    fn brightness_strip_preserves_hue_and_saturation() {
        let dark = brightness_colour_at(0.0, 5.0, 0.0, 5.0, 100.0, 0.0, 1.0);
        let bright = brightness_colour_at(100.0, 5.0, 0.0, 5.0, 100.0, 0.0, 1.0);
        assert_eq!(dark, Some(0xFF00_0000));
        assert_eq!(bright, Some(0xFFFF_0000));
        assert_eq!(
            brightness_colour_at(50.0, 20.0, 0.0, 5.0, 100.0, 0.0, 1.0),
            None
        );
    }

    #[test]
    fn invalid_pointer_geometry_is_ignored() {
        assert_eq!(wheel_colour_at(f32::NAN, 0.0, 0.0, 0.0, 10.0, 1.0), None);
        assert_eq!(wheel_colour_at(0.0, 0.0, 0.0, 0.0, 0.0, 1.0), None);
        assert_eq!(
            brightness_colour_at(1.0, 0.0, 0.0, 0.0, f32::INFINITY, 0.0, 1.0),
            None
        );
    }
}
