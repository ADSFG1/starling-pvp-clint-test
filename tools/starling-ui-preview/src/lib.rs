use eframe::egui::{
    self, Align2, Color32, FontId, Id, Layout, Margin, Pos2, Sense, Stroke, Vec2,
};

const ACCENT: Color32 = Color32::from_rgb(143, 105, 255);
const PANEL: Color32 = Color32::from_rgb(22, 24, 32);
const PANEL_RAISED: Color32 = Color32::from_rgb(31, 34, 45);
const MUTED: Color32 = Color32::from_rgb(145, 151, 168);

#[derive(Clone, Copy, PartialEq, Eq)]
enum Category {
    Combat,
    Movement,
    Visuals,
    Hud,
    Settings,
}

impl Category {
    const ALL: [Self; 5] = [
        Self::Combat,
        Self::Movement,
        Self::Visuals,
        Self::Hud,
        Self::Settings,
    ];

    fn label(self, arabic: bool) -> &'static str {
        match (self, arabic) {
            (Self::Combat, false) => "Combat",
            (Self::Movement, false) => "Movement",
            (Self::Visuals, false) => "Visuals",
            (Self::Hud, false) => "HUD",
            (Self::Settings, false) => "Settings",
            (Self::Combat, true) => "القتال",
            (Self::Movement, true) => "الحركة",
            (Self::Visuals, true) => "المظاهر",
            (Self::Hud, true) => "واجهة اللعب",
            (Self::Settings, true) => "الإعدادات",
        }
    }
}

struct Feature {
    category: Category,
    name: &'static str,
    description: &'static str,
    enabled: bool,
    amount: f32,
}

pub struct PreviewApp {
    menu_open: bool,
    orb_position: Pos2,
    category: Category,
    selected_feature: usize,
    arabic: bool,
    light_theme: bool,
    features: Vec<Feature>,
}

impl Default for PreviewApp {
    fn default() -> Self {
        Self {
            menu_open: true,
            orb_position: Pos2::new(18.0, 150.0),
            category: Category::Combat,
            selected_feature: 0,
            arabic: false,
            light_theme: false,
            features: vec![
                Feature {
                    category: Category::Combat,
                    name: "CPS Counter",
                    description: "Displays clicks per second.",
                    enabled: true,
                    amount: 1.0,
                },
                Feature {
                    category: Category::Combat,
                    name: "Hit Color",
                    description: "Changes the color of hit feedback.",
                    enabled: false,
                    amount: 0.65,
                },
                Feature {
                    category: Category::Movement,
                    name: "Keystrokes",
                    description: "Shows movement key presses.",
                    enabled: true,
                    amount: 1.0,
                },
                Feature {
                    category: Category::Visuals,
                    name: "Crosshair",
                    description: "Customizes the in-game crosshair.",
                    enabled: true,
                    amount: 0.8,
                },
                Feature {
                    category: Category::Hud,
                    name: "FPS Display",
                    description: "Shows the current frame rate.",
                    enabled: true,
                    amount: 1.0,
                },
                Feature {
                    category: Category::Hud,
                    name: "Armor HUD",
                    description: "Shows equipped armor items.",
                    enabled: false,
                    amount: 0.75,
                },
                Feature {
                    category: Category::Settings,
                    name: "Compact Layout",
                    description: "Reduces spacing between menu items.",
                    enabled: false,
                    amount: 0.5,
                },
            ],
        }
    }
}

impl PreviewApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let app = Self::default();
        cc.egui_ctx.set_visuals(if app.light_theme {
            egui::Visuals::light()
        } else {
            egui::Visuals::dark()
        });
        app
    }

    fn selected_index(&self) -> Option<usize> {
        self.features
            .iter()
            .enumerate()
            .filter(|(_, feature)| feature.category == self.category)
            .nth(self.selected_feature)
            .map(|(index, _)| index)
    }

    fn draw_menu(&mut self, ctx: &egui::Context) {
        let screen = ctx.content_rect();
        let panel_size = Vec2::new(
            (screen.width() - 36.0).clamp(560.0, 980.0),
            (screen.height() - 36.0).clamp(300.0, 620.0),
        );

        egui::Area::new(Id::new("starling-preview-panel"))
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .order(egui::Order::Middle)
            .show(ctx, |ui| {
                egui::Frame::new()
                    .fill(PANEL)
                    .stroke(Stroke::new(1.0, Color32::from_rgb(62, 66, 82)))
                    .corner_radius(14)
                    .inner_margin(Margin::same(12))
                    .show(ui, |ui| {
                        ui.set_min_size(panel_size);
                        ui.set_max_size(panel_size);

                        ui.horizontal(|ui| {
                            ui.label(
                                egui::RichText::new("STARLING")
                                    .size(18.0)
                                    .strong()
                                    .color(ACCENT),
                            );
                            ui.label(
                                egui::RichText::new("PVP CLIENT  •  UI PREVIEW")
                                    .size(10.0)
                                    .color(MUTED),
                            );
                            ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                                let theme_label = if self.light_theme { "Dark" } else { "Light" };
                                if ui.small_button(theme_label).clicked() {
                                    self.light_theme = !self.light_theme;
                                    ctx.set_visuals(if self.light_theme {
                                        egui::Visuals::light()
                                    } else {
                                        egui::Visuals::dark()
                                    });
                                }
                                if ui.small_button(if self.arabic { "EN" } else { "عربي" }).clicked() {
                                    self.arabic = !self.arabic;
                                }
                                if ui.small_button("×").clicked() {
                                    self.menu_open = false;
                                }
                            });
                        });

                        ui.add_space(8.0);
                        ui.separator();
                        ui.add_space(8.0);

                        let content_height = (panel_size.y - 78.0).max(180.0);
                        ui.horizontal(|ui| {
                            ui.allocate_ui_with_layout(
                                Vec2::new(142.0, content_height),
                                Layout::top_down(egui::Align::Min),
                                |ui| {
                                    ui.label(
                                        egui::RichText::new(if self.arabic { "الأقسام" } else { "CATEGORIES" })
                                            .size(10.0)
                                            .color(MUTED)
                                            .strong(),
                                    );
                                    ui.add_space(8.0);
                                    for category in Category::ALL {
                                        let selected = self.category == category;
                                        let button = egui::Button::new(
                                            egui::RichText::new(category.label(self.arabic))
                                                .color(if selected { Color32::WHITE } else { MUTED }),
                                        )
                                        .fill(if selected { ACCENT } else { PANEL_RAISED })
                                        .corner_radius(8);
                                        if ui.add_sized([132.0, 42.0], button).clicked() {
                                            self.category = category;
                                            self.selected_feature = 0;
                                        }
                                        ui.add_space(5.0);
                                    }
                                },
                            );

                            ui.separator();

                            ui.allocate_ui_with_layout(
                                Vec2::new(230.0, content_height),
                                Layout::top_down(egui::Align::Min),
                                |ui| {
                                    ui.label(
                                        egui::RichText::new(if self.arabic { "الميزات" } else { "FEATURES" })
                                            .size(10.0)
                                            .color(MUTED)
                                            .strong(),
                                    );
                                    ui.add_space(8.0);
                                    egui::ScrollArea::vertical()
                                        .id_salt("feature-list")
                                        .show(ui, |ui| {
                                            let mut visible_index = 0;
                                            for feature in &self.features {
                                                if feature.category != self.category {
                                                    continue;
                                                }
                                                let selected = visible_index == self.selected_feature;
                                                let title = if self.arabic {
                                                    match feature.name {
                                                        "CPS Counter" => "عداد CPS",
                                                        "Hit Color" => "لون الضربة",
                                                        "Keystrokes" => "أزرار الحركة",
                                                        "Crosshair" => "علامة التصويب",
                                                        "FPS Display" => "عرض FPS",
                                                        "Armor HUD" => "عرض الدرع",
                                                        "Compact Layout" => "تخطيط مضغوط",
                                                        _ => feature.name,
                                                    }
                                                } else {
                                                    feature.name
                                                };
                                                let response = ui.add_sized(
                                                    [214.0, 48.0],
                                                    egui::Button::new(
                                                        egui::RichText::new(title)
                                                            .color(if selected { Color32::WHITE } else { MUTED }),
                                                    )
                                                    .fill(if selected { PANEL_RAISED } else { PANEL }),
                                                    );
                                                if response.clicked() {
                                                    self.selected_feature = visible_index;
                                                }
                                                visible_index += 1;
                                            }
                                        });
                                },
                            );

                            ui.separator();

                            ui.allocate_ui_with_layout(
                                Vec2::new((panel_size.x - 430.0).max(180.0), content_height),
                                Layout::top_down(egui::Align::Min),
                                |ui| {
                                    ui.label(
                                        egui::RichText::new(if self.arabic { "إعدادات الميزة" } else { "FEATURE SETTINGS" })
                                            .size(10.0)
                                            .color(MUTED)
                                            .strong(),
                                    );
                                    ui.add_space(8.0);

                                    if let Some(index) = self.selected_index() {
                                        let feature = &mut self.features[index];
                                        ui.heading(feature.name);
                                        ui.label(
                                            egui::RichText::new(feature.description)
                                                .color(MUTED)
                                                .size(12.0),
                                        );
                                        ui.add_space(18.0);
                                        ui.checkbox(
                                            &mut feature.enabled,
                                            if self.arabic { "تفعيل الميزة" } else { "Enabled" },
                                        );
                                        ui.add_space(14.0);
                                        ui.label(if self.arabic { "الحجم" } else { "Size" });
                                        ui.add(
                                            egui::Slider::new(&mut feature.amount, 0.25..=1.75)
                                                .show_value(true),
                                        );
                                        ui.add_space(12.0);
                                        ui.label(
                                            egui::RichText::new(if self.arabic {
                                                "هذه بيانات تجريبية فقط؛ لا تغيّر إعدادات اللعبة."
                                            } else {
                                                "Preview values only. No game settings are changed."
                                            })
                                            .size(11.0)
                                            .color(MUTED),
                                        );
                                    } else {
                                        ui.label(if self.arabic { "اختر ميزة لعرض إعداداتها." } else { "Select a feature to inspect its settings." });
                                    }
                                },
                            );
                        });
                    });
            });
    }

    fn draw_orb(&mut self, ctx: &egui::Context) {
        egui::Area::new(Id::new("starling-floating-orb"))
            .fixed_pos(self.orb_position)
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                let (rect, response) =
                    ui.allocate_exact_size(Vec2::splat(56.0), Sense::click_and_drag());
                if response.dragged() {
                    if let Some(pointer) = response.interact_pointer_pos() {
                        self.orb_position = pointer - rect.size() * 0.5;
                    }
                }
                ui.painter().circle_filled(rect.center(), 25.0, ACCENT);
                ui.painter().circle_stroke(
                    rect.center(),
                    25.0,
                    Stroke::new(2.0, Color32::from_rgb(205, 190, 255)),
                );
                ui.painter().text(
                    rect.center(),
                    Align2::CENTER_CENTER,
                    "S",
                    FontId::proportional(24.0),
                    Color32::WHITE,
                );
                if response.clicked() {
                    self.menu_open = !self.menu_open;
                }
            });
    }
}

impl eframe::App for PreviewApp {
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(if self.light_theme {
                Color32::from_rgb(235, 237, 243)
            } else {
                Color32::from_rgb(13, 15, 21)
            }))
            .show(&ctx, |ui| {
                ui.centered_and_justified(|ui| {
                    ui.label(
                        egui::RichText::new(if self.arabic {
                            "معاينة واجهة Starling PvP — اسحب الكرة لِنقلها"
                        } else {
                            "Starling PvP UI preview — drag the orb to move it"
                        })
                        .color(MUTED),
                    );
                });
            });

        if self.menu_open {
            self.draw_menu(&ctx);
        }
        self.draw_orb(&ctx);
        let _ = frame;
    }
}

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
fn android_main(app: winit::platform::android::activity::AndroidApp) {
    let options = eframe::NativeOptions {
        android_app: Some(app),
        ..Default::default()
    };
    eframe::run_native(
        "Starling PvP UI Preview",
        options,
        Box::new(|cc| Ok(Box::new(PreviewApp::new(cc)))),
    )
    .expect("Starling PvP UI preview failed to start");
}
