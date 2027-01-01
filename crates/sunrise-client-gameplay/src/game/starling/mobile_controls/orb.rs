//! Starling's in-game floating PvP orb. It is part of the game HUD, not an Android system overlay.
use sunrise_client::{
    android_control_theme::{Face, Ui},
    hud::{HudAtlas, HudBatch},
};
use winit::event::TouchPhase;

const DEFAULT_POSITION: [f32; 2] = [0.93, 0.50];
const DEFAULT_SIZE: f32 = 50.0;
const DRAG_SLOP_PX: f32 = 10.0;

#[derive(Debug)]
pub(super) struct Orb {
    position: [f32; 2],
    finger: Option<u64>,
    start: [f32; 2],
    origin: [f32; 2],
    dragged: bool,
    clicked: bool,
}

impl Default for Orb {
    fn default() -> Self {
        Self {
            position: DEFAULT_POSITION,
            finger: None,
            start: [0.0; 2],
            origin: DEFAULT_POSITION,
            dragged: false,
            clicked: false,
        }
    }
}

impl Orb {
    /// Draw the floating button in the same HUD pass as Android's touch controls.
    pub(super) fn draw(&self, batch: &mut HudBatch, atlas: &HudAtlas) {
        let mut ui = Ui::mobile(atlas, batch, (0.0, 0.0));
        let cx = self.position[0] * ui.w;
        let cy = self.position[1] * ui.h;
        let side = DEFAULT_SIZE;
        let half = side * 0.5;

        ui.rounded(cx - half, cy - half, side, side, half, 0xFF10141C);
        ui.stroke_rounded(cx - half, cy - half, side, side, half, 2.0, 0xFFE8C46A);
        ui.rounded(cx - 22.5, cy - 22.5, 45.0, 45.0, 22.5, 0xFFBFC7D2);
        ui.stroke_rounded(cx - 20.0, cy - 20.0, 40.0, 40.0, 20.0, 1.0, 0xFFF7E7BE);
        ui.rounded(cx - 18.0, cy - 18.0, 36.0, 36.0, 18.0, 0xFFC99A3C);
        ui.stroke_rounded(cx - 15.5, cy - 15.5, 31.0, 31.0, 15.5, 1.2, 0xFFFFE4A0);
        ui.text(Face::SemiBold, 22.0, cx - 5.0, cy - 13.0, 0xFF241A0B, "S");
        ui.finish();
    }

    /// Capture only touches that start on the orb; all other input remains with the game.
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
                        self.clicked = true;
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
            || !inside_orb(self.position, point, logical_size)
        {
            return false;
        }

        self.finger = Some(id);
        self.start = point;
        self.origin = self.position;
        self.dragged = false;
        self.clicked = false;
        true
    }

    /// Consume a completed tap; a drag or cancelled touch never activates the button.
    pub(super) fn take_clicked(&mut self) -> bool {
        std::mem::take(&mut self.clicked)
    }
}

fn clamp_position(position: [f32; 2]) -> [f32; 2] {
    [position[0].clamp(0.07, 0.93), position[1].clamp(0.08, 0.92)]
}

fn inside_orb(center: [f32; 2], point: [f32; 2], logical_size: [f32; 2]) -> bool {
    let dx = (point[0] - center[0]) * logical_size[0].max(1.0);
    let dy = (point[1] - center[1]) * logical_size[1].max(1.0);
    dx * dx + dy * dy <= (DEFAULT_SIZE * 0.5).powi(2)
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
    fn hit_test_matches_the_visible_circle() {
        let center = [0.93, 0.50];
        assert!(inside_orb(center, center, [410.0, 900.0]));
        assert!(inside_orb(center, [0.93 + 24.0 / 410.0, 0.50], [410.0, 900.0]));
        assert!(!inside_orb(center, [0.93 + 26.0 / 410.0, 0.50], [410.0, 900.0]));
    }

    #[test]
    fn touches_outside_the_orb_are_not_consumed() {
        let mut orb = Orb::default();
        assert!(!orb.touch(11, TouchPhase::Started, [0.50, 0.50], [1080, 2400], [410.0, 900.0], true));
    }
}
