//! Three-column in-game menu opened by the Starling PvP orb.
use horizon_client::{
    android_control_theme::{Face, Ui},
    hud::{HudAtlas, HudBatch},
    pvp::{Colour, Opt, Pvp},
};
use winit::event::TouchPhase;

const SECTIONS: [&str; 5] = ["Combat", "Visuals", "HUD", "Settings", "Debug"];
const COMBAT: [&str; 1] = ["Combat Hitboxes"];
const VISUALS: [&str; 2] = ["Night Vision", "Clear"];
const HUD: [&str; 6] = ["FPS", "Ping", "Coordinates", "Keystrokes", "Reach", "CPS"];
const SETTINGS: [&str; 3] = ["Orb Size", "Opacity", "Position"];
const DEBUG: [&str; 2] = ["Diagnostics", "Export Report"];

fn options(section: usize) -> &'static [&'static str] {
    match section {
        0 => &COMBAT,
        1 => &VISUALS,
        2 => &HUD,
        3 => &SETTINGS,
        _ => &DEBUG,
    }
}

fn detail_row_count(section: usize, option: usize) -> usize {
    match (section, option) {
        (1, 1) => 3,
        (2, 0) => 6,
        (2, 5) => 7,
        _ => 1,
    }
}

fn detail_row_height(viewport_h: f32, section: usize, option: usize) -> f32 {
    let count = detail_row_count(section, option) as f32;
    let header_h = (viewport_h * 0.14).clamp(48.0, 68.0);
    let available = (viewport_h * 0.85 - header_h - 132.0).max(0.0);
    ((available - 5.0 * (count - 1.0)) / count).clamp(24.0, 45.0)
}

#[derive(Clone, Copy, Debug)]
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub(super) enum Action {
    PvpOption(Opt),
    NightVision(bool),
    CpsSource,
    FpsColour,
    CpsColour,
    FpsBackground,
    CpsBackground,
    FpsOpacity,
    CpsOpacity,
    FpsLabel,
    CpsLabel,
    FpsSize,
    CpsSize,
    CloseMenu,
    OrbOpacity(f32),
    OrbSize(f32),
    ToggleHitboxes,
    ExportDiagnostics,
}

#[derive(Default)]
pub(super) struct Menu {
    pub open: bool,
    section: usize,
    option: usize,
    night_vision_enabled: bool,
    action: Option<Action>,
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
        self.open = false;
    }

    pub(super) fn night_vision_enabled(&self) -> bool {
        self.night_vision_enabled
    }

    pub(super) fn set_night_vision_state(&mut self, enabled: bool) {
        self.night_vision_enabled = enabled;
    }

    pub(super) fn take_action(&mut self) -> Option<Action> {
        self.action.take()
    }

    fn queue(&mut self, action: Action) {
        self.action = Some(action);
    }

    pub(super) fn draw(
        &self,
        batch: &mut HudBatch,
        atlas: &HudAtlas,
        pvp: &Pvp,
        opacity: f32,
        orb_size: f32,
        report_status: &str,
    ) {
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
        let inset = 10.0;
        let title_size = (h * 0.038).clamp(14.0, 19.0);
        let body_size = (h * 0.027)
            .clamp(10.0, 13.0)
            .min(((middle_w - 24.0) / 9.0).max(9.0));

        ui.rounded(x, y, panel_w, panel_h, 18.0, 0xF20B1019);
        ui.stroke_rounded(x, y, panel_w, panel_h, 18.0, 1.5, 0xFF61C7E8);
        ui.rounded(x + 1.5, y + 1.5, panel_w - 3.0, header_h, 15.0, 0xFF151D2A);
        ui.fill(x + 1.5, y + header_h - 3.0, panel_w - 3.0, 4.0, 0xFF151D2A);
        ui.text(
            Face::SemiBold,
            title_size,
            x + 18.0,
            y + 11.0,
            0xFF79D8F2,
            "STARLING PVP",
        );
        ui.text(
            Face::Regular,
            body_size,
            x + 18.0,
            y + 34.0,
            0xFF9EACBF,
            "IN-GAME CONTROL PANEL",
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

        ui.fill(left_x + 1.0, body_y, left_w - 1.0, body_h - 1.0, 0xFF111925);
        ui.fill(middle_x, body_y, middle_w, body_h - 1.0, 0xFF0D1520);
        ui.fill(right_x, body_y, right_w - 1.0, body_h - 1.0, 0xFF121B28);
        ui.fill(middle_x, body_y, 1.0, body_h, 0xFF344154);
        ui.fill(right_x, body_y, 1.0, body_h, 0xFF344154);

        for (heading_x, heading) in [
            (left_x + inset, "SECTIONS"),
            (middle_x + inset, "OPTIONS"),
            (right_x + inset, "SETTINGS"),
        ] {
            ui.text(
                Face::SemiBold,
                body_size,
                heading_x,
                body_y + 10.0,
                0xFF9EACBF,
                heading,
            );
        }

        let nav_row_h = ((body_h - 42.0) / SECTIONS.len() as f32).clamp(34.0, 52.0);
        for (index, label) in SECTIONS.iter().enumerate() {
            let row_y = body_y + 31.0 + index as f32 * nav_row_h;
            if index == self.section {
                ui.rounded(
                    left_x + 6.0,
                    row_y,
                    left_w - 12.0,
                    nav_row_h - 5.0,
                    8.0,
                    0xFF1B3543,
                );
                ui.stroke_rounded(
                    left_x + 6.0,
                    row_y,
                    left_w - 12.0,
                    nav_row_h - 5.0,
                    8.0,
                    1.0,
                    0xFF61C7E8,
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
                row_y + (nav_row_h - body_size * 1.45) * 0.5,
                if index == self.section {
                    0xFF79D8F2
                } else {
                    0xFFD0D8E4
                },
                label,
            );
        }

        let option_row_h = ((body_h - 42.0) / 6.0).clamp(34.0, 52.0);
        let current_options = options(self.section);
        for (index, label) in current_options.iter().enumerate() {
            let row_y = body_y + 31.0 + index as f32 * option_row_h;
            if index == self.option {
                ui.rounded(
                    middle_x + 6.0,
                    row_y,
                    middle_w - 12.0,
                    option_row_h - 5.0,
                    8.0,
                    0xFF26364A,
                );
                ui.stroke_rounded(
                    middle_x + 6.0,
                    row_y,
                    middle_w - 12.0,
                    option_row_h - 5.0,
                    8.0,
                    1.0,
                    0xFF61C7E8,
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
                row_y + (option_row_h - body_size * 1.45) * 0.5,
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
            0xFF79D8F2,
            selected,
        );
        let row_y = detail_y + 58.0;
        let row_h = detail_row_height(h, self.section, self.option);
        macro_rules! draw_row {
            ($index:expr, $label:expr, $value:expr, $enabled:expr $(,)?) => {{
                let ry = row_y + $index as f32 * (row_h + 5.0);
                ui.rounded(detail_x, ry, detail_w, row_h, 8.0, 0xFF1B2A36);
                ui.text(
                    Face::Medium,
                    body_size.min(11.0),
                    detail_x + 7.0,
                    ry + 6.0,
                    0xFFE3EAF3,
                    $label,
                );
                let color = match $enabled {
                    Some(true) => 0xFF79D8F2,
                    Some(false) => 0xFF9EACBF,
                    None => 0xFFB8C6D9,
                };
                ui.text(
                    Face::SemiBold,
                    9.5,
                    detail_x + 7.0,
                    ry + 25.0,
                    color,
                    $value,
                );
            }};
        }

        match (self.section, self.option) {
            (0, 0) => draw_row!(0, "Entity hitboxes", "Toggle game hitboxes", None),
            (1, 0) => draw_row!(
                0,
                "Night Vision",
                if self.night_vision_enabled {
                    "ON"
                } else {
                    "OFF"
                },
                Some(self.night_vision_enabled),
            ),
            (1, 1) => {
                draw_row!(
                    0,
                    "Clear Water",
                    if pvp.tweaks.clear_water { "ON" } else { "OFF" },
                    Some(pvp.tweaks.clear_water),
                );
                draw_row!(
                    1,
                    "Clear Lava",
                    if pvp.tweaks.clear_lava { "ON" } else { "OFF" },
                    Some(pvp.tweaks.clear_lava),
                );
                draw_row!(
                    2,
                    "Lower Fire",
                    &format!("{}%", pvp.tweaks.fire_lower),
                    None,
                );
            }
            (2, 0) => {
                draw_row!(
                    0,
                    "FPS counter",
                    if pvp.hud.fps { "ON" } else { "OFF" },
                    Some(pvp.hud.fps),
                );
                draw_row!(
                    1,
                    "Text colour",
                    &pvp.hud
                        .fps_text_colour
                        .map_or_else(|| "Global".into(), Colour::label),
                    None,
                );
                draw_row!(
                    2,
                    "Background",
                    &override_label(pvp.hud.fps_background),
                    pvp.hud.fps_background,
                );
                draw_row!(
                    3,
                    "Background opacity",
                    &format!("{}%", pvp.hud.fps_opacity.unwrap_or(pvp.hud.opacity)),
                    None,
                );
                draw_row!(4, "Label", &pvp.hud_fps_label, None);
                draw_row!(
                    5,
                    "Widget size",
                    &format!(
                        "{}%",
                        pvp.layout.get(horizon_client::pvp_hud::WidgetId::Fps).scale
                    ),
                    None,
                );
            }
            (2, 1) => draw_row!(
                0,
                "Ping",
                if pvp.hud.ping { "ON" } else { "OFF" },
                Some(pvp.hud.ping),
            ),
            (2, 2) => draw_row!(
                0,
                "Coordinates",
                if pvp.hud.coords { "ON" } else { "OFF" },
                Some(pvp.hud.coords),
            ),
            (2, 3) => draw_row!(
                0,
                "Keystrokes",
                if pvp.hud.keys { "ON" } else { "OFF" },
                Some(pvp.hud.keys),
            ),
            (2, 4) => draw_row!(
                0,
                "Reach",
                if pvp.hud.reach { "ON" } else { "OFF" },
                Some(pvp.hud.reach),
            ),
            (2, 5) => {
                draw_row!(
                    0,
                    "CPS counter",
                    if pvp.hud.cps { "ON" } else { "OFF" },
                    Some(pvp.hud.cps),
                );
                draw_row!(1, "Click source", pvp.hud.cps_source.label(), None);
                draw_row!(
                    2,
                    "Text colour",
                    &pvp.hud
                        .cps_text_colour
                        .map_or_else(|| "Global".into(), Colour::label),
                    None,
                );
                draw_row!(
                    3,
                    "Background",
                    &override_label(pvp.hud.cps_background),
                    pvp.hud.cps_background,
                );
                draw_row!(
                    4,
                    "Background opacity",
                    &format!("{}%", pvp.hud.cps_opacity.unwrap_or(pvp.hud.opacity)),
                    None,
                );
                draw_row!(5, "Label", &pvp.hud_cps_label, None);
                draw_row!(
                    6,
                    "Widget size",
                    &format!(
                        "{}%",
                        pvp.layout.get(horizon_client::pvp_hud::WidgetId::Cps).scale
                    ),
                    None,
                );
            }
            (3, 0) => draw_slider(
                &mut ui, detail_x, row_y, detail_w, "Orb size", orb_size, 34.0, 72.0,
            ),
            (3, 1) => draw_slider(
                &mut ui,
                detail_x,
                row_y,
                detail_w,
                "Orb opacity",
                opacity,
                0.25,
                1.0,
            ),
            (3, 2) => draw_row!(0, "Position", "Tap to move the orb", None),
            (4, 0) => {
                draw_row!(0, "Diagnostics", "Tap to export a diagnostic report", None);
                ui.text(
                    Face::Medium,
                    body_size.min(11.0),
                    detail_x + 3.0,
                    row_y + 55.0,
                    0xFF79D8F2,
                    report_status,
                );
            }
            (4, 1) => {
                draw_row!(0, "Export Report", "Tap here to create a report", None);
                ui.text(
                    Face::Medium,
                    body_size.min(11.0),
                    detail_x + 3.0,
                    row_y + 55.0,
                    0xFF79D8F2,
                    report_status,
                );
            }
            _ => {}
        }

        ui.text(
            Face::Regular,
            (body_size - 1.0).max(9.0),
            detail_x,
            y + panel_h - 27.0,
            0xFF718096,
            "Flight and Auto Totem are postponed.",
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
        // Hit-test against the exact rectangles used by draw(). The old normalized
        // row division ignored the 5 px visual gaps, so a tap near one card could
        // activate the next card underneath it.
        let panel_x = w * 0.035;
        let panel_y = h * 0.075;
        let panel_w = w * 0.93;
        let panel_h = h * 0.85;
        let header_h = (h * 0.14).clamp(48.0, 68.0);
        let body_y = panel_y + header_h;
        let body_h = panel_h - header_h;
        let left_w = panel_w * 0.245;
        let middle_w = panel_w * 0.355;
        let middle_x = panel_x + left_w;
        let right_x = middle_x + middle_w;
        let right_w = panel_w - left_w - middle_w;
        let px = x * w;
        let py = y * h;

        let close_x = panel_x + panel_w - 42.0;
        let close_y = panel_y + 10.0;
        if px >= close_x && px <= close_x + 30.0 && py >= close_y && py <= close_y + 30.0 {
            self.open = false;
            return;
        }
        if px < panel_x || px > panel_x + panel_w || py < panel_y || py > panel_y + panel_h {
            return;
        }
        if py < body_y {
            return;
        }

        let nav_row_h = ((body_h - 42.0) / SECTIONS.len() as f32).clamp(34.0, 52.0);
        let option_row_h = ((body_h - 42.0) / 6.0).clamp(34.0, 52.0);
        let nav_x = panel_x + 6.0;
        let nav_w = left_w - 12.0;
        let middle_left = middle_x + 6.0;
        let middle_hit_w = middle_w - 12.0;
        let nav_y = body_y + 31.0;

        if px >= nav_x && px <= nav_x + nav_w {
            if let Some(row) = hit_row(py, nav_y, nav_row_h, 0.0, nav_row_h - 5.0, SECTIONS.len()) {
                self.section = row;
                self.option = 0;
            }
            return;
        }
        if px >= middle_left && px <= middle_left + middle_hit_w {
            if let Some(row) = hit_row(
                py,
                nav_y,
                option_row_h,
                0.0,
                option_row_h - 5.0,
                options(self.section).len(),
            ) {
                self.option = row;
            }
            return;
        }
        if px < right_x || px > right_x + right_w {
            return;
        }

        let detail_x = right_x + 10.0;
        let detail_w = (right_w - 20.0).max(30.0);
        let detail_y = body_y + 42.0;
        let row_y = detail_y + 58.0;
        let row_h = detail_row_height(h, self.section, self.option);
        let row_count = detail_row_count(self.section, self.option);
        let row = hit_row(py, row_y, row_h, 5.0, row_h, row_count);
        let slider_ratio = ((px - (detail_x + 8.0))
            / (detail_w - 16.0).max(1.0))
        .clamp(0.0, 1.0);
        let Some(row) = row else {
            return;
        };
        match (self.section, self.option, row) {
            (0, 0, 0) => self.queue(Action::ToggleHitboxes),
            (1, 0, 0) => {
                self.night_vision_enabled = !self.night_vision_enabled;
                self.queue(Action::NightVision(self.night_vision_enabled));
            }
            (1, 1, 0) => self.queue(Action::PvpOption(Opt::ClearWater)),
            (1, 1, 1) => self.queue(Action::PvpOption(Opt::ClearLava)),
            (1, 1, 2) => self.queue(Action::PvpOption(Opt::FireLower)),
            (2, 0, 0) => self.queue(Action::PvpOption(Opt::HudFps)),
            (2, 0, 1) => self.queue(Action::FpsColour),
            (2, 0, 2) => self.queue(Action::FpsBackground),
            (2, 0, 3) => self.queue(Action::FpsOpacity),
            (2, 0, 4) => self.queue(Action::FpsLabel),
            (2, 0, 5) => self.queue(Action::FpsSize),
            (2, 1, 0) => self.queue(Action::PvpOption(Opt::HudPing)),
            (2, 2, 0) => self.queue(Action::PvpOption(Opt::HudCoords)),
            (2, 3, 0) => self.queue(Action::PvpOption(Opt::HudKeys)),
            (2, 4, 0) => self.queue(Action::PvpOption(Opt::HudReach)),
            (2, 5, 0) => self.queue(Action::PvpOption(Opt::HudCps)),
            (2, 5, 1) => self.queue(Action::CpsSource),
            (2, 5, 2) => self.queue(Action::CpsColour),
            (2, 5, 3) => self.queue(Action::CpsBackground),
            (2, 5, 4) => self.queue(Action::CpsOpacity),
            (2, 5, 5) => self.queue(Action::CpsLabel),
            (2, 5, 6) => self.queue(Action::CpsSize),
            (3, 0, 0) => self.queue(Action::OrbSize(34.0 + slider_ratio * 38.0)),
            (3, 1, 0) => self.queue(Action::OrbOpacity(0.25 + slider_ratio * 0.75)),
            (3, 2, 0) => self.queue(Action::CloseMenu),
            (4, 0, 0) | (4, 1, 0) => self.queue(Action::ExportDiagnostics),
            _ => {}
        }
    }
}


/// Return a row only when the touch lands inside its visible card, never in the gap.
fn hit_row(point_y: f32, start_y: f32, height: f32, gap: f32, card_height: f32, count: usize) -> Option<usize> {
    if count == 0 || height <= 0.0 {
        return None;
    }
    (0..count).find(|index| {
        let top = start_y + *index as f32 * (height + gap);
        point_y >= top && point_y <= top + card_height
    })
}

fn override_label(value: Option<bool>) -> String {
    match value {
        None => "Global".into(),
        Some(true) => "ON".into(),
        Some(false) => "OFF".into(),
    }
}

fn draw_slider(
    ui: &mut Ui<'_>,
    x: f32,
    y: f32,
    w: f32,
    label: &str,
    value: f32,
    minimum: f32,
    maximum: f32,
) {
    ui.rounded(x, y, w, 45.0, 8.0, 0xFF1B2A36);
    ui.text(Face::Medium, 10.0, x + 7.0, y + 6.0, 0xFFE3EAF3, label);
    let track_x = x + 8.0;
    let track_w = (w - 16.0).max(8.0);
    let track_y = y + 31.0;
    let ratio = ((value - minimum) / (maximum - minimum)).clamp(0.0, 1.0);
    ui.rounded(track_x, track_y, track_w, 5.0, 2.5, 0xFF465365);
    ui.rounded(track_x, track_y, track_w * ratio, 5.0, 2.5, 0xFF61C7E8);
    let knob_x = track_x + track_w * ratio;
    ui.rounded(knob_x - 6.0, track_y - 3.5, 12.0, 12.0, 6.0, 0xFF79D8F2);
    let shown = if maximum <= 1.0 {
        format!("{:.0}%", value * 100.0)
    } else {
        format!("{value:.0}")
    };
    ui.text(
        Face::SemiBold,
        9.0,
        x + w - 36.0,
        y + 6.0,
        0xFF79D8F2,
        &shown,
    );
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
        let body_h = h * 0.85 - header_h;
        let nav_row_h = ((body_h - 42.0) / SECTIONS.len() as f32).clamp(34.0, 52.0);
        let nav_start = 0.075 + header_h / h + 31.0 / h;
        tap(
            &mut menu,
            1,
            [0.15, nav_start + nav_row_h / h * 1.5],
            viewport,
        );
        assert_eq!(menu.section, 1);
        assert_eq!(menu.option, 0);

        let option_row_h = ((body_h - 42.0) / 6.0).clamp(34.0, 52.0);
        tap(
            &mut menu,
            2,
            [0.40, nav_start + option_row_h / h * 1.5],
            viewport,
        );
        assert_eq!(menu.option, 1);
    }

    #[test]
    fn taps_in_visual_gaps_do_not_activate_the_next_row() {
        let mut menu = Menu {
            open: true,
            section: 2,
            option: 5,
            ..Menu::default()
        };
        let viewport = [410.0, 900.0];
        let h = viewport[1];
        let row_h = detail_row_height(h, 2, 5);
        let header_h = (h * 0.14).clamp(48.0, 68.0);
        let row_start = 0.075 * h + header_h + 42.0 + 58.0;

        tap(
            &mut menu,
            4,
            [0.75, (row_start + row_h + 2.0) / h],
            viewport,
        );
        assert!(menu.take_action().is_none());
    }

    #[test]
    fn second_detail_row_uses_its_own_visible_card() {
        let mut menu = Menu {
            open: true,
            section: 2,
            option: 5,
            ..Menu::default()
        };
        let viewport = [410.0, 900.0];
        let h = viewport[1];
        let row_h = detail_row_height(h, 2, 5);
        let header_h = (h * 0.14).clamp(48.0, 68.0);
        let row_start = 0.075 * h + header_h + 42.0 + 58.0;

        tap(
            &mut menu,
            5,
            [0.75, (row_start + row_h + 5.0 + row_h * 0.5) / h],
            viewport,
        );
        assert!(matches!(menu.take_action(), Some(Action::CpsSource)));
    }

    #[test]
    fn selecting_clear_suboption_queues_a_real_game_setting() {
        let mut menu = Menu {
            open: true,
            section: 1,
            option: 1,
            ..Menu::default()
        };
        let viewport = [410.0, 900.0];
        let h: f32 = viewport[1];
        let header_h = (h * 0.14).clamp(48.0, 68.0);
        let control_start = 0.075 + header_h / h + 42.0 / h + 58.0 / h;
        tap(&mut menu, 3, [0.75, control_start + 10.0 / h], viewport);
        assert!(matches!(
            menu.take_action(),
            Some(Action::PvpOption(Opt::ClearWater))
        ));
    }
}
