use std::collections::VecDeque;
use std::time::{Duration, Instant};

use egui::{
    Align, Align2, Color32, FontId, Layout, Pos2, Rect, RichText, Sense, Stroke, Vec2,
};
use novahub_core::circularity::{CircularitySession, RotationCircularitySession, StickPoint};
use novahub_core::model::{Buttons, Gamepad, Normalize};
use novahub_core::modes::ControllerModes;
use novahub_core::transport::PhysicalConnection;
use novahub_core::monitor::{ControllerMonitor, SlotSnapshot, SLOT_COUNT};
use novahub_platform::hidraw;
use novahub_platform::{LinuxControllerApi, SlotDevice};

use crate::controller;
use crate::i18n;
use crate::svg;
use crate::settings::{self, Settings};
use crate::theme::{theme_labels, themes, Theme};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Test,
    Settings,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Vibration {
    Timed,
    Continuous,
}

pub struct NovaHubApp {
    monitor: ControllerMonitor,
    devices: Vec<SlotDevice>,
    hid: Vec<hidraw::HidInterface>,
    snapshot: [SlotSnapshot; SLOT_COUNT],
    selected_slot: usize,
    page: Page,
    themes: Vec<Theme>,
    theme_index: usize,
    language: String,
    settings: Settings,
    intensity: f32,
    vibration: Option<Vibration>,
    vibration_started: Instant,
    left_trail: VecDeque<StickPoint>,
    right_trail: VecDeque<StickPoint>,
    circularity: CircularitySession,
    rotation: RotationCircularitySession,
    last_poll: Instant,
    last_inventory: Instant,
    toast: Option<(String, Instant)>,
    art: controller::Artwork,
    /// Transport picked by hand for one session, mirroring the original
    /// "ChooseConnection" menu for unresolved USB links.
    session_connections: std::collections::HashMap<(usize, u64), PhysicalConnection>,
    frame: u64,
}

impl NovaHubApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let settings = settings::load();
        let themes = themes();
        let theme_index = themes
            .iter()
            .position(|theme| theme.key == settings.theme)
            .unwrap_or(5);
        apply_fonts(&cc.egui_ctx);
        let mut api = LinuxControllerApi::new().expect("no se pudo iniciar gilrs");
        let devices = api.devices();
        let monitor = ControllerMonitor::new(Box::new(api));
        let snapshot = monitor.snapshot();
        let art = controller::Artwork::load(&cc.egui_ctx);
        Self {
            monitor,
            devices,
            hid: hidraw::scan(),
            snapshot,
            selected_slot: std::env::var("NOVAHUB_START_SLOT")
                .ok()
                .and_then(|value| value.parse().ok())
                .filter(|slot| *slot < SLOT_COUNT)
                .unwrap_or(0),
            page: if std::env::var("NOVAHUB_START_PAGE").as_deref() == Ok("settings") {
                Page::Settings
            } else {
                Page::Test
            },
            themes,
            theme_index,
            language: settings.language.clone(),
            settings,
            intensity: 25.0,
            vibration: None,
            vibration_started: Instant::now(),
            left_trail: VecDeque::new(),
            right_trail: VecDeque::new(),
            circularity: CircularitySession::default(),
            rotation: RotationCircularitySession::default(),
            last_poll: Instant::now(),
            last_inventory: Instant::now(),
            toast: None,
            art,
            session_connections: std::collections::HashMap::new(),
            frame: 0,
        }
    }

    fn theme(&self) -> &Theme {
        &self.themes[self.theme_index]
    }

    fn t<'a>(&self, key: &'a str) -> &'a str {
        i18n::t(&self.language, key)
    }

    fn displayed_transport(&self, slot: usize) -> Option<PhysicalConnection> {
        let snapshot = &self.snapshot[slot];
        let session = snapshot.session?;
        if let Some(chosen) = self.session_connections.get(&(slot, session)) {
            return Some(*chosen);
        }
        self.devices
            .iter()
            .find(|device| device.slot == slot as u32)
            .map(|device| device.transport)
    }

    fn slot_label(&self, slot: usize) -> String {
        let device = self.devices.iter().find(|device| device.slot == slot as u32);
        let name = device
            .and_then(|device| {
                device.vendor_id.zip(device.product_id).and_then(|(vendor, product)| {
                    ControllerModes::display_name(
                        vendor,
                        product,
                        self.displayed_transport(slot).unwrap_or(device.transport),
                    )
                })
            })
            .or_else(|| device.map(|device| device.name.as_str()))
            .unwrap_or("");
        if name.is_empty() {
            format!("{} {}", self.t("Controller"), slot + 1)
        } else {
            format!("{} {} · {}", self.t("Controller"), slot + 1, name)
        }
    }

    fn poll(&mut self) {
        let now = Instant::now();
        if now.duration_since(self.last_poll) >= Duration::from_millis(8) {
            self.monitor.poll(now);
            self.monitor.tick(now);
            self.snapshot = self.monitor.snapshot();
            self.last_poll = now;
        }
        if now.duration_since(self.last_inventory) >= Duration::from_secs(2) {
            self.last_inventory = now;
            self.hid = hidraw::scan();
            self.devices = novahub_platform::scan_devices();
        }

        let input = self.snapshot[self.selected_slot].input.map(|state| state.gamepad);
        if let Some(pad) = input {
            push_trail(&mut self.left_trail, Normalize::axis(pad.lx), Normalize::axis(pad.ly));
            push_trail(&mut self.right_trail, Normalize::axis(pad.rx), Normalize::axis(pad.ry));
            self.circularity.observe(&pad);
            self.rotation.observe(&pad);
        } else {
            self.left_trail.clear();
            self.right_trail.clear();
        }

        if self.vibration == Some(Vibration::Timed)
            && self.vibration_started.elapsed() >= Duration::from_secs(1)
        {
            self.monitor.stop_vibration();
            self.vibration = None;
        }
        if self.snapshot[self.selected_slot].session.is_none() && self.vibration.is_some() {
            self.monitor.stop_vibration();
            self.vibration = None;
        }
        if let Some((_, at)) = self.toast {
            if at.elapsed() > Duration::from_secs(4) {
                self.toast = None;
            }
        }
    }

    fn start_vibration(&mut self, left: f32, right: f32, continuous: bool) {
        let slot = self.snapshot[self.selected_slot].clone();
        let Some(session) = slot.session else {
            self.toast = Some((self.t("NoActiveSession").to_string(), Instant::now()));
            return;
        };
        let left = (left * self.intensity / 100.0).clamp(0.0, 1.0) as f64;
        let right = (right * self.intensity / 100.0).clamp(0.0, 1.0) as f64;
        if self.monitor.start_vibration(
            slot.slot,
            session,
            left,
            right,
            Duration::from_secs(1),
            continuous,
        ) {
            self.vibration = Some(if continuous { Vibration::Continuous } else { Vibration::Timed });
            self.vibration_started = Instant::now();
        } else {
            self.vibration = None;
            self.toast = Some((
                self.t("VibrationUnavailable").to_string(),
                Instant::now(),
            ));
        }
    }

    fn stop_vibration(&mut self) {
        self.monitor.stop_vibration();
        self.vibration = None;
    }

    fn set_theme(&mut self, index: usize) {
        self.theme_index = index;
        self.settings.theme = self.themes[index].key.to_string();
        settings::save(&self.settings);
    }

    fn set_language(&mut self, language: &str) {
        self.language = language.to_string();
        self.settings.language = language.to_string();
        settings::save(&self.settings);
    }

    fn title_bar(&mut self, ui: &mut egui::Ui) {
        let theme = self.theme().clone();
        let bar = egui::Panel::top("titlebar")
            .exact_size(50.0)
            .frame(
                egui::Frame::default()
                    .fill(theme.panel)
                    .stroke(Stroke::new(1.0, theme.border))
                    .inner_margin(egui::Margin::symmetric(10, 0)),
            )
            .show(ui, |ui| {
                ui.horizontal_centered(|ui| {
                    let uv = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
                    let (icon_rect, _) = ui.allocate_exact_size(Vec2::splat(32.0), Sense::hover());
                    ui.painter().image(
                        self.art.app_icon.id(),
                        icon_rect,
                        uv,
                        Color32::WHITE,
                    );
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new("Nova Linux")
                            .size(18.0)
                            .strong()
                            .color(theme.text_primary),
                    );
                    ui.add_space(4.0);

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if title_button(ui, &theme, "✕").clicked() {
                            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                        }
                        let maximized = ui.ctx().input(|input| input.viewport().maximized.unwrap_or(false));
                        if title_button(ui, &theme, if maximized { "❐" } else { "▢" }).clicked() {
                            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Maximized(!maximized));
                        }
                        if title_button(ui, &theme, "—").clicked() {
                            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Minimized(true));
                        }
                        if title_button(ui, &theme, "⚙").clicked() {
                            self.page = if self.page == Page::Test {
                                Page::Settings
                            } else {
                                Page::Test
                            };
                        }
                    });
                });
            });
        // Frameless window: the logo area doubles as the drag handle.
        let drag_rect = Rect::from_min_size(bar.response.rect.min, Vec2::new(230.0, 50.0));
        let drag = ui.interact(drag_rect, egui::Id::unique("title-drag"), Sense::drag());
        if drag.drag_started() {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
        }
    }

    fn test_page(&mut self, ui: &mut egui::Ui) {
        let theme = self.theme().clone();
        if self.snapshot[self.selected_slot].input.is_none() {
            if let Some(slot) = (0..SLOT_COUNT).find(|slot| self.snapshot[*slot].input.is_some()) {
                self.selected_slot = slot;
            }
        }
        let input = self.snapshot[self.selected_slot].input.map(|state| state.gamepad);
        let connected = input.is_some();

        // Slot tabs.
        egui::Frame::default()
            .fill(theme.panel)
            .corner_radius(16)
            .inner_margin(egui::Margin::same(20))
            .show(ui, |ui| {
                let active: Vec<usize> = (0..SLOT_COUNT)
                    .filter(|slot| self.snapshot[*slot].input.is_some())
                    .collect();
                if active.len() > 1 {
                    let width = ((ui.available_width() - 8.0 * (active.len() as f32 - 1.0))
                        / active.len() as f32)
                        .max(140.0);
                    ui.horizontal(|ui| {
                        for slot in active {
                            let selected = slot == self.selected_slot;
                            let label = self.slot_label(slot);
                            let text = RichText::new(label).size(13.0).color(if selected {
                                theme.text_primary
                            } else {
                                theme.text_muted
                            });
                            let button = egui::Button::new(text)
                                .fill(if selected { theme.selected } else { theme.surface })
                                .stroke(Stroke::new(
                                    1.0,
                                    if selected { theme.accent } else { theme.border },
                                ))
                                .min_size(Vec2::new(width, 44.0));
                            if ui.add(button).clicked() {
                                self.selected_slot = slot;
                            }
                        }
                    });
                    ui.add_space(14.0);
                }

                if !connected {
                    self.empty_state(ui, &theme);
                } else {
                    self.tester(ui, &theme, input);
                }
            });

        if connected {
            ui.add_space(12.0);
            self.combinations(ui, &theme);
        }
    }

    fn empty_state(&self, ui: &mut egui::Ui, theme: &Theme) {
        ui.allocate_ui_with_layout(
            Vec2::new(ui.available_width(), 540.0),
            Layout::top_down(Align::Center),
            |ui| {
                ui.add_space(24.0);
                let (rect, _) = ui.allocate_exact_size(Vec2::splat(62.0), Sense::hover());
                ui.painter().circle_filled(rect.center(), 31.0, theme.surface);
                ui.painter().circle_stroke(
                    rect.center(),
                    31.0,
                    Stroke::new(2.0, theme.accent),
                );
                ui.painter().text(
                    rect.center(),
                    Align2::CENTER_CENTER,
                    "↻",
                    FontId::proportional(34.0),
                    theme.accent,
                );
                ui.add_space(18.0);
                let size = Vec2::new(510.0, 320.0);
                let (response, painter) =
                    ui.allocate_painter(size, Sense::hover());
                let opacity = 0.55;
                controller::draw(&painter, response.rect, None, &fade(theme, opacity), &self.art);
                ui.add_space(8.0);
                ui.label(
                    RichText::new(self.t("ConnectController"))
                        .size(17.0)
                        .strong()
                        .color(theme.text_primary),
                );
                ui.add_space(6.0);
                ui.label(
                    RichText::new(self.t("ProbeHint"))
                        .size(12.0)
                        .color(theme.text_secondary),
                );
                ui.label(
                    RichText::new(self.t("ReadOnly"))
                        .size(11.0)
                        .color(theme.text_muted),
                );
            },
        );
    }

    fn tester(&mut self, ui: &mut egui::Ui, theme: &Theme, input: Option<Gamepad>) {
        let pad = input.unwrap_or_default();
        ui.horizontal_top(|ui| {
            ui.allocate_ui_with_layout(
                Vec2::new(400.0, ui.available_height()),
                Layout::top_down(Align::Min),
                |ui| {
                    self.button_grid(ui, theme, &pad);
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        self.stick_plot(ui, theme, true);
                        self.stick_plot(ui, theme, false);
                    });
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        let precision = self.circularity.active();
                        let label = if precision {
                            self.t("StopTest")
                        } else {
                            self.t("PrecisionTest")
                        };
                        if ui
                            .add(
                                egui::Button::new(RichText::new(label).size(12.0))
                                    .fill(if precision { theme.active } else { theme.button })
                                    .stroke(Stroke::new(1.0, theme.button_border)),
                            )
                            .clicked()
                        {
                            self.circularity.set_active(!precision);
                        }
                        let rotation = self.rotation.active();
                        let label = if rotation {
                            self.t("StopTest")
                        } else {
                            self.t("CircularityTest")
                        };
                        if ui
                            .add(
                                egui::Button::new(RichText::new(label).size(12.0))
                                    .fill(if rotation { theme.active } else { theme.button })
                                    .stroke(Stroke::new(1.0, theme.button_border)),
                            )
                            .clicked()
                        {
                            self.rotation.set_active(!rotation);
                        }
                    });
                    ui.add_space(10.0);
                    self.vibration_panel(ui, theme);
                },
            );
            ui.add_space(24.0);
            ui.allocate_ui_with_layout(
                Vec2::new(ui.available_width(), ui.available_height()),
                Layout::top_down(Align::Center),
                |ui| {
                    self.status_badges(ui, theme);
                    ui.add_space(20.0);
                    let size = Vec2::new(ui.available_width().max(300.0), 370.0);
                    let (response, painter) = ui.allocate_painter(size, Sense::hover());
                    controller::draw(&painter, response.rect, Some(&pad), theme, &self.art);
                },
            );
        });
    }

    fn button_grid(&self, ui: &mut egui::Ui, theme: &Theme, pad: &Gamepad) {
        const LABELS: [&str; 16] = [
            "A", "B", "X", "Y", "LB", "RB", "LT", "RT", "LS", "RS", "View", "Menu", "↑", "↓",
            "←", "→",
        ];
        const BUTTONS: [Buttons; 16] = [
            Buttons::A,
            Buttons::B,
            Buttons::X,
            Buttons::Y,
            Buttons::LB,
            Buttons::RB,
            Buttons::empty(),
            Buttons::empty(),
            Buttons::LS,
            Buttons::RS,
            Buttons::View,
            Buttons::Menu,
            Buttons::Up,
            Buttons::Down,
            Buttons::Left,
            Buttons::Right,
        ];
        egui::Grid::new("button-grid")
            .num_columns(4)
            .spacing(Vec2::new(4.0, 4.0))
            .show(ui, |ui| {
                for index in 0..16 {
                    let value = if index == 6 {
                        pad.lt as f32 / 255.0
                    } else if index == 7 {
                        pad.rt as f32 / 255.0
                    } else if pad.buttons.contains(BUTTONS[index]) {
                        1.0
                    } else {
                        0.0
                    };
                    let active = value > 0.0;
                    let size = Vec2::new(94.0, 40.0);
                    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
                    let painter = ui.painter();
                    painter.rect_filled(
                        rect,
                        5,
                        if active { theme.selected } else { theme.surface },
                    );
                    painter.rect_stroke(
                        rect,
                        5,
                        Stroke::new(1.0, if active { theme.accent } else { theme.border }),
                        egui::StrokeKind::Inside,
                    );
                    painter.text(
                        rect.left_top() + Vec2::new(9.0, 4.0),
                        Align2::LEFT_TOP,
                        LABELS[index],
                        FontId::proportional(10.0),
                        theme.text_muted,
                    );
                    painter.text(
                        rect.left_bottom() + Vec2::new(9.0, -4.0),
                        Align2::LEFT_BOTTOM,
                        format!("{value:.2}"),
                        FontId::proportional(14.0),
                        if active { theme.text_primary } else { theme.text_secondary },
                    );
                    if index % 4 == 3 {
                        ui.end_row();
                    }
                }
            });
    }

    fn stick_plot(&mut self, ui: &mut egui::Ui, theme: &Theme, left: bool) {
        // Port of `StickPlot.cs`: a 190x144 control whose circle is centred at
        // (width/2, 67) with a 54 px radius, independent of the widget size.
        let size = Vec2::new(190.0, 144.0);
        let (response, painter) = ui.allocate_painter(size, Sense::hover());
        let rect = response.rect;
        let scale = (rect.width() / 190.0).min(rect.height() / 144.0);
        let center = Pos2::new(rect.center().x, rect.top() + 67.0 * scale);
        let radius = 54.0 * scale;
        let muted = theme.controller_detail;
        let border_strong = theme.border_strong;
        painter.circle_filled(center, radius, theme.window_bg);

        let pad = self.snapshot[self.selected_slot]
            .input
            .map(|state| state.gamepad);
        let (x, y) = pad
            .map(|pad| {
                if left {
                    (Normalize::axis(pad.lx), Normalize::axis(pad.ly))
                } else {
                    (Normalize::axis(pad.rx), Normalize::axis(pad.ry))
                }
            })
            .unwrap_or((0.0, 0.0));

        if self.rotation.active() {
            let result = if left {
                self.rotation.left()
            } else {
                self.rotation.right()
            };
            let count = result.radii.len();
            if count > 0 {
                let step = std::f32::consts::TAU / count as f32;
                for (index, value) in result.radii.iter().enumerate() {
                    let Some(measured) = value else { continue };
                    let shown = (*measured as f32).min(1.0);
                    let start = index as f32 * step + 0.012;
                    let end = (index + 1) as f32 * step - 0.012;
                    let p1 = Pos2::new(
                        center.x + start.cos() * radius * shown,
                        center.y - start.sin() * radius * shown,
                    );
                    let p2 = Pos2::new(
                        center.x + end.cos() * radius * shown,
                        center.y - end.sin() * radius * shown,
                    );
                    let color = if *measured >= 1.0 {
                        theme.circularity_beyond
                    } else {
                        theme.circularity_within
                    };
                    svg::fill_polygon(
                        &painter,
                        &[center, p1, p2],
                        Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 209),
                    );
                }
            }
        }

        painter.line_segment(
            [
                Pos2::new(center.x - radius, center.y),
                Pos2::new(center.x + radius, center.y),
            ],
            Stroke::new(1.0 * scale, muted),
        );
        painter.line_segment(
            [
                Pos2::new(center.x, center.y - radius),
                Pos2::new(center.x, center.y + radius),
            ],
            Stroke::new(1.0 * scale, muted),
        );
        painter.circle_stroke(center, radius, Stroke::new(1.5 * scale, border_strong));

        let trail = if left { &self.left_trail } else { &self.right_trail };
        let mut points = Vec::with_capacity(trail.len());
        for point in trail {
            points.push(Pos2::new(
                center.x + point.x as f32 * radius,
                center.y - point.y as f32 * radius,
            ));
        }
        if points.len() >= 2 {
            painter.add(egui::Shape::line(
                points.clone(),
                Stroke::new(1.0 * scale, theme.accent),
            ));
        }
        if pad.is_some() {
            let point = Pos2::new(center.x + x as f32 * radius, center.y - y as f32 * radius);
            painter.circle_filled(point, 4.0 * scale, theme.accent);
        }

        if self.rotation.active() {
            let result = if left {
                self.rotation.left()
            } else {
                self.rotation.right()
            };
            if let Some(error) = result.average_error_percent {
                painter.circle_filled(center, 28.0 * scale, theme.panel);
                painter.circle_stroke(
                    center,
                    28.0 * scale,
                    Stroke::new(1.0 * scale, border_strong),
                );
                painter.text(
                    center - Vec2::new(0.0, 9.0 * scale),
                    Align2::CENTER_CENTER,
                    "Erro médio",
                    FontId::proportional(9.0 * scale),
                    theme.text_primary,
                );
                painter.text(
                    center + Vec2::new(0.0, 7.0 * scale),
                    Align2::CENTER_CENTER,
                    format!("{error:.1}%").replace('.', ","),
                    FontId::proportional(17.0 * scale),
                    theme.text_primary,
                );
            }
        }

        let label = if pad.is_some() {
            format!(
                "X {}   Y {}",
                format!("{x:.3}").replace('.', ","),
                format!("{y:.3}").replace('.', ",")
            )
        } else {
            "X —   Y —".to_string()
        };
        painter.text(
            Pos2::new(center.x, rect.top() + 134.0 * scale),
            Align2::CENTER_CENTER,
            label,
            FontId::monospace(11.0 * scale),
            theme.text_secondary,
        );
    }

    fn vibration_panel(&mut self, ui: &mut egui::Ui, theme: &Theme) {
        ui.separator();
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(self.t("Vibration"))
                    .strong()
                    .color(theme.text_primary),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(
                    RichText::new(self.t("OneSecond"))
                        .size(12.0)
                        .color(theme.text_secondary),
                );
            });
        });
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            let width = (ui.available_width() - 46.0).max(80.0);
            ui.add_sized(
                [width, 18.0],
                egui::Slider::new(&mut self.intensity, 0.0..=100.0)
                    .show_value(false)
                    .trailing_fill(true),
            );
            ui.add_space(4.0);
            ui.allocate_ui_with_layout(
                Vec2::new(42.0, 18.0),
                Layout::right_to_left(Align::Center),
                |ui| {
                    ui.label(
                        RichText::new(format!("{:.0}%", self.intensity))
                            .size(12.0)
                            .color(theme.text_primary),
                    );
                },
            );
        });
        ui.add_space(8.0);
        let mut action: Option<(f32, f32, bool)> = None;
        let continuous = self.vibration == Some(Vibration::Continuous);
        ui.columns(4, |columns| {
            let labels = [
                (self.t("Left"), Some((1.0, 0.0, false))),
                (self.t("Right"), Some((0.0, 1.0, false))),
                (self.t("Both"), Some((1.0, 1.0, false))),
            ];
            for (index, (label, value)) in labels.into_iter().enumerate() {
                let width = columns[index].available_width();
                let button = egui::Button::new(RichText::new(label).size(12.0))
                    .fill(Color32::TRANSPARENT)
                    .stroke(Stroke::new(1.0, theme.border))
                    .min_size(Vec2::new(width, 32.0));
                if columns[index].add(button).clicked() {
                    action = value;
                }
            }
            let width = columns[3].available_width();
            let label = if continuous { self.t("Stop") } else { self.t("Continuous") };
            let button = egui::Button::new(RichText::new(label).size(11.0))
                .fill(if continuous { theme.active } else { theme.button })
                .min_size(Vec2::new(width, 32.0));
            if columns[3].add(button).clicked() {
                if continuous {
                    self.stop_vibration();
                } else {
                    action = Some((1.0, 1.0, true));
                }
            }
        });
        if let Some((left, right, continuous)) = action {
            self.start_vibration(left, right, continuous);
        }
    }

    fn status_badges(&mut self, ui: &mut egui::Ui, theme: &Theme) {
        let slot = self.snapshot[self.selected_slot].clone();
        ui.horizontal(|ui| {
            egui::Frame::default()
                .fill(theme.surface)
                .stroke(Stroke::new(1.0, theme.border))
                .corner_radius(6)
                .inner_margin(egui::Margin::symmetric(9, 4))
                .show(ui, |ui| {
                    ui.label(
                        RichText::new(self.t("Connection"))
                            .size(11.0)
                            .color(theme.text_secondary),
                    );
                    let transport = self.displayed_transport(self.selected_slot);
                    let unresolved = matches!(
                        transport,
                        Some(PhysicalConnection::Unknown | PhysicalConnection::UsbUnresolved)
                    );
                    let (icon_rect, response) =
                        ui.allocate_exact_size(Vec2::new(34.0, 30.0), Sense::click());
                    draw_connection_icon(
                        ui.painter(),
                        icon_rect,
                        transport,
                        theme.accent,
                        theme.text_primary,
                    );
                    if unresolved && slot.session.is_some() {
                        let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
                        egui::Popup::menu(&response).show(|ui| {
                            ui.set_min_width(150.0);
                            if ui.button(self.t("UsbCable")).clicked() {
                                self.session_connections.insert(
                                    (self.selected_slot, slot.session.unwrap()),
                                    PhysicalConnection::UsbCable,
                                );
                                ui.close();
                            }
                            if ui.button("Dongle 2,4 GHz").clicked() {
                                self.session_connections.insert(
                                    (self.selected_slot, slot.session.unwrap()),
                                    PhysicalConnection::Dongle24Ghz,
                                );
                                ui.close();
                            }
                        });
                    }
                });
            ui.add_space(8.0);
            egui::Frame::default()
                .fill(theme.surface)
                .stroke(Stroke::new(1.0, theme.border))
                .corner_radius(6)
                .inner_margin(egui::Margin::symmetric(10, 5))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(self.t("Battery"))
                                .size(11.0)
                                .color(theme.text_secondary),
                        );
                        // Original: 1.5 px border, 4 px radius, 3 px padding.
                        egui::Frame::default()
                            .stroke(Stroke::new(1.5, theme.inactive))
                            .corner_radius(4)
                            .inner_margin(egui::Margin::same(3))
                            .show(ui, |ui| {
                                self.battery_bars(ui, theme, &slot);
                            });
                        let (cap, _) =
                            ui.allocate_exact_size(Vec2::new(3.0, 10.0), Sense::hover());
                        ui.painter().rect_filled(cap, 2, theme.inactive);
                    });
                });
        });
    }

    fn battery_bars(&self, ui: &mut egui::Ui, theme: &Theme, slot: &SlotSnapshot) {
        // The original draws three 13x18 segments and a "?" in the middle when
        // the level is unknown. No textual label is shown.
        let level = slot.battery.level();
        let filled = level.map(|level| level.index()).unwrap_or(0);
        // Three 13x18 segments with a 1 px margin, exactly as the original.
        let (rect, _) = ui.allocate_exact_size(Vec2::new(45.0, 20.0), Sense::hover());
        let painter = ui.painter();
        for index in 0..3 {
            let bar = Rect::from_min_size(
                rect.min + Vec2::new(1.0 + index as f32 * 15.0, 1.0),
                Vec2::new(13.0, 18.0),
            );
            painter.rect_filled(
                bar,
                2,
                if level.is_some() && index < filled {
                    theme.accent
                } else {
                    theme.border
                },
            );
            if level.is_none() && index == 1 {
                painter.text(
                    bar.center(),
                    Align2::CENTER_CENTER,
                    "?",
                    FontId::proportional(12.0),
                    theme.inactive,
                );
            }
        }
    }

    fn combinations(&self, ui: &mut egui::Ui, theme: &Theme) {
        egui::Frame::default()
            .fill(theme.panel)
            .corner_radius(16)
            .inner_margin(egui::Margin::same(16))
            .show(ui, |ui| {
                ui.label(
                    RichText::new(self.t("ButtonCombinations"))
                        .size(18.0)
                        .strong()
                        .color(theme.text_primary),
                );
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    for (kind, title, help) in [
                        ("Vibration", self.t("VibrationIntensity"), self.t("VibrationIntensityHelp")),
                        ("Connection", self.t("ConnectionMode"), self.t("ConnectionModeHelp")),
                        ("Deadzone", self.t("StickDeadzone"), self.t("StickDeadzoneHelp")),
                        ("Layout", self.t("SwapLayout"), self.t("SwapLayoutHelp")),
                        ("Turbo", "Turbo", self.t("TurboHelp")),
                    ] {
                        combination_card(ui, theme, &self.language, kind, title, help);
                    }
                });
            });
    }

    fn settings_page(&mut self, ui: &mut egui::Ui) {
        let theme = self.theme().clone();
        egui::Frame::default()
            .fill(theme.panel)
            .stroke(Stroke::new(1.0, theme.border))
            .corner_radius(16)
            .inner_margin(egui::Margin::same(28))
            .show(ui, |ui| {
                if ui.button(self.t("Back")).clicked() {
                    self.page = Page::Test;
                }
                ui.add_space(12.0);
                ui.label(
                    RichText::new(self.t("Settings"))
                        .size(26.0)
                        .strong()
                        .color(theme.text_primary),
                );
                ui.add_space(20.0);

                section(ui, &theme, self.t("Appearance"));
                egui::Frame::default()
                    .fill(theme.surface)
                    .stroke(Stroke::new(1.0, theme.border))
                    .corner_radius(10)
                    .inner_margin(egui::Margin::same(18))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.vertical(|ui| {
                                ui.label(
                                    RichText::new(self.t("ApplicationTheme"))
                                        .size(15.0)
                                        .strong()
                                        .color(theme.text_primary),
                                );
                                ui.label(
                                    RichText::new(self.t("ApplicationThemeHelp"))
                                        .size(12.0)
                                        .color(theme.text_secondary),
                                );
                            });
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                let labels = theme_labels(&self.language);
                                let selected = labels
                                    .iter()
                                    .find(|(key, _)| *key == self.themes[self.theme_index].key)
                                    .map(|(_, label)| *label)
                                    .unwrap_or("—");
                                let mut choice = self.theme_index;
                                egui::ComboBox::from_id_salt("theme")
                                    .selected_text(selected)
                                    .width(240.0)
                                    .show_ui(ui, |ui| {
                                        for (index, (_, label)) in labels.iter().enumerate() {
                                            ui.selectable_value(&mut choice, index, *label);
                                        }
                                    });
                                if choice != self.theme_index {
                                    self.set_theme(choice);
                                }
                            });
                        });
                    });

                ui.add_space(18.0);
                section(ui, &theme, self.t("Language"));
                egui::Frame::default()
                    .fill(theme.surface)
                    .stroke(Stroke::new(1.0, theme.border))
                    .corner_radius(10)
                    .inner_margin(egui::Margin::same(18))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.vertical(|ui| {
                                ui.label(
                                    RichText::new(self.t("Language"))
                                        .size(15.0)
                                        .strong()
                                        .color(theme.text_primary),
                                );
                                ui.label(
                                    RichText::new(self.t("LanguageHelp"))
                                        .size(12.0)
                                        .color(theme.text_secondary),
                                );
                            });
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                let current = i18n::language_name(&self.language);
                                let mut choice = self.language.clone();
                                egui::ComboBox::from_id_salt("language")
                                    .selected_text(current)
                                    .width(240.0)
                                    .show_ui(ui, |ui| {
                                        for (key, label) in i18n::languages() {
                                            ui.selectable_value(&mut choice, key.to_string(), label);
                                        }
                                    });
                                if choice != self.language {
                                    self.set_language(&choice);
                                }
                            });
                        });
                    });

                ui.add_space(18.0);
                section(ui, &theme, "Nova Linux");
                egui::Frame::default()
                    .fill(theme.surface)
                    .stroke(Stroke::new(1.0, theme.border))
                    .corner_radius(10)
                    .inner_margin(egui::Margin::same(18))
                    .show(ui, |ui| {
                        ui.label(
                            RichText::new(self.t("LinuxOnly"))
                                .size(12.0)
                                .color(theme.text_secondary),
                        );
                        ui.label(
                            RichText::new(self.t("ReadOnly"))
                                .size(11.0)
                                .color(theme.text_muted),
                        );
                        ui.add_space(8.0);
                        for interface in &self.hid {
                            let tag = if interface.is_gamesir_vendor_channel() {
                                "vendor"
                            } else if interface.is_switch_input() {
                                "switch"
                            } else if interface.is_ds4_input() {
                                "ds4"
                            } else {
                                ""
                            };
                            if tag.is_empty() {
                                continue;
                            }
                            ui.label(
                                RichText::new(format!(
                                    "{} · {:04X}:{:04X} · usage {:04X}:{:04X} · {} bytes · {}",
                                    interface.devnode.display(),
                                    interface.vendor_id,
                                    interface.product_id,
                                    interface.usage_page,
                                    interface.usage,
                                    interface.report_bytes,
                                    tag
                                ))
                                .size(11.0)
                                .color(theme.text_secondary),
                            );
                        }
                    });
            });
    }
}

impl eframe::App for NovaHubApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.frame += 1;
        self.poll();
        // Keyboard shortcuts mirror the two top-level pages.
        if ui.input(|i| i.key_pressed(egui::Key::F1)) {
            self.page = Page::Test;
        }
        if ui.input(|i| i.key_pressed(egui::Key::F2)) {
            self.page = Page::Settings;
        }
        if ui.input(|i| i.key_pressed(egui::Key::F3)) {
            // Cycle through slots that currently have input; handy with
            // several controllers and for automated checks.
            let active: Vec<usize> = (0..SLOT_COUNT)
                .filter(|slot| self.snapshot[*slot].input.is_some())
                .collect();
            if let Some(position) = active.iter().position(|slot| *slot == self.selected_slot) {
                if !active.is_empty() {
                    self.selected_slot = active[(position + 1) % active.len()];
                }
            } else if let Some(slot) = active.first() {
                self.selected_slot = *slot;
            }
        }
        let theme = self.theme().clone();
        ui.ctx().all_styles_mut(|style| {
            style.visuals.panel_fill = theme.window_bg;
            style.visuals.window_fill = theme.panel;
            style.visuals.override_text_color = Some(theme.text_primary);
            style.visuals.widgets.inactive.bg_fill = theme.surface;
            style.visuals.widgets.inactive.weak_bg_fill = theme.input;
            style.visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, theme.text_primary);
            style.visuals.widgets.hovered.bg_fill = theme.hover_surface;
            style.visuals.widgets.hovered.weak_bg_fill = theme.toggle;
            style.visuals.window_stroke = Stroke::new(1.0, theme.border_strong);
            style.visuals.widgets.active.bg_fill = theme.active_surface;
            style.visuals.selection.bg_fill = theme.selected;
            style.visuals.selection.stroke = Stroke::new(1.0, theme.accent);
        });

        self.title_bar(ui);
        egui::CentralPanel::default_margins()
            .frame(
                egui::Frame::default()
                    .fill(theme.window_bg)
                    .inner_margin(egui::Margin::symmetric(32, 12)),
            )
            .show(ui, |ui| {
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| match self.page {
                        Page::Test => self.test_page(ui),
                        Page::Settings => self.settings_page(ui),
                    });
            });

        // Frameless resize grip in the bottom-right corner.
        let grip = Rect::from_min_size(
            ui.max_rect().right_bottom() - Vec2::splat(18.0),
            Vec2::splat(18.0),
        );
        let grip_response = ui.interact(
            grip,
            egui::Id::unique("resize-south-east"),
            Sense::drag(),
        );
        if grip_response.drag_started() {
            ui.ctx()
                .send_viewport_cmd(egui::ViewportCommand::BeginResize(
                    egui::ResizeDirection::SouthEast,
                ));
        }
        let painter = ui.painter();
        for offset in [5.0, 9.0, 13.0] {
            painter.line_segment(
                [
                    Pos2::new(grip.right() - offset, grip.bottom() - 2.0),
                    Pos2::new(grip.right() - 2.0, grip.bottom() - offset),
                ],
                Stroke::new(1.0, theme.text_muted),
            );
        }

        if let Some((message, _)) = &self.toast {
            egui::Area::new(egui::Id::unique("toast"))
                .anchor(Align2::CENTER_BOTTOM, Vec2::new(0.0, -24.0))
                .show(ui.ctx(), |ui| {
                    egui::Frame::default()
                        .fill(theme.active_surface)
                        .stroke(Stroke::new(1.0, theme.accent))
                        .corner_radius(8)
                        .inner_margin(egui::Margin::symmetric(14, 8))
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new(message)
                                    .size(12.0)
                                    .color(theme.text_primary),
                            );
                        });
                });
        }

        ui.ctx().request_repaint_after(Duration::from_millis(8));
    }
}

fn title_button(ui: &mut egui::Ui, theme: &Theme, glyph: &str) -> egui::Response {
    ui.add(
        egui::Button::new(RichText::new(glyph).size(15.0).color(theme.text_primary))
            .frame(false)
            .min_size(Vec2::new(46.0, 50.0)),
    )
}

fn push_trail(trail: &mut VecDeque<StickPoint>, x: f64, y: f64) {
    trail.push_back(StickPoint { x, y });
    while trail.len() > 90 {
        trail.pop_front();
    }
}

fn section(ui: &mut egui::Ui, theme: &Theme, title: &str) {
    ui.label(
        RichText::new(title)
            .size(12.0)
            .strong()
            .color(theme.accent),
    );
    ui.add_space(6.0);
}

fn combination_card(ui: &mut egui::Ui, theme: &Theme, language: &str, kind: &str, title: &str, help: &str) {
    egui::Frame::default()
        .fill(theme.surface)
        .stroke(Stroke::new(1.0, theme.border))
        .corner_radius(10)
        .inner_margin(egui::Margin::same(10))
        .show(ui, |ui| {
            ui.set_width(190.0);
            ui.set_height(154.0);
            ui.vertical_centered(|ui| {
                ui.label(
                    RichText::new(title)
                        .size(13.0)
                        .strong()
                        .color(theme.text_primary),
                );
                ui.add_space(2.0);
                let hold = matches!(kind, "Connection" | "Deadzone" | "Layout");
                if hold {
                    ui.label(
                        RichText::new(i18n::t(language, "HoldTwoSeconds"))
                            .size(10.0)
                            .color(theme.text_muted),
                    );
                }
                let height = if hold { 56.0 } else { 68.0 };
                let (rect, _) = ui.allocate_exact_size(Vec2::new(160.0, height), Sense::hover());
                draw_combination(ui.painter(), rect, kind, theme);
                ui.add_space(2.0);
                ui.label(
                    RichText::new(help)
                        .size(11.0)
                        .color(theme.text_secondary),
                );
            });
        });
}

/// Direct port of `CombinationGlyph.cs`. All coordinates live on a 180x72
/// canvas that is scaled to fit the card, exactly like the WPF control.
struct Glyph<'a> {
    painter: &'a egui::Painter,
    origin: Pos2,
    scale: f32,
    theme: &'a Theme,
}

impl<'a> Glyph<'a> {
    fn new(painter: &'a egui::Painter, rect: Rect, theme: &'a Theme) -> Self {
        let scale = (rect.width() / 180.0).min(rect.height() / 72.0);
        let size = Vec2::new(180.0 * scale, 72.0 * scale);
        Self {
            painter,
            origin: rect.center() - size * 0.5,
            scale,
            theme,
        }
    }

    fn p(&self, x: f32, y: f32) -> Pos2 {
        Pos2::new(self.origin.x + x * self.scale, self.origin.y + y * self.scale)
    }

    fn text(&self, text: &str, x: f32, y: f32, size: f32) {
        self.painter.text(
            self.p(x, y),
            Align2::CENTER_CENTER,
            text,
            FontId::proportional(size * self.scale),
            self.theme.controller_accent,
        );
    }

    fn stroke(&self) -> Stroke {
        Stroke::new(1.55 * self.scale, self.theme.controller_accent)
    }

    fn rounded(&self, x: f32, y: f32, width: f32, height: f32, radius: f32) {
        let min = self.p(x - width / 2.0, y - height / 2.0);
        let max = self.p(x + width / 2.0, y + height / 2.0);
        self.painter.rect(
            Rect::from_min_max(min, max),
            radius * self.scale,
            self.theme.controller_surface,
            self.stroke(),
            egui::StrokeKind::Middle,
        );
    }

    fn m(&self, x: f32, y: f32) {
        self.rounded(x, y, 40.0, 17.0, 6.0);
        self.text("M", x, y, 10.0);
    }

    fn face(&self, x: f32, y: f32, label: &str, radius: f32) {
        self.painter.circle(
            self.p(x, y),
            radius * self.scale,
            self.theme.controller_surface,
            self.stroke(),
        );
        self.text(label, x, y, if radius < 15.0 { 9.0 } else { 15.0 });
    }

    fn stick(&self, x: f32, y: f32, label: &str) {
        self.painter.circle_stroke(self.p(x, y), 24.0 * self.scale, self.stroke());
        self.painter.circle_stroke(self.p(x, y), 15.0 * self.scale, self.stroke());
        self.text(label, x, y, 10.0);
    }

    fn dpad(&self, x: f32, y: f32) {
        let path = format!(
            "M {xm7},{ym27} L {xp7},{ym27} Q {xp11},{ym27} {xp11},{ym23} \
             L {xp11},{ym11} L {xp23},{ym11} Q {xp27},{ym11} {xp27},{ym7} \
             L {xp27},{yp7} Q {xp27},{yp11} {xp23},{yp11} L {xp11},{yp11} \
             L {xp11},{yp23} Q {xp11},{yp27} {xp7},{yp27} L {xm7},{yp27} \
             Q {xm11},{yp27} {xm11},{yp23} L {xm11},{yp11} L {xm23},{yp11} \
             Q {xm27},{yp11} {xm27},{yp7} L {xm27},{ym7} Q {xm27},{ym11} {xm23},{ym11} \
             L {xm11},{ym11} L {xm11},{ym23} Q {xm11},{ym27} {xm7},{ym27} Z",
            xm7 = x - 7.0, xp7 = x + 7.0, xp11 = x + 11.0, xp23 = x + 23.0,
            xp27 = x + 27.0, xm11 = x - 11.0, xm23 = x - 23.0, xm27 = x - 27.0,
            ym27 = y - 27.0, ym23 = y - 23.0, ym11 = y - 11.0, ym7 = y - 7.0,
            yp7 = y + 7.0, yp11 = y + 11.0, yp23 = y + 23.0, yp27 = y + 27.0,
        );
        let paths = svg::parse(&path);
        svg::paint(
            self.painter,
            &paths,
            |point| self.p(point.x, point.y),
            Some(self.theme.controller_surface),
            Some((1.55 * self.scale, self.theme.controller_accent)),
        );
        for (dy, up) in [(-21.0, true), (21.0, false)] {
            let points = if up {
                vec![self.p(x, y + dy), self.p(x - 3.0, y + dy + 5.0), self.p(x + 3.0, y + dy + 5.0)]
            } else {
                vec![self.p(x, y + dy), self.p(x - 3.0, y + dy - 5.0), self.p(x + 3.0, y + dy - 5.0)]
            };
            svg::fill_polygon(self.painter, &points, self.theme.controller_accent);
        }
    }

    fn top_button(&self, x: f32, label: &str) {
        let path = if label == "LT" || label == "RT" {
            format!(
                "M {xm9},22 L {xp9},22 Q {xp11},22 {xp11},20 \
                 C {xp11},15 {xp10},10 {xp7},7 Q {x},3 {xm7},7 \
                 C {xm10},10 {xm11},15 {xm11},20 Q {xm11},22 {xm9},22 Z",
                x = x, xm7 = x - 7.0, xp7 = x + 7.0, xm9 = x - 9.0, xp9 = x + 9.0,
                xp10 = x + 10.0, xp11 = x + 11.0, xm10 = x - 10.0, xm11 = x - 11.0,
            )
        } else {
            format!(
                "M {xm9},8 L {xp9},8 Q {xp11},8 {xp11},10 \
                 C {xp11},16 {xp9},20 {xp6},21 \
                 C {xp3},22 {xm3},22 {xm6},21 \
                 C {xm9},20 {xm11},16 {xm11},10 Q {xm11},8 {xm9},8 Z",
                xm3 = x - 3.0, xp3 = x + 3.0, xm6 = x - 6.0, xp6 = x + 6.0,
                xm9 = x - 9.0, xp9 = x + 9.0, xp11 = x + 11.0, xm11 = x - 11.0,
            )
        };
        let paths = svg::parse(&path);
        svg::paint(
            self.painter,
            &paths,
            |point| self.p(point.x, point.y),
            Some(self.theme.controller_surface),
            Some((1.55 * self.scale, self.theme.controller_accent)),
        );
        self.text(label, x, 15.0, 7.5);
    }

    fn system_button(&self, x: f32, y: f32, angle: f32, menu: bool) {
        let points = svg::rounded_rect(self.p(x, y), 40.0 * self.scale, 17.0 * self.scale, 6.0 * self.scale, angle);
        svg::fill_polygon(self.painter, &points, self.theme.controller_surface);
        let mut line = points.clone();
        line.push(points[0]);
        self.painter.add(egui::Shape::line(
            line,
            Stroke::new(1.55 * self.scale, self.theme.controller_accent),
        ));
        let rotate = |dx: f32, dy: f32| {
            let radians = angle.to_radians();
            let (sin, cos) = radians.sin_cos();
            self.p(x + dx * cos - dy * sin, y + dx * sin + dy * cos)
        };
        let pen = Stroke::new(1.15 * self.scale, self.theme.controller_accent);
        if menu {
            for offset in [-4.0, 0.0, 4.0] {
                self.painter
                    .line_segment([rotate(-6.0, offset), rotate(6.0, offset)], pen);
            }
        } else {
            let rect = |cx: f32, cy: f32, w: f32, h: f32| {
                Rect::from_min_max(rotate(cx - w / 2.0, cy - h / 2.0), rotate(cx + w / 2.0, cy + h / 2.0))
            };
            self.painter.rect_stroke(rect(-2.5, -1.0, 7.0, 6.0), 0, pen, egui::StrokeKind::Middle);
            self.painter.rect_stroke(rect(2.5, 2.0, 7.0, 6.0), 0, pen, egui::StrokeKind::Middle);
        }
    }
}

fn draw_combination(painter: &egui::Painter, rect: Rect, kind: &str, theme: &Theme) {
    let glyph = Glyph::new(painter, rect, theme);
    match kind {
        "Connection" => {
            glyph.system_button(52.0, 31.0, 55.0, false);
            glyph.text("+", 90.0, 36.0, 18.0);
            glyph.system_button(128.0, 31.0, -55.0, true);
            glyph.text("View", 52.0, 62.0, 9.0);
            glyph.text("Menu", 128.0, 62.0, 9.0);
        }
        "Deadzone" => {
            glyph.m(28.0, 36.0);
            glyph.text("+", 60.0, 36.0, 18.0);
            glyph.stick(100.0, 36.0, "LS");
            glyph.text("/", 130.0, 36.0, 14.0);
            glyph.stick(160.0, 36.0, "RS");
        }
        "Layout" => {
            glyph.m(48.0, 36.0);
            glyph.text("+", 86.0, 36.0, 18.0);
            glyph.face(126.0, 36.0, "A", 17.0);
        }
        "Turbo" => {
            glyph.m(30.0, 36.0);
            glyph.text("+", 64.0, 36.0, 17.0);
            for (x, label) in [(84.0, "LT"), (108.0, "LB"), (132.0, "RB"), (156.0, "RT")] {
                glyph.top_button(x, label);
            }
            let center = (120.0, 48.0);
            glyph.face(center.0, center.1 - 12.0, "Y", 8.0);
            glyph.face(center.0 - 16.0, center.1, "X", 8.0);
            glyph.face(center.0 + 16.0, center.1, "B", 8.0);
            glyph.face(center.0, center.1 + 12.0, "A", 8.0);
        }
        _ => {
            glyph.m(34.0, 36.0);
            glyph.text("+", 68.0, 36.0, 18.0);
            glyph.dpad(116.0, 36.0);
        }
    }
}

fn fade(theme: &Theme, opacity: f32) -> Theme {
    let mut faded = theme.clone();
    let apply = |color: &mut Color32| {
        *color = color.gamma_multiply(opacity);
    };
    apply(&mut faded.controller_accent);
    apply(&mut faded.controller_body);
    apply(&mut faded.controller_surface);
    apply(&mut faded.controller_detail);
    apply(&mut faded.active);
    apply(&mut faded.active_ink);
    faded
}

fn apply_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    // Prefer a font that carries the arrows and geometric glyphs used by the UI.
    if let Ok(bytes) = std::fs::read("/usr/share/fonts/TTF/DejaVuSans.ttf") {
        fonts
            .font_data
            .insert("dejavu".into(), egui::FontData::from_owned(bytes).into());
        fonts
            .families
            .entry(egui::FontFamily::Proportional)
            .or_default()
            .insert(0, "dejavu".into());
    }
    ctx.set_fonts(fonts);
}

/// Draws the connection glyphs from `MainWindow.xaml`, scaled to `rect`.
fn draw_connection_icon(
    painter: &egui::Painter,
    rect: Rect,
    transport: Option<PhysicalConnection>,
    accent: Color32,
    unknown_color: Color32,
) {
    let stroke = Stroke::new(2.0, accent);
    let map = |width: f32, height: f32| {
        let scale = (rect.width() / width).min(rect.height() / height);
        let size = Vec2::new(width * scale, height * scale);
        let origin = rect.center() - size * 0.5;
        move |x: f32, y: f32| Pos2::new(origin.x + x * scale, origin.y + y * scale)
    };
    match transport {
        Some(PhysicalConnection::UsbCable) => {
            let p = map(28.0, 24.0);
            let mut points = Vec::new();
            // Cubic approximation of "M 3,19 C 7,19 7,13 11,13 L 18,13".
            for step in 0..=12 {
                let t = step as f32 / 12.0;
                let u = 1.0 - t;
                let x = u * u * u * 3.0 + 3.0 * u * u * t * 7.0 + 3.0 * u * t * t * 7.0 + t * t * t * 11.0;
                let y = u * u * u * 19.0 + 3.0 * u * u * t * 19.0 + 3.0 * u * t * t * 13.0 + t * t * t * 13.0;
                points.push(p(x, y));
            }
            points.push(p(18.0, 13.0));
            painter.add(egui::Shape::line(points, stroke));
            painter.line_segment([p(18.0, 8.0), p(18.0, 18.0)], stroke);
            painter.line_segment([p(18.0, 8.0), p(15.0, 11.0)], stroke);
            painter.line_segment([p(18.0, 8.0), p(21.0, 11.0)], stroke);
            painter.line_segment([p(18.0, 8.0), p(18.0, 3.0)], stroke);
            painter.add(egui::Shape::convex_polygon(
                vec![p(18.0, 1.0), p(15.5, 5.0), p(20.5, 5.0)],
                accent,
                Stroke::NONE,
            ));
            painter.rect_filled(
                Rect::from_min_max(p(20.0, 10.0), p(24.0, 14.0)),
                1,
                accent,
            );
            painter.circle_filled(p(11.0, 13.0), 2.5, accent);
        }
        Some(PhysicalConnection::Dongle24Ghz) => {
            let p = map(30.0, 22.0);
            painter.rect_stroke(
                Rect::from_min_max(p(2.0, 4.0), p(22.0, 18.0)),
                4,
                stroke,
                egui::StrokeKind::Middle,
            );
            painter.rect_stroke(
                Rect::from_min_max(p(22.0, 7.0), p(28.0, 15.0)),
                0,
                stroke,
                egui::StrokeKind::Middle,
            );
            painter.circle_filled(p(9.0, 11.0), 3.0, accent);
        }
        Some(PhysicalConnection::Bluetooth) => {
            let p = map(20.0, 28.0);
            let stroke = Stroke::new(2.2, accent);
            painter.line_segment([p(8.0, 2.0), p(16.0, 9.0)], stroke);
            painter.line_segment([p(16.0, 9.0), p(5.0, 19.0)], stroke);
            painter.line_segment([p(8.0, 26.0), p(16.0, 19.0)], stroke);
            painter.line_segment([p(16.0, 19.0), p(5.0, 9.0)], stroke);
            painter.line_segment([p(8.0, 2.0), p(8.0, 26.0)], stroke);
        }
        _ => {
            painter.text(
                rect.center(),
                Align2::CENTER_CENTER,
                "?",
                FontId::proportional(18.0),
                unknown_color,
            );
        }
    }
}
