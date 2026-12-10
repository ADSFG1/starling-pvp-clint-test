//! The in-game Starling PvP orb. It is drawn and hit-tested inside the existing Android HUD;
//! it is not an Android system overlay and asks for no extra permission.
use horizon_client::{
    android_control_theme::{Face, Ui},
    hud::{HudAtlas, HudBatch},
};
use std::path::PathBuf;
use winit::event::TouchPhase;

const DEFAULT_POSITION: [f32; 2] = [0.93, 0.50];
const DRAG_SLOP_PX: f32 = 10.0;
const DEFAULT_OPACITY: f32 = 1.0;
const DEFAULT_SIZE: f32 = 50.0;

#[derive(Debug)]
pub(super) struct Orb {
    position: [f32; 2],
    opacity: f32,
    size: f32,
    loaded: bool,
    finger: Option<u64>,
    start: [f32; 2],
    origin: [f32; 2],
    dragged: bool,
    tap: bool,
    dirty: bool,
}

impl Default for Orb {
    fn default() -> Self {
        Self {
            position: DEFAULT_POSITION,
            opacity: DEFAULT_OPACITY,
            size: DEFAULT_SIZE,
            loaded: false,
            finger: None,
            start: [0.0; 2],
            origin: DEFAULT_POSITION,
            dragged: false,
            tap: false,
            dirty: false,
        }
    }
}

#[cfg_attr(not(target_os = "android"), allow(dead_code))]
impl Orb {
    fn path() -> PathBuf {
        horizon_client::logging::private_home().join("starling-orb.json")
    }

    /// Load the saved normalized screen position once. Invalid or old data falls back safely.
    pub(super) fn load(&mut self) {
        if self.loaded {
            return;
        }
        self.loaded = true;
        if let Ok(text) = std::fs::read_to_string(Self::path())
            && let Ok(value) = serde_json::from_str::<serde_json::Value>(&text)
            && let (Some(x), Some(y)) = (
                value.get("x").and_then(serde_json::Value::as_f64),
                value.get("y").and_then(serde_json::Value::as_f64),
            )
        {
            self.position = clamp_position([x as f32, y as f32]);
            if let Some(opacity) = value.get("opacity").and_then(serde_json::Value::as_f64) {
                self.opacity = clamp_opacity(opacity as f32);
            }
            if let Some(size) = value.get("size").and_then(serde_json::Value::as_f64) {
                self.size = clamp_size(size as f32);
            }
        }
    }

    pub(super) fn save_if_dirty(&mut self) {
        if !self.dirty {
            return;
        }
        let path = Self::path();
        let Some(parent) = path.parent() else {
            return;
        };
        let result = std::fs::create_dir_all(parent).and_then(|()| {
            let data = serde_json::json!({
                "version": 2,
                "x": self.position[0],
                "y": self.position[1],
                "opacity": self.opacity,
                "size": self.size
            });
            std::fs::write(&path, data.to_string())
        });
        match result {
            Ok(()) => self.dirty = false,
            Err(error) => log::warn!("Starling orb position was not saved: {error}"),
        }
    }

    /// Consume only the finger that began on the orb. All other touches go to the normal HUD.
    pub(super) fn touch(
        &mut self,
        id: u64,
        phase: TouchPhase,
        point: [f32; 2],
        viewport: [u32; 2],
        logical_size: [f32; 2],
        can_start: bool,
    ) -> bool {
        if self.finger == Some(id) {
            match phase {
                TouchPhase::Moved => {
                    if !self.dragged && moved_far_enough(self.start, point, viewport) {
                        self.dragged = true;
                    }
                    if self.dragged {
                        self.position = clamp_position([
                            self.origin[0] + point[0] - self.start[0],
                            self.origin[1] + point[1] - self.start[1],
                        ]);
                    }
                }
                TouchPhase::Ended | TouchPhase::Cancelled => {
                    if phase == TouchPhase::Ended && !self.dragged {
                        self.tap = true;
                    }
                    if self.dragged {
                        // Keep the orb exactly where the user releases it. Do not snap
                        // it to either screen edge after a drag.
                        self.position = clamp_position(self.position);
                        self.dirty = true;
                    }
                    self.finger = None;
                    self.dragged = false;
                }
                TouchPhase::Started => {}
            }
            return true;
        }

        if self.finger.is_some()
            || !can_start
            || phase != TouchPhase::Started
            || !inside_orb(self.position, point, logical_size, self.size)
        {
            return false;
        }

        self.finger = Some(id);
        self.start = point;
        self.origin = self.position;
        self.dragged = false;
        true
    }

    /// Return whether the most recent completed gesture was a tap rather than a drag.
    pub(super) fn take_tap(&mut self) -> bool {
        std::mem::take(&mut self.tap)
    }

    pub(super) fn opacity(&self) -> f32 {
        self.opacity
    }

    pub(super) fn set_opacity(&mut self, opacity: f32) {
        let opacity = clamp_opacity(opacity);
        if (self.opacity - opacity).abs() > f32::EPSILON {
            self.opacity = opacity;
            self.dirty = true;
        }
    }

    pub(super) fn size(&self) -> f32 {
        self.size
    }

    pub(super) fn set_size(&mut self, size: f32) {
        let size = clamp_size(size);
        if (self.size - size).abs() > f32::EPSILON {
            self.size = size;
            self.dirty = true;
        }
    }

    pub(super) fn draw(&self, batch: &mut HudBatch, atlas: &HudAtlas) {
        let mut ui = Ui::mobile(atlas, batch, (0.0, 0.0));
        let cx = self.position[0] * ui.w;
        let cy = self.position[1] * ui.h;
        let side = self.size;
        let half = side * 0.5;
        let scale = side / DEFAULT_SIZE;

        // Dark coin rim, metallic face, and the project's simple S mark.
        ui.rounded(
            cx - half,
            cy - half,
            side,
            side,
            half,
            with_opacity(0xFF10141C, self.opacity),
        );
        ui.stroke_rounded(
            cx - half,
            cy - half,
            side,
            side,
            half,
            2.0,
            with_opacity(0xFFE8C46A, self.opacity),
        );
        ui.rounded(
            cx - 22.5 * scale,
            cy - 22.5 * scale,
            45.0 * scale,
            45.0 * scale,
            22.5 * scale,
            with_opacity(0xFFBFC7D2, self.opacity),
        );
        ui.stroke_rounded(
            cx - 20.0 * scale,
            cy - 20.0 * scale,
            40.0 * scale,
            40.0 * scale,
            20.0 * scale,
            1.0,
            with_opacity(0xFFF7E7BE, self.opacity),
        );
        ui.rounded(
            cx - 18.0 * scale,
            cy - 18.0 * scale,
            36.0 * scale,
            36.0 * scale,
            18.0 * scale,
            with_opacity(0xFFC99A3C, self.opacity),
        );
        ui.stroke_rounded(
            cx - 15.5 * scale,
            cy - 15.5 * scale,
            31.0 * scale,
            31.0 * scale,
            15.5 * scale,
            1.2,
            with_opacity(0xFFFFE4A0, self.opacity),
        );
        ui.text(
            Face::SemiBold,
            22.0 * scale,
            cx - 5.0 * scale,
            cy - 13.0 * scale,
            with_opacity(0xFF241A0B, self.opacity),
            "S",
        );
        ui.finish();
    }
}

fn clamp_opacity(opacity: f32) -> f32 {
    opacity.clamp(0.25, 1.0)
}

fn clamp_size(size: f32) -> f32 {
    size.clamp(34.0, 72.0)
}

fn with_opacity(color: u32, opacity: f32) -> u32 {
    let alpha = ((color >> 24) as f32 * clamp_opacity(opacity)).round() as u32;
    (color & 0x00FF_FFFF) | (alpha << 24)
}

fn clamp_position(position: [f32; 2]) -> [f32; 2] {
    [position[0].clamp(0.07, 0.93), position[1].clamp(0.08, 0.92)]
}

fn inside_orb(center: [f32; 2], point: [f32; 2], logical_size: [f32; 2], size: f32) -> bool {
    // Hit-test in the same logical UI units as the drawn, resizable coin.
    let dx = (point[0] - center[0]) * logical_size[0].max(1.0);
    let dy = (point[1] - center[1]) * logical_size[1].max(1.0);
    dx * dx + dy * dy <= (clamp_size(size) * 0.5).powi(2)
}

fn moved_far_enough(start: [f32; 2], now: [f32; 2], viewport: [u32; 2]) -> bool {
    let dx = (now[0] - start[0]) * viewport[0].max(1) as f32;
    let dy = (now[1] - start[1]) * viewport[1].max(1) as f32;
    dx * dx + dy * dy > DRAG_SLOP_PX * DRAG_SLOP_PX
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn position_is_clamped_to_the_visible_screen() {
        assert_eq!(clamp_position([-1.0, 2.0]), [0.07, 0.92]);
    }

    #[test]
    fn dragged_position_stays_where_released_without_edge_snapping() {
        assert_eq!(clamp_position([0.20, 0.72]), [0.20, 0.72]);
        assert_eq!(clamp_position([0.80, 0.72]), [0.80, 0.72]);
        assert_eq!(clamp_position([0.80, 2.0]), [0.80, 0.92]);
    }

    #[test]
    fn hit_test_matches_the_visible_logical_ui_circle() {
        let center = [0.93, 0.50];
        assert!(inside_orb(center, center, [410.0, 900.0], DEFAULT_SIZE));
        assert!(inside_orb(
            center,
            [0.93 + 24.0 / 410.0, 0.50],
            [410.0, 900.0],
            DEFAULT_SIZE,
        ));
        assert!(!inside_orb(
            center,
            [0.93 + 26.0 / 410.0, 0.50],
            [410.0, 900.0],
            DEFAULT_SIZE,
        ));
    }

    #[test]
    fn a_short_tap_does_not_move_or_dirty_the_orb() {
        let mut orb = Orb {
            loaded: true,
            ..Orb::default()
        };
        let original = orb.position;
        assert!(orb.touch(
            7,
            TouchPhase::Started,
            original,
            [1080, 2400],
            [410.0, 900.0],
            true,
        ));
        assert!(orb.touch(
            7,
            TouchPhase::Moved,
            [0.934, 0.502],
            [1080, 2400],
            [410.0, 900.0],
            true,
        ));
        assert!(orb.touch(
            7,
            TouchPhase::Ended,
            [0.934, 0.502],
            [1080, 2400],
            [410.0, 900.0],
            true,
        ));
        assert_eq!(orb.position, original);
        assert!(!orb.dirty);
        assert!(orb.take_tap());
        assert!(!orb.take_tap());
    }

    #[test]
    fn a_drag_moves_the_orb_and_keeps_the_release_position() {
        let mut orb = Orb {
            loaded: true,
            ..Orb::default()
        };
        assert!(orb.touch(
            9,
            TouchPhase::Started,
            [0.93, 0.50],
            [1080, 2400],
            [410.0, 900.0],
            true,
        ));
        assert!(orb.touch(
            9,
            TouchPhase::Moved,
            [0.70, 0.72],
            [1080, 2400],
            [410.0, 900.0],
            true,
        ));
        assert!(orb.touch(
            9,
            TouchPhase::Ended,
            [0.70, 0.72],
            [1080, 2400],
            [410.0, 900.0],
            true,
        ));
        assert_eq!(orb.position, [0.70, 0.72]);
        assert!(orb.dirty);
        assert!(!orb.take_tap());
    }

    #[test]
    fn touches_outside_the_orb_are_not_consumed() {
        let mut orb = Orb::default();
        assert!(!orb.touch(
            11,
            TouchPhase::Started,
            [0.50, 0.50],
            [1080, 2400],
            [410.0, 900.0],
            true,
        ));
        assert!(!orb.touch(
            11,
            TouchPhase::Moved,
            [0.51, 0.51],
            [1080, 2400],
            [410.0, 900.0],
            true,
        ));
    }
    #[test]
    fn orb_size_is_clamped_and_marks_the_saved_state_dirty() {
        let mut orb = Orb::default();
        orb.set_size(100.0);
        assert_eq!(orb.size(), 72.0);
        assert!(orb.dirty);
        orb.set_size(20.0);
        assert_eq!(orb.size(), 34.0);
    }

    #[test]
    fn opacity_is_clamped_and_applied_to_the_orb_alpha() {
        assert_eq!(clamp_opacity(-1.0), 0.25);
        assert_eq!(clamp_opacity(2.0), 1.0);
        assert_eq!(with_opacity(0xFF123456, 0.5), 0x80123456);

        let mut orb = Orb::default();
        orb.set_opacity(0.6);
        assert!((orb.opacity() - 0.6).abs() < 0.001);
        assert!(orb.dirty);
    }
}
