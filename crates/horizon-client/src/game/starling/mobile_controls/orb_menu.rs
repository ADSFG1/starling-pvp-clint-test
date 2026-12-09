//! Three-column in-game menu opened by the Starling PvP orb.
//! This is deliberately a UI prototype: controls are labelled as previews until their
//! corresponding gameplay features are implemented and reviewed.
use horizon_client::{
    android_control_theme::{Face, Ui},
    hud::{HudAtlas, HudBatch},
};
use winit::event::TouchPhase;

const SECTIONS: [&str; 6] = ["Combat", "Visuals", "HUD", "Settings", "Debug", "Movement"];
const MOVEMENT: [&str; 1] = ["Flight"];
const COMBAT: [&str; 3] = ["Auto Totem", "Combat Hitboxes", "CPS Mode"];
const VISUALS: [&str; 4] = ["Night Vision", "Lower Fire", "Clear Water", "Clear Lava"];
const HUD: [&str; 5] = ["FPS", "Ping", "Coordinates", "Keystrokes", "Reach"];
const SETTINGS: [&str; 3] = ["Orb Size", "Opacity", "Position"];
const DEBUG: [&str; 2] = ["Diagnostics", "Export Report"];

fn options(section: usize) -> &'static [&'static str] {
    match section {
        0 => &COMBAT,
        1 => &VISUALS,
        2 => &HUD,
        3 => &SETTINGS,
        4 => &DEBUG,
        _ => &MOVEMENT,
    }
}

#[derive(Default)]
pub(super) struct Menu {
    pub open: bool,
    section: usize,
    option: usize,
    preview_enabled: bool,
    night_vision_enabled: bool,
    flight_enabled: bool,
    flight_allowed: bool,
    flight_change: Option<bool>,
    opacity_change: Option<f32>,
    active_touch: Option<(u64, [f32; 2], bool)>,
}

#[cfg_attr(not(target_os = "android"), allow(dead_code))]
impl Menu {
    pub(super) fn toggle(&mut self) {
        self.open = !self.open;
        self.active_touch = None;
    }

    pub(super) fn close(&mut self) {
        // Keep the current finger captured until its Ended/Cancelled event arrives.
        // Back/Escape or a screen transition can close the panel mid-gesture; dropping
        // ownership here would send the remaining movement to the game camera/controls.
        self.open = false;
    }

    pub(super) fn take_opacity_change(&mut self) -> Option<f32> {
        self.opacity_change.take()
    }

    pub(super) fn night_vision_enabled(&self) -> bool {
        self.night_vision_enabled
    }

    pub(super) fn set_flight_state(&mut self, enabled: bool, allowed: bool) {
        self.flight_enabled = enabled && allowed;
        self.flight_allowed = allowed;
    }

    pub(super) fn take_flight_change(&mut self) -> Option<bool> {
        self.flight_change.take()
    }

    pub(super) fn draw(&self, batch: &mut HudBatch, atlas: &HudAtlas, opacity: f32) {
        if !self.open {
            return;
        }

        let mut ui = Ui::mobile(atlas, batch, (0.0, 0.0));
        let (w, h) = (ui.w, ui.h);
        let x = w * 0.035;
        let y = h * 0.075;
        let panel_w = w * 0.93;
        let panel_h = h * 0.85;
        let header_h = (h * 0.14).clamp(48.0, 68.0);
        let body_y = y + header_h;
        let body_h = panel_h - header_h;
        let left_w = panel_w * 0.245;
        let middle_w = panel_w * 0.355;
        let right_w = panel_w - left_w - middle_w;
        let left_x = x;
        let middle_x = x + left_w;
        let right_x = middle_x + middle_w;

        // Opaque dark surface keeps the game visible around, but not through, the menu.
        ui.rounded(x, y, panel_w, panel_h, 18.0, 0xF20B1019);
        ui.stroke_rounded(x, y, panel_w, panel_h, 18.0, 1.5, 0xFFE2B85D);
        ui.rounded(x + 1.5, y + 1.5, panel_w - 3.0, header_h, 15.0, 0xFF151D2A);
        ui.fill(x + 1.5, y + header_h - 3.0, panel_w - 3.0, 4.0, 0xFF151D2A);

        let title_size = (h * 0.038).clamp(14.0, 19.0);
        let body_size = (h * 0.027)
            .clamp(10.0, 13.0)
            .min(((middle_w - 24.0) / 9.0).max(9.0));
        ui.text(
            Face::SemiBold,
            title_size,
            x + 18.0,
            y + 11.0,
            0xFFFFD985,
            "STARLING PVP",
        );
        ui.text(
            Face::Regular,
            body_size,
            x + 18.0,
            y + 34.0,
            0xFF9EACBF,
            "IN-GAME CONTROL PANEL  /  UI PREVIEW",
        );

        let close_x = x + panel_w - 42.0;
        let close_y = y + 10.0;
        ui.rounded(close_x, close_y, 30.0, 30.0, 9.0, 0xFF293344);
        ui.text(
            Face::SemiBold,
            16.0,
            close_x + 10.0,
            close_y + 5.0,
            0xFFE8EDF5,
            "×",
        );

        // Three distinct columns: navigation, options, and the selected option's settings.
        ui.fill(left_x + 1.0, body_y, left_w - 1.0, body_h - 1.0, 0xFF111925);
        ui.fill(middle_x, body_y, middle_w, body_h - 1.0, 0xFF0D1520);
        ui.fill(right_x, body_y, right_w - 1.0, body_h - 1.0, 0xFF121B28);
        ui.fill(middle_x, body_y, 1.0, body_h, 0xFF344154);
        ui.fill(right_x, body_y, 1.0, body_h, 0xFF344154);

        let inset = 10.0;
        ui.text(
            Face::SemiBold,
            body_size,
            left_x + inset,
            body_y + 10.0,
            0xFF9EACBF,
            "SECTIONS",
        );
        ui.text(
            Face::SemiBold,
            body_size,
            middle_x + inset,
            body_y + 10.0,
            0xFF9EACBF,
            "OPTIONS",
        );
        ui.text(
            Face::SemiBold,
            body_size,
            right_x + inset,
            body_y + 10.0,
            0xFF9EACBF,
            "SETTINGS",
        );

        let row_h = ((body_h - 42.0) / 6.0).clamp(34.0, 52.0);
        for (index, label) in SECTIONS.iter().enumerate() {
            let row_y = body_y + 31.0 + index as f32 * row_h;
            if index == self.section {
                ui.rounded(
                    left_x + 6.0,
                    row_y,
                    left_w - 12.0,
                    row_h - 5.0,
                    8.0,
                    0xFF3B3020,
                );
                ui.stroke_rounded(
                    left_x + 6.0,
                    row_y,
                    left_w - 12.0,
                    row_h - 5.0,
                    8.0,
                    1.0,
                    0xFFD9AC55,
                );
            }
            ui.text(
                if index == self.section {
                    Face::SemiBold
                } else {
                    Face::Medium
                },
                body_size,
                left_x + inset,
                row_y + (row_h - body_size * 1.45) * 0.5,
                if index == self.section {
                    0xFFFFD985
                } else {
                    0xFFD0D8E4
                },
                label,
            );
        }

        let current_options = options(self.section);
        for (index, label) in current_options.iter().enumerate() {
            let row_y = body_y + 31.0 + index as f32 * row_h;
            if index == self.option {
                ui.rounded(
                    middle_x + 6.0,
                    row_y,
                    middle_w - 12.0,
                    row_h - 5.0,
                    8.0,
                    0xFF26364A,
                );
                ui.stroke_rounded(
                    middle_x + 6.0,
                    row_y,
                    middle_w - 12.0,
                    row_h - 5.0,
                    8.0,
                    1.0,
                    0xFF7895B7,
                );
            }
            ui.text(
                if index == self.option {
                    Face::SemiBold
                } else {
                    Face::Medium
                },
                body_size,
                middle_x + inset,
                row_y + (row_h - body_size * 1.45) * 0.5,
                if index == self.option {
                    0xFFEAF1FA
                } else {
                    0xFFBAC6D5
                },
                label,
            );
        }

        let selected = current_options
            .get(self.option)
            .copied()
            .unwrap_or("Option");
        let detail_x = right_x + inset;
        let detail_w = (right_w - inset * 2.0).max(30.0);
        let detail_y = body_y + 42.0;
        ui.text(
            Face::SemiBold,
            (body_size + 2.0).min(16.0),
            detail_x,
            detail_y,
            0xFFFFD985,
            selected,
        );
        let is_night_vision = self.section == 1 && self.option == 0;
        let is_flight = self.section == 5 && self.option == 0;
        let is_live_feature = is_night_vision || is_flight;
        ui.rounded(detail_x, detail_y + 28.0, 62.0, 20.0, 7.0, 0xFF3B3020);
        ui.text(
            Face::SemiBold,
            9.0,
            detail_x + 12.0,
            detail_y + 33.0,
            0xFFFFD985,
            if is_live_feature {
                if is_flight && !self.flight_allowed {
                    "LOCKED"
                } else {
                    "LIVE"
                }
            } else {
                "PREVIEW"
            },
        );

        let switch_y = detail_y + 64.0;
        let is_opacity = self.section == 3 && self.option == 1;
        ui.rounded(detail_x, switch_y, detail_w, 44.0, 9.0, 0xFF202C3B);
        if is_opacity {
            ui.text(
                Face::Medium,
                body_size,
                detail_x + 9.0,
                switch_y + 5.0,
                0xFFE3EAF3,
                "Orb opacity",
            );
            let track_x = detail_x + 8.0;
            let track_w = (detail_w - 16.0).max(8.0);
            let track_y = switch_y + 30.0;
            let opacity = opacity.clamp(0.25, 1.0);
            ui.rounded(track_x, track_y, track_w, 5.0, 2.5, 0xFF465365);
            ui.rounded(
                track_x,
                track_y,
                track_w * ((opacity - 0.25) / 0.75),
                5.0,
                2.5,
                0xFFE2B85D,
            );
            let knob_x = track_x + track_w * ((opacity - 0.25) / 0.75);
            ui.rounded(knob_x - 6.0, track_y - 3.5, 12.0, 12.0, 6.0, 0xFFFFD985);
            let percent = format!("{:.0}%", opacity * 100.0);
            ui.text(
                Face::SemiBold,
                9.0,
                detail_x + detail_w - 34.0,
                switch_y + 5.0,
                0xFFFFD985,
                &percent,
            );
        } else {
            ui.text(
                Face::Medium,
                body_size,
                detail_x + 9.0,
                switch_y + 5.0,
                0xFFE3EAF3,
                if is_night_vision {
                    "Night Vision"
                } else if is_flight {
                    "Flight"
                } else {
                    "Preview switch"
                },
            );
            let enabled = if is_night_vision {
                self.night_vision_enabled
            } else if is_flight {
                self.flight_enabled
            } else {
                self.preview_enabled
            };
            let switch_label = if enabled { "ON" } else { "OFF" };
            let switch_color = if is_flight && !self.flight_allowed {
                0xFF343C49
            } else if enabled {
                0xFF94702F
            } else {
                0xFF465365
            };
            ui.rounded(
                detail_x + detail_w - 48.0,
                switch_y + 9.0,
                39.0,
                26.0,
                8.0,
                switch_color,
            );
            ui.text(
                Face::SemiBold,
                10.0,
                detail_x + detail_w - 37.0,
                switch_y + 15.0,
                0xFFFFFFFF,
                switch_label,
            );
        }

        ui.text(
            Face::Regular,
            body_size,
            detail_x,
            switch_y + 62.0,
            0xFF9EACBF,
            if is_opacity {
                "Tap the slider to adjust."
            } else if is_night_vision {
                "Boosts world lightmap locally."
            } else if is_flight && self.flight_allowed {
                "Uses the world flight permission."
            } else if is_flight {
                "Flight is disabled in this world."
            } else {
                "UI preview only."
            },
        );
        ui.text(
            Face::Regular,
            body_size,
            detail_x,
            switch_y + 82.0,
            0xFF9EACBF,
            if is_night_vision {
                "Client-side visual feature."
            } else if is_flight {
                "Server-authorized only."
            } else {
                "Gameplay feature is"
            },
        );
        ui.text(
            Face::Regular,
            body_size,
            detail_x,
            switch_y + 102.0,
            0xFF9EACBF,
            if is_night_vision {
                "Only changes world lighting."
            } else {
                "not connected yet."
            },
        );
        ui.text(
            Face::Regular,
            (body_size - 1.0).max(9.0),
            detail_x,
            y + panel_h - 27.0,
            0xFF718096,
            "Night Vision is live; other options are previews.",
        );

        ui.finish();
    }

    /// Consume touches while the menu is open so taps cannot leak through to game controls.
    pub(super) fn touch(
        &mut self,
        id: u64,
        phase: TouchPhase,
        point: [f32; 2],
        viewport: [f32; 2],
    ) -> bool {
        if !self.open {
            if let Some((finger, _, _)) = self.active_touch
                && finger == id
            {
                if matches!(phase, TouchPhase::Ended | TouchPhase::Cancelled) {
                    self.active_touch = None;
                }
                return true;
            }
            return false;
        }
        match phase {
            TouchPhase::Started => {
                if self.active_touch.is_some() {
                    return true;
                }
                if point[0] < 0.035 || point[0] > 0.965 || point[1] < 0.075 || point[1] > 0.925 {
                    self.open = false;
                }
                self.active_touch = Some((id, point, false));
                true
            }
            TouchPhase::Moved => {
                if let Some((finger, start, moved)) = self.active_touch
                    && finger == id
                {
                    let dx = point[0] - start[0];
                    let dy = point[1] - start[1];
                    self.active_touch = Some((finger, start, moved || dx * dx + dy * dy > 0.0004));
                }
                true
            }
            TouchPhase::Ended | TouchPhase::Cancelled => {
                if let Some((finger, _, moved)) = self.active_touch
                    && finger == id
                {
                    self.active_touch = None;
                    if phase == TouchPhase::Ended && !moved {
                        self.activate(point, viewport);
                    }
                }
                true
            }
        }
    }

    fn activate(&mut self, point: [f32; 2], viewport: [f32; 2]) {
        let x = point[0];
        let y = point[1];
        let w = viewport[0].max(1.0);
        let h = viewport[1].max(1.0);
        let close_left = 0.965 - 42.0 / w;
        let close_right = 0.965 - 12.0 / w;
        let close_top = 0.075 + 10.0 / h;
        let close_bottom = 0.075 + 40.0 / h;
        if x >= close_left && x <= close_right && y >= close_top && y <= close_bottom {
            self.open = false;
            return;
        }
        if y < 0.075 || y > 0.925 {
            return;
        }
        let header_h = (h * 0.14).clamp(48.0, 68.0);
        let body_h = h * 0.85 - header_h;
        let row_h = ((body_h - 42.0) / 6.0).clamp(34.0, 52.0);
        let row_start = 0.075 + header_h / h + 31.0 / h;
        let row_step = row_h / h;
        if x < 0.593 && y < row_start {
            return;
        }
        let row = ((y - row_start) / row_step).floor().max(0.0) as usize;
        if x < 0.263 {
            if row < SECTIONS.len() {
                self.section = row;
                self.option = 0;
                self.preview_enabled = false;
            }
        } else if x < 0.593 {
            if row < options(self.section).len() {
                self.option = row;
                self.preview_enabled = false;
            }
        } else {
            let switch_top = 0.075 + header_h / h + 42.0 / h + 64.0 / h;
            if y >= switch_top && y <= switch_top + 44.0 / h {
                if self.section == 3 && self.option == 1 {
                    let track_left = 0.593 + 18.0 / w;
                    let track_right = 0.965 - 18.0 / w;
                    let ratio =
                        ((x - track_left) / (track_right - track_left).max(0.001)).clamp(0.0, 1.0);
                    self.opacity_change = Some(0.25 + ratio * 0.75);
                } else if self.section == 1 && self.option == 0 {
                    self.night_vision_enabled = !self.night_vision_enabled;
                    self.preview_enabled = self.night_vision_enabled;
                } else if self.section == 5 && self.option == 0 && self.flight_allowed {
                    self.flight_enabled = !self.flight_enabled;
                    self.flight_change = Some(self.flight_enabled);
                } else {
                    self.preview_enabled = !self.preview_enabled;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tap(menu: &mut Menu, id: u64, point: [f32; 2], viewport: [f32; 2]) {
        assert!(menu.touch(id, TouchPhase::Started, point, viewport));
        assert!(menu.touch(id, TouchPhase::Ended, point, viewport));
    }

    #[test]
    fn section_and_option_taps_update_the_selection() {
        let mut menu = Menu {
            open: true,
            ..Menu::default()
        };
        let viewport = [410.0, 900.0];
        let h: f32 = viewport[1];
        let header_h = (h * 0.14).clamp(48.0, 68.0);
        let row_h = ((h * 0.85 - header_h - 42.0) / 6.0).clamp(34.0, 52.0);
        let row_start = 0.075 + header_h / h + 31.0 / h;
        let row_step = row_h / h;

        tap(&mut menu, 1, [0.15, row_start + row_step * 1.5], viewport);
        assert_eq!(menu.section, 1);
        assert_eq!(menu.option, 0);

        tap(&mut menu, 2, [0.40, row_start + row_step * 2.5], viewport);
        assert_eq!(menu.option, 2);
    }

    #[test]
    fn preview_switch_responds_only_to_its_visible_hit_area() {
        let mut menu = Menu {
            open: true,
            ..Menu::default()
        };
        let viewport = [410.0, 900.0];
        let h: f32 = viewport[1];
        let header_h = (h * 0.14).clamp(48.0, 68.0);
        let switch_top = 0.075 + header_h / h + 42.0 / h + 64.0 / h;
        tap(&mut menu, 3, [0.75, switch_top + 20.0 / h], viewport);
        assert!(menu.preview_enabled);
        tap(&mut menu, 4, [0.75, switch_top + 20.0 / h], viewport);
        assert!(!menu.preview_enabled);
    }

    #[test]
    fn flight_switch_requests_only_when_world_allows_flight() {
        let mut menu = Menu {
            open: true,
            section: 5,
            option: 0,
            ..Menu::default()
        };
        let viewport = [410.0, 900.0];
        let h: f32 = viewport[1];
        let header_h = (h * 0.14).clamp(48.0, 68.0);
        let switch_top = 0.075 + header_h / h + 42.0 / h + 64.0 / h;
        let point = [0.75, switch_top + 20.0 / h];

        tap(&mut menu, 10, point, viewport);
        assert_eq!(menu.take_flight_change(), None);

        menu.set_flight_state(false, true);
        tap(&mut menu, 11, point, viewport);
        assert_eq!(menu.take_flight_change(), Some(true));
        assert!(menu.flight_enabled);
    }

    #[test]
    fn night_vision_switch_changes_live_feature_state() {
        let mut menu = Menu {
            open: true,
            section: 1,
            option: 0,
            ..Menu::default()
        };
        let viewport = [410.0, 900.0];
        let h: f32 = viewport[1];
        let header_h = (h * 0.14).clamp(48.0, 68.0);
        let switch_top = 0.075 + header_h / h + 42.0 / h + 64.0 / h;
        let point = [0.75, switch_top + 20.0 / h];

        assert!(!menu.night_vision_enabled());
        tap(&mut menu, 5, point, viewport);
        assert!(menu.night_vision_enabled());
        tap(&mut menu, 6, point, viewport);
        assert!(!menu.night_vision_enabled());
    }

    #[test]
    fn outside_tap_closes_menu_and_keeps_that_finger_captured() {
        let mut menu = Menu {
            open: true,
            ..Menu::default()
        };
        let viewport = [410.0, 900.0];
        assert!(menu.touch(8, TouchPhase::Started, [0.01, 0.50], viewport));
        assert!(!menu.open);
        assert!(menu.touch(8, TouchPhase::Moved, [0.02, 0.50], viewport));
        assert!(menu.touch(8, TouchPhase::Ended, [0.02, 0.50], viewport));
        assert!(!menu.touch(9, TouchPhase::Started, [0.02, 0.50], viewport));
    }

    #[test]
    fn menu_keeps_the_first_finger_as_touch_owner() {
        let mut menu = Menu {
            open: true,
            ..Menu::default()
        };
        let viewport = [410.0, 900.0];
        let h: f32 = viewport[1];
        let header_h = (h * 0.14).clamp(48.0, 68.0);
        let switch_top = 0.075 + header_h / h + 42.0 / h + 64.0 / h;
        let switch_point = [0.75, switch_top + 20.0 / h];

        assert!(menu.touch(1, TouchPhase::Started, [0.15, 0.21], viewport));
        assert!(menu.touch(2, TouchPhase::Started, switch_point, viewport));
        assert!(menu.touch(2, TouchPhase::Ended, switch_point, viewport));
        assert!(!menu.preview_enabled);

        assert!(menu.touch(1, TouchPhase::Ended, [0.15, 0.21], viewport));
        assert_eq!(menu.section, 0);
    }

    #[test]
    fn close_button_hit_area_scales_with_portrait_width() {
        let mut menu = Menu {
            open: true,
            ..Menu::default()
        };
        let viewport = [400.0, 800.0];
        let point = [0.965 - 27.0 / viewport[0], 0.075 + 25.0 / viewport[1]];
        tap(&mut menu, 10, point, viewport);
        assert!(!menu.open);
    }

    #[test]
    fn orb_tap_opens_menu_and_menu_touch_selects_section() {
        use crate::starling_orb::Orb;

        let mut orb = Orb::default();
        let mut menu = Menu::default();
        let viewport_pixels = [1080, 2400];
        let logical_size = [410.0, 900.0];
        let orb_center = [0.93, 0.50];

        // Follow the same tap -> take_tap -> toggle sequence used by mobile_touch.
        assert!(orb.touch(
            77,
            TouchPhase::Started,
            orb_center,
            viewport_pixels,
            logical_size,
            true,
        ));
        assert!(orb.touch(
            77,
            TouchPhase::Ended,
            orb_center,
            viewport_pixels,
            logical_size,
            true,
        ));
        if orb.take_tap() {
            menu.toggle();
        }
        assert!(menu.open, "tapping the in-game orb must open its menu");

        // Then send a real menu touch through the menu hit-testing state machine.
        let h = logical_size[1];
        let header_h = (h * 0.14).clamp(48.0, 68.0);
        let row_h = ((h * 0.85 - header_h - 42.0) / 6.0).clamp(34.0, 52.0);
        let row_start = 0.075 + header_h / h + 31.0 / h;
        let visuals_row = row_start + row_h / h * 1.5;
        tap(&mut menu, 78, [0.15, visuals_row], logical_size);
        assert_eq!(menu.section, 1, "a menu tap must select Visuals");

        // The close button must also remain reachable after opening from the orb.
        let close_point = [
            0.965 - 27.0 / logical_size[0],
            0.075 + 25.0 / logical_size[1],
        ];
        tap(&mut menu, 79, close_point, logical_size);
        assert!(!menu.open, "the menu close button must close the panel");
    }
    #[test]
    fn closing_menu_mid_gesture_keeps_the_active_finger_captured() {
        let mut menu = Menu {
            open: true,
            ..Menu::default()
        };
        let viewport = [410.0, 900.0];

        assert!(menu.touch(21, TouchPhase::Started, [0.20, 0.30], viewport));
        menu.close();
        assert!(!menu.open);

        // The same finger must not leak its remaining gesture into gameplay.
        assert!(menu.touch(21, TouchPhase::Moved, [0.24, 0.34], viewport));
        assert!(menu.touch(21, TouchPhase::Ended, [0.24, 0.34], viewport));

        // Once released, a new finger is no longer captured by the closed menu.
        assert!(!menu.touch(22, TouchPhase::Started, [0.20, 0.30], viewport));
    }
    #[test]
    fn settings_opacity_slider_emits_a_clamped_live_value() {
        let mut menu = Menu {
            open: true,
            ..Menu::default()
        };
        let viewport = [410.0, 900.0];
        let h: f32 = viewport[1];
        let header_h = (h * 0.14).clamp(48.0, 68.0);
        let row_h = ((h * 0.85 - header_h - 42.0) / 6.0).clamp(34.0, 52.0);
        let row_start = 0.075 + header_h / h + 31.0 / h;
        let row_step = row_h / h;

        tap(&mut menu, 31, [0.15, row_start + row_step * 3.5], viewport);
        assert_eq!(menu.section, 3, "Settings section must be selectable");
        tap(&mut menu, 32, [0.40, row_start + row_step * 1.5], viewport);
        assert_eq!(menu.option, 1, "Opacity option must be selectable");

        let switch_top = 0.075 + header_h / h + 42.0 / h + 64.0 / h;
        tap(&mut menu, 33, [0.95, switch_top + 20.0 / h], viewport);
        assert_eq!(menu.take_opacity_change(), Some(1.0));
        tap(&mut menu, 34, [0.60, switch_top + 20.0 / h], viewport);
        assert_eq!(menu.take_opacity_change(), Some(0.25));
    }
}
