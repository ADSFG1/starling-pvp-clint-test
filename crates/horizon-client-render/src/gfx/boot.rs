//! The loading screen's own renderer: the title panorama, the HUD batch, and nothing else.
//!
//! `Renderer::new` builds every pipeline the world will ever need before it returns, and the
//! loading screen used to wait for all of them: on a PowerVR B-Series that is 11 seconds before
//! anything reaches the screen, and the window stays on whatever was behind it. What the loading
//! screen actually draws is a cube and some text: `loading_frame` hands the renderer a `Frame`
//! with `title: true` and every other field empty.
//!
//! So this opens the device itself, keeps the two pipelines it draws with, and lends the open
//! device and queue to the world's renderer once the resources are ready (`lend`): that one is
//! built on another thread while this one goes on drawing the title, and takes the window's
//! surface at the handover (`give_surface`). The world's pipelines are then built once, instead
//! of once for the boot screen, again for the title artwork and again for the world, and none of
//! them on the thread the title answers on.

use std::sync::Arc;

use wgpu::util::DeviceExt as _;

use super::{Opened, panorama, upload};
use crate::Result;
use crate::hud::{HudBatch, HudRenderer};
use winit::window::Window;

/// What the loading screen draws with, and what it hands on afterwards.
pub struct BootRenderer {
    instance: wgpu::Instance,
    adapter: wgpu::Adapter,
    window: Arc<Window>,
    /// None between `suspend` and `resume`: Android destroys the window in the background, and
    /// the surface has to go with it (`Renderer::suspend` says why it is not kept as a spare).
    surface: Option<wgpu::Surface<'static>>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    device_lost: Arc<std::sync::atomic::AtomicBool>,
    config: wgpu::SurfaceConfiguration,
    capabilities: wgpu::SurfaceCapabilities,
    hud: HudRenderer,
    uploads: upload::Uploads,
    panorama: panorama::Panorama,
    depth: wgpu::TextureView,
    /// Kept so the atlas and glint views stay alive for the HUD's bind group.
    textures: [wgpu::Texture; 3],
    /// The window is in the background, so no frame draws (`Renderer::detached`).
    pub detached: bool,
    /// `graphics::RENDERER_MARKER`, written before this opened the device: removed with the first
    /// frame presented, as `Renderer` does. This is the renderer that opens the device now, so a
    /// driver that dies opening it or in its first submit still sends the next start to OpenGL ES.
    start_marker: Option<std::path::PathBuf>,
    egui_context: egui::Context,
    egui_renderer: Option<egui_wgpu::Renderer>,
    egui_enabled: bool,
    egui_menu_open: bool,
    egui_orb_position: egui::Pos2,
    egui_events: Vec<egui::Event>,
    egui_category: usize,
    egui_feature: usize,
    egui_search: String,
    egui_feature_enabled: [[bool; 6]; 6],
    /// Independent preview colors for each feature (category, feature).
    egui_feature_colors: [[egui::Color32; 6]; 6],
    /// The highlighted target uses a separate color from ordinary hitboxes.
    egui_hitbox_target_color: egui::Color32,
    egui_cps_mode: usize,
    egui_ui_scale: usize,
    egui_language: usize,
    egui_switch_to_classic: bool,
    egui_pending_free: Vec<egui::TextureId>,
}

/// What the boot screen draws with, made again when the menu bundle replaces the boot atlas.
struct Drawing {
    hud: HudRenderer,
    panorama: panorama::Panorama,
    textures: [wgpu::Texture; 3],
}

impl Drawing {
    fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        format: wgpu::TextureFormat,
        gl: bool,
        atlas: (&[u8], u32, u32),
        faces: Arc<panorama::Faces>,
    ) -> Result<Self> {
        let (atlas_pixels, atlas_width, atlas_height) = atlas;
        let atlas_texture = texture(
            device,
            queue,
            "Boot HUD atlas",
            atlas_pixels,
            atlas_width,
            atlas_height,
        );
        // The loading screen draws nothing enchanted, so one transparent pixel stands in for
        // both glint textures; the HUD's bind group still wants them.
        static NO_GLINT: [u8; 4] = [0; 4];
        let glint_texture = texture(device, queue, "Boot glint", &NO_GLINT, 1, 1);
        let glint_armor_texture = texture(device, queue, "Boot armor glint", &NO_GLINT, 1, 1);
        let glint_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("Boot glint"),
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let mut hud = HudRenderer::new(
            device,
            format,
            &atlas_texture.create_view(&Default::default()),
            &glint_texture.create_view(&Default::default()),
            &glint_armor_texture.create_view(&Default::default()),
            &glint_sampler,
            // The coverage layer is the world's; the loading screen draws straight to the window.
            false,
        )?;
        hud.atlas_texture = Some(atlas_texture.clone());
        Ok(Self {
            hud,
            panorama: panorama::Panorama::new(device, format, faces, gl),
            textures: [atlas_texture, glint_texture, glint_armor_texture],
        })
    }
}

/// Draw an interactive HSV color wheel. Angle selects hue; distance from the
/// centre selects saturation, while the slider controls brightness.
fn feature_color_wheel(ui: &mut egui::Ui, color: &mut egui::Color32) {
    let (rect, response) =
        ui.allocate_exact_size(egui::vec2(136.0, 136.0), egui::Sense::click_and_drag());
    let center = rect.center();
    let radius = rect.width().min(rect.height()) * 0.46;
    let mut hsv: egui::ecolor::Hsva = (*color).into();

    if (response.clicked() || response.dragged())
        && let Some(pointer) = response.interact_pointer_pos()
    {
        let delta = pointer - center;
        let distance = delta.length().min(radius);
        hsv.h = delta.y.atan2(delta.x).rem_euclid(std::f32::consts::TAU) / std::f32::consts::TAU;
        hsv.s = (distance / radius).clamp(0.0, 1.0);
        *color = hsv.into();
    }

    let painter = ui.painter();
    const RINGS: usize = 6;
    const SECTORS: usize = 24;
    for ring in 0..RINGS {
        let inner = radius * ring as f32 / RINGS as f32;
        let outer = radius * (ring + 1) as f32 / RINGS as f32;
        for sector in 0..SECTORS {
            let a0 = std::f32::consts::TAU * sector as f32 / SECTORS as f32;
            let a1 = std::f32::consts::TAU * (sector + 1) as f32 / SECTORS as f32;
            let hue = (a0 + a1) * 0.5 / std::f32::consts::TAU;
            let saturation = ((inner + outer) * 0.5 / radius).clamp(0.0, 1.0);
            let fill: egui::Color32 = egui::ecolor::Hsva::new(hue, saturation, hsv.v, 1.0).into();
            let point = |r: f32, a: f32| center + egui::vec2(a.cos() * r, a.sin() * r);
            painter.add(egui::Shape::convex_polygon(
                vec![
                    point(inner, a0),
                    point(outer, a0),
                    point(outer, a1),
                    point(inner, a1),
                ],
                fill,
                egui::Stroke::NONE,
            ));
        }
    }
    painter.circle_stroke(center, radius, egui::Stroke::new(1.0, egui::Color32::WHITE));
    let marker_angle = hsv.h * std::f32::consts::TAU;
    let marker = center + egui::vec2(marker_angle.cos(), marker_angle.sin()) * hsv.s * radius;
    painter.circle_filled(marker, 5.0, egui::Color32::WHITE);
    painter.circle_stroke(marker, 6.5, egui::Stroke::new(1.5, egui::Color32::BLACK));

    let mut brightness = hsv.v;
    if ui
        .add(egui::Slider::new(&mut brightness, 0.1..=1.0).text("Brightness"))
        .changed()
    {
        hsv.v = brightness;
        *color = hsv.into();
    }
}

impl BootRenderer {
    /// Opens the device for the window and builds the two pipelines the loading screen draws
    /// with. `atlas` is the boot screen's HUD atlas (the menu bundle's, once it has come);
    /// `faces` the title panorama, a flat colour until then.
    pub async fn new(
        window: Arc<Window>,
        atlas: (&[u8], u32, u32),
        faces: Arc<panorama::Faces>,
        api: crate::graphics::GraphicsApi,
    ) -> Result<Self> {
        let _step = crate::spans::startup::step("boot.open_device");
        // One sprite layer: the boot screen draws no blocks. `Renderer::new` checks the real
        // count again on this adapter when it takes the device over.
        let Opened {
            instance,
            surface,
            adapter,
            device,
            queue,
            device_lost,
            configured,
        } = super::open_device(&window, false, api, 1).await?;
        let (surface, (config, capabilities)) = match (surface, configured) {
            (Some(surface), Some(configured)) => (surface, configured),
            // Offscreen has no loading screen to draw; the caller builds the world's renderer.
            _ => return Err("the boot renderer needs a window surface".into()),
        };
        let _pipelines = crate::spans::startup::step("boot.pipelines");
        let gl = adapter.get_info().backend == wgpu::Backend::Gl;
        let Drawing {
            hud,
            panorama,
            textures,
        } = Drawing::new(&device, &queue, config.format, gl, atlas, faces)?;
        let depth = super::Renderer::depth(&device, &config);
        let uploads = upload::Uploads::new(&device);
        let egui_context = egui::Context::default();
        Ok(Self {
            instance,
            adapter,
            window,
            surface: Some(surface),
            device,
            queue,
            device_lost,
            config,
            capabilities,
            hud,
            uploads,
            panorama,
            depth,
            textures,
            detached: false,
            start_marker: None,
            egui_context,
            egui_renderer: None,
            egui_enabled: false,
            egui_menu_open: false,
            egui_orb_position: egui::pos2(18.0, 150.0),
            egui_events: Vec::new(),
            egui_category: 0,
            egui_feature: 0,
            egui_search: String::new(),
            egui_feature_enabled: [[false; 6]; 6],
            egui_feature_colors: [[egui::Color32::WHITE; 6]; 6],
            egui_hitbox_target_color: egui::Color32::RED,
            egui_cps_mode: 0,
            egui_ui_scale: 0,
            egui_language: 0,
            egui_switch_to_classic: false,
            egui_pending_free: Vec::new(),
        })
    }

    /// Enable the optional egui launcher overlay without creating another surface or window.
    pub fn set_egui_enabled(&mut self, enabled: bool) {
        if enabled && self.egui_renderer.is_none() {
            self.egui_renderer = Some(egui_wgpu::Renderer::new(
                &self.device,
                self.config.format,
                egui_wgpu::RendererOptions::default(),
            ));
        }
        if enabled && !self.egui_enabled {
            self.egui_menu_open = true;
        }
        if !enabled {
            self.egui_menu_open = false;
            self.egui_events.clear();
        }
        self.egui_enabled = enabled;
    }

    pub fn egui_pointer_moved(&mut self, x: f32, y: f32) {
        if self.egui_enabled {
            let scale = self.window.scale_factor() as f32;
            self.egui_events
                .push(egui::Event::PointerMoved(egui::pos2(x / scale, y / scale)));
        }
    }

    pub fn egui_pointer_button(&mut self, x: f32, y: f32, pressed: bool) {
        if self.egui_enabled {
            let scale = self.window.scale_factor() as f32;
            self.egui_events.push(egui::Event::PointerButton {
                pos: egui::pos2(x / scale, y / scale),
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::default(),
            });
        }
    }

    pub fn egui_scroll(&mut self, y: f32) {
        if self.egui_enabled {
            self.egui_events.push(egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: egui::vec2(0.0, y / self.window.scale_factor() as f32),
                phase: egui::TouchPhase::Move,
                source: egui::MouseWheelSource::Unknown,
                modifiers: egui::Modifiers::default(),
            });
        }
    }

    pub fn egui_text(&mut self, text: &str) {
        if self.egui_enabled && !text.is_empty() {
            self.egui_events.push(egui::Event::Text(text.to_owned()));
        }
    }

    pub fn egui_backspace(&mut self) {
        if self.egui_enabled {
            self.egui_events.push(egui::Event::Key {
                key: egui::Key::Backspace,
                physical_key: Some(egui::Key::Backspace),
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::default(),
            });
        }
    }

    pub fn take_egui_classic_request(&mut self) -> bool {
        std::mem::take(&mut self.egui_switch_to_classic)
    }

    /// Removes `marker` (`graphics::RENDERER_MARKER`) once a frame has been presented, as
    /// `Renderer::forget_start_marker`: the start went through.
    pub fn forget_start_marker(&mut self, marker: std::path::PathBuf) {
        self.start_marker = Some(marker);
    }

    /// The window is going away (Android destroys it in the background): drop its surface while
    /// the window it was made from still exists, exactly as `Renderer::suspend` does.
    pub fn suspend(&mut self) {
        self.surface = None;
        self.detached = true;
    }

    /// The window is back, maybe at another size: a new surface on it.
    pub fn resume(&mut self, width: u32, height: u32) -> Result<()> {
        let max = self.device.limits().max_texture_dimension_2d;
        if width == 0 || height == 0 || width > max || height > max {
            return Ok(());
        }
        let resized = [width, height] != [self.config.width, self.config.height];
        self.config.width = width;
        self.config.height = height;
        let surface = self.instance.create_surface(self.window.clone())?;
        surface.configure(&self.device, &self.config);
        self.surface = Some(surface);
        if resized {
            self.depth = super::Renderer::depth(&self.device, &self.config);
        }
        self.detached = false;
        Ok(())
    }

    /// The menu bundle has come: its atlas and title panorama replace the boot screen's. The
    /// world's renderer was built again here, for an atlas and a cube â€” two pipelines on a device
    /// that is already open, which is what this costs instead.
    pub fn set_ui(&mut self, atlas: (&[u8], u32, u32), faces: Arc<panorama::Faces>) -> Result<()> {
        let _step = crate::spans::startup::step("boot.set_ui");
        let gl = self.adapter.get_info().backend == wgpu::Backend::Gl;
        let Drawing {
            hud,
            panorama,
            textures,
        } = Drawing::new(
            &self.device,
            &self.queue,
            self.config.format,
            gl,
            atlas,
            faces,
        )?;
        self.hud = hud;
        self.panorama = panorama;
        self.textures = textures;
        Ok(())
    }

    /// The window the loading screen lays itself out for.
    pub fn size(&self) -> [u32; 2] {
        [self.config.width, self.config.height]
    }

    /// The adapter this opened, for the diagnostics the loading screen reports.
    pub fn info(&self) -> wgpu::AdapterInfo {
        self.adapter.get_info()
    }

    pub fn resize(&mut self, width: u32, height: u32) {
        let max = self.device.limits().max_texture_dimension_2d;
        let (width, height) = (width.clamp(1, max), height.clamp(1, max));
        if (width, height) == (self.config.width, self.config.height) {
            return;
        }
        self.config.width = width;
        self.config.height = height;
        if let Some(surface) = &self.surface {
            surface.configure(&self.device, &self.config);
        }
        self.depth = super::Renderer::depth(&self.device, &self.config);
    }

    /// One frame of the loading screen: the panorama behind, the batch over it.
    pub fn render(&mut self, batch: &HudBatch, yaw: f32, show_panorama: bool) -> Result<bool> {
        // The borrow of the surface ends with the acquisition, so the arm below may resize.
        let acquired = crate::spans::startup::time("boot.acquire", || {
            self.surface
                .as_ref()
                .map(wgpu::Surface::get_current_texture)
        });
        let frame = match acquired {
            // Suspended: there is no window to draw on until `resume`.
            None => return Ok(false),
            Some(
                wgpu::CurrentSurfaceTexture::Success(frame)
                | wgpu::CurrentSurfaceTexture::Suboptimal(frame),
            ) => frame,
            // The window was resized, or its swapchain went out of date: configure the surface
            // for the size the window has now and let the next frame draw it. The loading screen
            // has no resize event of its own, so this is where a resize is noticed.
            Some(_) => {
                let size = self.window.inner_size();
                self.resize(size.width, size.height);
                // `resize` returns early when the size has not changed, but a swapchain that is
                // out of date wants the surface configured again either way.
                if let Some(surface) = &self.surface {
                    surface.configure(&self.device, &self.config);
                }
                return Ok(false);
            }
        };
        let view = frame.texture.create_view(&wgpu::TextureViewDescriptor {
            format: Some(self.config.format),
            ..Default::default()
        });
        if show_panorama {
            self.panorama.prepare(
                &self.device,
                &self.queue,
                self.config.width,
                self.config.height,
                yaw,
                10.0,
            );
        }
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("Boot screen"),
            });
        self.hud.prepare(
            &self.device,
            &mut self.uploads,
            &mut encoder,
            batch,
            [self.config.width, self.config.height],
        );
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("Boot panorama"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                // The panorama's pipeline is the world pass's and wants its depth attachment
                // (Depth32Float), cleared as that pass clears it: 0.0, the far side of a reversed
                // depth. Without one, wgpu refuses the draw as a validation error, which ends the
                // process. The HUD clears its own depth after, so nothing here needs keeping.
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.depth,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(0.0),
                        store: wgpu::StoreOp::Discard,
                    }),
                    stencil_ops: None,
                }),
                ..Default::default()
            });
            if show_panorama {
                self.panorama.draw(&mut pass);
            }
        }
        self.hud.draw_range(
            &mut encoder,
            &view,
            None,
            &self.depth,
            batch,
            [self.config.width, self.config.height],
            0..batch.vertices.len() as u32,
            None,
        );

        let callback_buffers = if self.egui_enabled {
            let size = [self.config.width, self.config.height];
            let scale = self.window.scale_factor() as f32;
            self.egui_context.set_pixels_per_point(scale);
            let raw_input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(size[0] as f32 / scale, size[1] as f32 / scale),
                )),
                events: std::mem::take(&mut self.egui_events),
                ..Default::default()
            };
            let output = self.egui_context.run_ui(raw_input, |ui| {
                let ctx = ui.ctx().clone();
                let mut visuals = egui::Visuals::dark();
                visuals.override_text_color = Some(egui::Color32::from_rgb(220, 226, 248));
                visuals.selection.bg_fill = egui::Color32::from_rgb(0, 74, 92);
                visuals.widgets.inactive.bg_fill = egui::Color32::from_rgb(17, 28, 43);
                visuals.widgets.hovered.bg_fill = egui::Color32::from_rgb(25, 50, 68);
                visuals.widgets.active.bg_fill = egui::Color32::from_rgb(0, 90, 112);
                ctx.set_visuals(visuals);

                // Keep the existing Horizon screen visible. The panel is only drawn after
                // the player opens the floating orb.
                if self.egui_menu_open {
                    let screen = ctx.content_rect();
                    // Keep the panel inside the available viewport, including portrait phones.
                    let panel_size = egui::vec2(
                        (screen.width() - 24.0)
                            .clamp(200.0, 920.0)
                            .min(screen.width()),
                        (screen.height() - 24.0)
                            .clamp(180.0, 620.0)
                            .min(screen.height()),
                    );
                    let compact = screen.width() < 640.0;
                    egui::Area::new(egui::Id::unique("starling-beta-panel"))
                        .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
                        .order(egui::Order::Middle)
                        .show(&ctx, |ui| {
                            egui::Frame::new()
                                .fill(egui::Color32::from_rgb(7, 14, 29))
                                .stroke(egui::Stroke::new(1.0, egui::Color32::from_rgb(0, 212, 255)))
                                .corner_radius(14)
                                .inner_margin(egui::Margin::same(12))
                                .show(ui, |ui| {
                                    ui.set_min_size(panel_size);
                                    ui.set_max_size(panel_size);
                                    ui.horizontal(|ui| {
                                        ui.heading("STARLING PREVIEW");
                                        ui.label("PvP CONTROL CENTER • BETA");
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                if ui.button("×").clicked() {
                                                    self.egui_menu_open = false;
                                                }
                                                if ui.button("Classic UI").clicked() {
                                                    self.egui_switch_to_classic = true;
                                                    self.egui_menu_open = false;
                                                }
                                            },
                                        );
                                    });
                                    ui.separator();
                                    let categories = [
                                        "Combat", "Player", "Movement", "Visuals", "HUD", "Settings",
                                    ];
                                    let feature_sets: [&[&str]; 6] = [
                                        &["Hitboxes"],
                                        &["Fullbright"],
                                        &["No active options"],
                                        &["Clear Water", "Clear Lava", "Lower Fire"],
                                        &["FPS", "Ping", "Coordinates", "Keystrokes", "Reach", "CPS"],
                                        &["General Settings", "Theme Selection", "Floating Orb"],
                                    ];
                                    let category = self.egui_category.min(categories.len() - 1);
                                    let features = feature_sets[category];
                                    let selected_index = self.egui_feature.min(features.len() - 1);
                                    let selected_feature = features[selected_index];
                                    let search = self.egui_search.to_lowercase();

                                    if compact {
                                        // Portrait phones use stacked selectors instead of
                                        // squeezing three desktop columns into a narrow screen.
                                        ui.heading("Categories");
                                        ui.horizontal_wrapped(|ui| {
                                            for (index, label) in categories.iter().enumerate() {
                                                if ui
                                                    .selectable_label(
                                                        self.egui_category == index,
                                                        *label,
                                                    )
                                                    .clicked()
                                                {
                                                    self.egui_category = index;
                                                    self.egui_feature = 0;
                                                }
                                            }
                                        });
                                        ui.separator();
                                        ui.heading("Features");
                                        ui.add(
                                            egui::TextEdit::singleline(&mut self.egui_search)
                                                .hint_text("Search features...")
                                                .desired_width(f32::INFINITY),
                                        );
                                        ui.horizontal_wrapped(|ui| {
                                            for (index, label) in features.iter().enumerate() {
                                                if !search.is_empty()
                                                    && !label.to_lowercase().contains(&search)
                                                {
                                                    continue;
                                                }
                                                if ui
                                                    .selectable_label(
                                                        self.egui_feature == index,
                                                        format!("{label} • BETA"),
                                                    )
                                                    .clicked()
                                                {
                                                    self.egui_feature = index;
                                                }
                                            }
                                        });
                                        ui.separator();
                                        ui.heading("Feature settings");
                                        ui.label(format!("{selected_feature} • BETA"));
                                        if category == 5 {
                                            if selected_index == 0 {
                                                ui.label("Interface scale");
                                                ui.radio_value(
                                                    &mut self.egui_ui_scale,
                                                    0,
                                                    "Compact",
                                                );
                                                ui.radio_value(
                                                    &mut self.egui_ui_scale,
                                                    1,
                                                    "Comfortable",
                                                );
                                            } else if selected_index == 1 {
                                                ui.label("Theme selection");
                                                ui.radio_value(&mut self.egui_language, 0, "Starling Dark");
                                                ui.radio_value(&mut self.egui_language, 1, "Custom Dark");
                                                ui.radio_value(&mut self.egui_language, 2, "Custom Light");
                                            } else {
                                                ui.label("Floating orb");
                                                ui.checkbox(&mut self.egui_feature_enabled[5][2], "Show orb");
                                            }
                                        } else if category == 2 {
                                            ui.label("No movement modules are available in this build.");
                                        } else {
                                            ui.checkbox(
                                                &mut self.egui_feature_enabled[category]
                                                    [selected_index],
                                                "Enabled",
                                            );
                                            ui.separator();
                                            if selected_feature == "Hitboxes" {
                                                ui.label("Default hitbox color");
                                                feature_color_wheel(
                                                    ui,
                                                    &mut self.egui_feature_colors[category]
                                                        [selected_index],
                                                );
                                                ui.label("Target highlight color");
                                                feature_color_wheel(
                                                    ui,
                                                    &mut self.egui_hitbox_target_color,
                                                );
                                            } else {
                                                ui.label("Feature color");
                                                feature_color_wheel(
                                                    ui,
                                                    &mut self.egui_feature_colors[category]
                                                        [selected_index],
                                                );
                                            }
                                            if selected_feature == "CPS" {
                                                ui.label("Count clicks");
                                                ui.radio_value(
                                                    &mut self.egui_cps_mode,
                                                    0,
                                                    "Attack only",
                                                );
                                                ui.radio_value(
                                                    &mut self.egui_cps_mode,
                                                    1,
                                                    "Attack + Build",
                                                );
                                            }
                                        }
                                        ui.label("Beta interface preview");
                                        ui.label("Controls are preview-only in this build.");
                                    } else {
                                        ui.columns(3, |columns| {
                                            columns[0].heading("Categories");
                                            egui::ScrollArea::vertical().show(
                                                &mut columns[0],
                                                |ui| {
                                                    for (index, label) in
                                                        categories.iter().enumerate()
                                                    {
                                                        if ui
                                                            .selectable_label(
                                                                self.egui_category == index,
                                                                *label,
                                                            )
                                                            .clicked()
                                                        {
                                                            self.egui_category = index;
                                                            self.egui_feature = 0;
                                                        }
                                                    }
                                                },
                                            );

                                            columns[1].heading("Features");
                                            columns[1].add(
                                                egui::TextEdit::singleline(&mut self.egui_search)
                                                    .hint_text("Search features...")
                                                    .desired_width(f32::INFINITY),
                                            );
                                            egui::ScrollArea::vertical().show(
                                                &mut columns[1],
                                                |ui| {
                                                    for (index, label) in
                                                        features.iter().enumerate()
                                                    {
                                                        if !search.is_empty()
                                                            && !label.to_lowercase().contains(&search)
                                                        {
                                                            continue;
                                                        }
                                                        if ui
                                                            .selectable_label(
                                                                self.egui_feature == index,
                                                                format!("{label} • BETA"),
                                                            )
                                                            .clicked()
                                                        {
                                                            self.egui_feature = index;
                                                        }
                                                    }
                                                },
                                            );

                                            columns[2].heading("Feature settings");
                                            egui::ScrollArea::vertical().show(
                                                &mut columns[2],
                                                |ui| {
                                                    ui.label(format!("{selected_feature} • BETA"));
                                                    if category == 5 {
                                                        if selected_index == 0 {
                                                            ui.label("Interface scale");
                                                            ui.radio_value(
                                                                &mut self.egui_ui_scale,
                                                                0,
                                                                "Compact",
                                                            );
                                                            ui.radio_value(
                                                                &mut self.egui_ui_scale,
                                                                1,
                                                                "Comfortable",
                                                            );
                                                        } else if selected_index == 1 {
                                                            ui.label("Theme selection");
                                                            ui.radio_value(&mut self.egui_language, 0, "Starling Dark");
                                                            ui.radio_value(&mut self.egui_language, 1, "Custom Dark");
                                                            ui.radio_value(&mut self.egui_language, 2, "Custom Light");
                                                        } else {
                                                            ui.label("Floating orb");
                                                            ui.checkbox(&mut self.egui_feature_enabled[5][2], "Show orb");
                                                        }
                                                    } else if category == 2 {
                                                        ui.label("No movement modules are available in this build.");
                                                    } else {
                                                        ui.checkbox(
                                                            &mut self.egui_feature_enabled
                                                                [category][selected_index],
                                                            "Enabled",
                                                        );
                                                        ui.separator();
                                                        if selected_feature == "Hitboxes" {
                                                            ui.label("Default hitbox color");
                                                            feature_color_wheel(
                                                                ui,
                                                                &mut self.egui_feature_colors
                                                                    [category][selected_index],
                                                            );
                                                            ui.label("Target highlight color");
                                                            feature_color_wheel(
                                                                ui,
                                                                &mut self.egui_hitbox_target_color,
                                                            );
                                                        } else {
                                                            ui.label("Feature color");
                                                            feature_color_wheel(
                                                                ui,
                                                                &mut self.egui_feature_colors
                                                                    [category][selected_index],
                                                            );
                                                        }
                                                        if selected_feature == "CPS" {
                                                            ui.label("Count clicks");
                                                            ui.radio_value(
                                                                &mut self.egui_cps_mode,
                                                                0,
                                                                "Attack only",
                                                            );
                                                            ui.radio_value(
                                                                &mut self.egui_cps_mode,
                                                                1,
                                                                "Attack + Build",
                                                            );
                                                        }
                                                    }
                                                    ui.label("Beta interface preview");
                                                    ui.label(
                                                        "Controls are preview-only in this build.",
                                                    );
                                                },
                                            );
                                        });
                                    }
                                });
                        });
                }

                // Keep the orb inside the logical viewport. A fixed Y position of 150 points
                // can put the whole control below the screen on short/landscape Android displays.
                let orb_size = 58.0;
                let screen = ctx.content_rect();
                let min_x = screen.left() + 8.0;
                let min_y = screen.top() + 8.0;
                let max_x = (screen.right() - orb_size - 8.0).max(min_x);
                let max_y = (screen.bottom() - orb_size - 8.0).max(min_y);
                self.egui_orb_position.x = self.egui_orb_position.x.clamp(min_x, max_x);
                self.egui_orb_position.y = self.egui_orb_position.y.clamp(min_y, max_y);

                // Draggable floating Starling orb. Use a stable ID so egui preserves its
                // interaction state across frames (including Android touch press/release).
                egui::Area::new(egui::Id::unique("starling-floating-orb"))
                    .fixed_pos(self.egui_orb_position)
                    .order(egui::Order::Foreground)
                    .show(&ctx, |ui| {
                        let (rect, response) = ui.allocate_exact_size(
                            egui::Vec2::splat(58.0),
                            egui::Sense::click_and_drag(),
                        );
                        if response.dragged()
                            && let Some(pointer) = response.interact_pointer_pos()
                        {
                            self.egui_orb_position = pointer - rect.size() * 0.5;
                        }
                        ui.painter().circle_filled(
                            rect.center(),
                            26.0,
                            egui::Color32::from_rgb(0, 105, 130),
                        );
                        ui.painter().circle_stroke(
                            rect.center(),
                            26.0,
                            egui::Stroke::new(2.0, egui::Color32::from_rgb(0, 212, 255)),
                        );
                        ui.painter().text(
                            rect.center(),
                            egui::Align2::CENTER_CENTER,
                            "S",
                            egui::FontId::proportional(25.0),
                            egui::Color32::WHITE,
                        );
                        if response.clicked() {
                            self.egui_menu_open = !self.egui_menu_open;
                        }
                    });
            });
            let paint_jobs = self
                .egui_context
                .tessellate(output.shapes, output.pixels_per_point);
            let screen_descriptor = egui_wgpu::ScreenDescriptor {
                size_in_pixels: size,
                pixels_per_point: output.pixels_per_point,
            };
            for (id, deltas) in &output.textures_delta.set {
                for delta in deltas {
                    self.egui_renderer
                        .as_mut()
                        .expect("egui renderer is initialized when enabled")
                        .update_texture(&self.device, &self.queue, *id, delta);
                }
            }
            let callbacks = self
                .egui_renderer
                .as_mut()
                .expect("egui renderer is initialized when enabled")
                .update_buffers(
                    &self.device,
                    &self.queue,
                    &mut encoder,
                    &paint_jobs,
                    &screen_descriptor,
                );
            {
                let pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("Starling egui overlay"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &view,
                        depth_slice: None,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Load,
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    ..Default::default()
                });
                self.egui_renderer
                    .as_mut()
                    .expect("egui renderer is initialized when enabled")
                    .render(&mut pass.forget_lifetime(), &paint_jobs, &screen_descriptor);
            }
            self.egui_pending_free
                .extend(output.textures_delta.free.iter().copied());
            callbacks
        } else {
            Vec::new()
        };

        self.uploads.finish(&encoder);
        let mut command_buffers = callback_buffers;
        command_buffers.push(encoder.finish());
        crate::spans::startup::time("boot.submit", || self.queue.submit(command_buffers));
        for id in self.egui_pending_free.drain(..) {
            self.egui_renderer
                .as_mut()
                .expect("egui renderer is initialized when enabled")
                .free_texture(&id);
        }
        crate::spans::startup::time("boot.present", || self.queue.present(frame));
        if let Some(marker) = self.start_marker.take() {
            let _ = std::fs::remove_file(marker);
        }
        Ok(true)
    }

    /// The device and the window's format, for the world's renderer to be made on while this one
    /// goes on drawing (`Renderer::new`, on another thread). The surface stays here until the
    /// handover (`give_surface`): a window has one, and the loading screen draws on it meanwhile.
    pub fn lend(&self) -> Lent {
        Lent(Opened {
            instance: self.instance.clone(),
            surface: None,
            adapter: self.adapter.clone(),
            device: self.device.clone(),
            queue: self.queue.clone(),
            device_lost: self.device_lost.clone(),
            configured: Some((self.config.clone(), copy_capabilities(&self.capabilities))),
        })
    }

    /// The window's surface for the world's renderer (`Renderer::adopt_surface`), the loading
    /// screen's last frame still on it. None while the window is in the background: the world's
    /// renderer then makes one when it comes back, as after any `suspend`.
    pub fn give_surface(self) -> Option<wgpu::Surface<'static>> {
        self.surface
    }
}

/// The boot renderer's device lent to the world's renderer (`BootRenderer::lend`).
pub struct Lent(Opened);

impl Lent {
    pub(crate) fn into_opened(self) -> Opened {
        self.0
    }
}

/// `wgpu::SurfaceCapabilities` is not `Clone`, and every one of its fields is.
fn copy_capabilities(capabilities: &wgpu::SurfaceCapabilities) -> wgpu::SurfaceCapabilities {
    wgpu::SurfaceCapabilities {
        formats: capabilities.formats.clone(),
        format_capabilities: capabilities.format_capabilities.clone(),
        present_modes: capabilities.present_modes.clone(),
        alpha_modes: capabilities.alpha_modes.clone(),
        usages: capabilities.usages,
    }
}

fn texture(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    label: &str,
    pixels: &[u8],
    width: u32,
    height: u32,
) -> wgpu::Texture {
    device.create_texture_with_data(
        queue,
        &wgpu::TextureDescriptor {
            label: Some(label),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        },
        wgpu::util::TextureDataOrder::LayerMajor,
        pixels,
    )
}
