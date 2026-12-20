//! Sunrise's extras in the game (`docs/extras.md`).
//! Each hook does nothing while its extra is off and no mod uses it.

use super::Screen;
use std::time::Duration;
use sunrise_client::{
    extras::Corner,
    extras_hud::{self, Corners},
    hud::HudBatch,
};

#[derive(Default)]
pub(in crate::game) struct ExtrasState {
    /// Captured before pre listeners; shared by the draw and post listeners.
    pub(in crate::game) frame_partial_ticks: Option<(f32, f32)>,
    /// Physical left/right click timestamps used by the optional PvP CPS HUD.
    left_clicks: std::collections::VecDeque<std::time::Instant>,
    right_clicks: std::collections::VecDeque<std::time::Instant>,
}

impl ExtrasState {
    /// Records one press edge. Releases and held-button frames are not CPS clicks.
    pub(in crate::game) fn record_cps_click(&mut self, left: bool, now: std::time::Instant) {
        let samples = if left {
            &mut self.left_clicks
        } else {
            &mut self.right_clicks
        };
        samples.push_back(now);
        Self::trim_cps_samples(samples, now);
    }

    /// Returns left/right presses in the trailing one-second window.
    pub(in crate::game) fn cps(&mut self, now: std::time::Instant) -> (usize, usize) {
        Self::trim_cps_samples(&mut self.left_clicks, now);
        Self::trim_cps_samples(&mut self.right_clicks, now);
        (self.left_clicks.len(), self.right_clicks.len())
    }

    fn trim_cps_samples(
        samples: &mut std::collections::VecDeque<std::time::Instant>,
        now: std::time::Instant,
    ) {
        while samples.front().is_some_and(|at| {
            now.checked_duration_since(*at)
                .is_some_and(|age| age >= Duration::from_secs(1))
        }) {
            samples.pop_front();
        }
    }
}

#[cfg(test)]
mod cps_tests {
    use super::*;

    #[test]
    fn cps_counts_left_and_right_independently_for_one_second() {
        let start = std::time::Instant::now();
        let mut state = ExtrasState::default();
        state.record_cps_click(true, start);
        state.record_cps_click(false, start + Duration::from_millis(100));
        state.record_cps_click(true, start + Duration::from_millis(250));
        assert_eq!(state.cps(start + Duration::from_millis(999)), (2, 1));
        assert_eq!(state.cps(start + Duration::from_secs(1)), (1, 1));
        assert_eq!(state.cps(start + Duration::from_secs(2)), (0, 0));
    }
}

impl crate::game::ClientGame<'_> {
    /// Once per frame: capture frame timing and dispatch frame preparation.
    pub fn extras_frame(&mut self, elapsed: Duration) {
        let (world_partial_tick, partial_tick) = self.frame_partial_ticks();
        self.client.extras.frame_partial_ticks = Some((world_partial_tick, partial_tick));
        self.native_render_frame_pre(elapsed, world_partial_tick, partial_tick);
        // A clear a mod asked for (in this frame's `RenderFrameEvent.Pre`, or after the last
        // frame was drawn) lands before this frame's particles are drawn, paused or not.
        self.apply_mod_particle_clear();
        self.recipes_received_now();
    }
    /// The Sunrise hook layers (hidden with F1 by the caller).
    #[sunrise_mod_api_macros::replaceable]
    pub(in crate::game::client_side) fn draw_extras(&mut self, batch: &mut HudBatch) {
        let mut corners = Corners::new(batch.width, batch.height, self.effect_rows_height());

        // Each built-in PvP panel is sourced from live client/world state. A panel that
        // lacks a real data source is deliberately left out rather than filled with a dummy.
        let mut panels: Vec<(usize, String)> = Vec::new();

        if self.client.settings.extras.pvp_hud_enabled(8).unwrap_or(false) {
            let (left, right) = self.client.extras.cps(std::time::Instant::now());
            panels.push((8, format!("L: {left}  R: {right} CPS")));
        }
        if self.client.settings.extras.pvp_hud_enabled(7).unwrap_or(false) {
            panels.push((7, format!("FPS: {:.0}", self.client.fps)));
        }
        if self.client.settings.extras.pvp_hud_enabled(4).unwrap_or(false)
            && let Some(player) = self.common.player.as_ref()
        {
            panels.push((
                4,
                format!(
                    "XYZ: {:.1} {:.1} {:.1}",
                    player.position.x, player.position.y, player.position.z
                ),
            ));
        }
        if self.client.settings.extras.pvp_hud_enabled(12).unwrap_or(false)
            && let Some(player) = self.common.player.as_ref()
        {
            let velocity = &player.velocity;
            let speed = (velocity.x * velocity.x
                + velocity.y * velocity.y
                + velocity.z * velocity.z)
                .sqrt();
            panels.push((12, format!("Speed: {:.2} m/s", speed)));
        }
        if self.client.settings.extras.pvp_hud_enabled(10).unwrap_or(false) {
            // Minecraft's day clock is measured in ticks; display the in-world time.
            let ticks = self.common.world.day_time.rem_euclid(24_000);
            let minutes = (ticks / 1_000 + 6) % 24;
            let seconds = (ticks % 1_000) * 60 / 1_000;
            panels.push((10, format!("World: {minutes:02}:{seconds:02}")));
        }
        if self.client.settings.extras.pvp_hud_enabled(1).unwrap_or(false)
            && self.client.screen == Screen::Playing
        {
            panels.push((
                1,
                format!("Effects: {}", self.common.potions.effects.list.len()),
            ));
        }

        for (widget, line) in panels {
            let colour = self
                .client
                .settings
                .extras
                .pvp_hud_colour(widget)
                .unwrap_or(0xFFFF_FFFF);
            extras_hud::draw_lines(
                batch,
                &self.client.gui.atlas,
                &mut corners,
                Corner::BottomLeft,
                &[(&line, colour)],
            );
        }

        // The layers crates registered (`sunrise_hooks::hud`): none, no canvas.
        let layers = sunrise_hooks::hud::engine::all();
        if !layers.is_empty() {
            let shown = Corner::ALL.map(|corner| !(self.client.debug && corner == Corner::TopLeft));
            extras_hud::draw_layers(layers, batch, &self.client.gui.atlas, &mut corners, shown);
        }
    }
    /// The height the status effect icons take at the top right
    /// (`Hud.extractEffects`: beneficial at y 1, harmful at y 26).
    pub(in crate::game::client_side) fn effect_rows_height(&self) -> f32 {
        let effects = &self.common.potions.effects.list;
        if effects.is_empty() || self.client.screen != Screen::Playing {
            return 0.0;
        }
        let harmful = effects.iter().any(|e| {
            sunrise_level::brewing::effect(e.id)
                .is_some_and(|d| d.category != sunrise_level::brewing::Category::Beneficial)
        });
        if harmful { 50.0 } else { 25.0 }
    }
}
