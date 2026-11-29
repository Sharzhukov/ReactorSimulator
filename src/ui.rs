use crate::audio::ReactorAudioController;
use crate::docs::DOC_CHAPTERS;
use crate::persistence::{AppSettings, PersistenceManager, ReactivityUnit};
use crate::physics::{
    FailureDifficulty, LogSeverity, PlantSimulation, ReactorState, NOMINAL_ELECTRIC_MW, ROD_GROUPS,
};
use crate::scenarios::{build_scenario, evaluate_objectives, SCENARIOS};
use crate::scene3d::{hex_to_world_xz, CameraRigState, CameraViewMode};
use bevy::prelude::*;
use bevy_egui::{egui, EguiContexts};
use egui::{Align2, Color32, FontId, Pos2, RichText, Rounding, Sense, Stroke, Vec2 as EguiVec2};

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum RightTab {
    #[default]
    SecondaryAndGrid,
    CoreHexMap,
    Oscilloscopes,
    DiagnosticsAndFaults,
}

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum ActiveModal {
    #[default]
    None,
    Scenarios,
    Saves,
    Settings,
    Documentation,
}

#[derive(Resource)]
pub struct UiControlState {
    pub right_tab: RightTab,
    pub modal: ActiveModal,
    pub hide_side_panels: bool,
    pub paused: bool,
    pub time_warp: f64,
    pub selected_doc_chapter: usize,
    pub custom_save_name: String,
    pub status_toast: Option<(String, f32)>,
    pub style_initialized: bool,
}

impl Default for UiControlState {
    fn default() -> Self {
        Self {
            right_tab: RightTab::SecondaryAndGrid,
            modal: ActiveModal::None,
            hide_side_panels: false,
            paused: false,
            time_warp: 1.0,
            selected_doc_chapter: 0,
            custom_save_name: "Смена СИУР ВВЭР-1200".to_string(),
            status_toast: None,
            style_initialized: false,
        }
    }
}

impl UiControlState {
    pub fn notify(&mut self, msg: impl Into<String>) {
        self.status_toast = Some((msg.into(), 4.2));
    }
}

/// Настройка глубокой индустриальной SCADA-темы интерфейса БЩУ
fn configure_scada_theme(ctx: &egui::Context, ui_scale: f32) {
    ctx.set_pixels_per_point(ui_scale.clamp(0.82, 1.35));
    let mut visuals = egui::Visuals::dark();
    visuals.window_fill = Color32::from_rgba_unmultiplied(13, 19, 27, 242);
    visuals.panel_fill = Color32::from_rgba_unmultiplied(12, 18, 25, 232);
    visuals.extreme_bg_color = Color32::from_rgb(7, 11, 16);
    visuals.faint_bg_color = Color32::from_rgb(18, 26, 36);
    visuals.widgets.noninteractive.bg_fill = Color32::from_rgb(18, 26, 36);
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, Color32::from_rgb(38, 56, 76));
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, Color32::from_rgb(214, 228, 240));
    visuals.widgets.inactive.bg_fill = Color32::from_rgb(23, 35, 48);
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, Color32::from_rgb(48, 76, 102));
    visuals.widgets.hovered.bg_fill = Color32::from_rgb(32, 56, 78);
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.2_f32, Color32::from_rgb(56, 189, 248));
    visuals.widgets.active.bg_fill = Color32::from_rgb(16, 108, 142);
    visuals.selection.bg_fill = Color32::from_rgb(14, 116, 144);
    visuals.window_rounding = Rounding::same(6.0);
    ctx.set_visuals(visuals);
}

/// Главная система отрисовки всего графического интерфейса и приборов БЩУ
#[allow(clippy::too_many_arguments)]
pub fn render_scada_ui_system(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    mut egui_ctx: EguiContexts,
    mut sim: ResMut<PlantSimulation>,
    mut rig: ResMut<CameraRigState>,
    mut ui_state: ResMut<UiControlState>,
    mut settings: ResMut<AppSettings>,
    mut persistence: ResMut<PersistenceManager>,
    audio: Res<ReactorAudioController>,
) {
    let dt = time.delta_seconds();
    if let Some((_, ref mut timer)) = ui_state.status_toast {
        *timer -= dt;
        if *timer <= 0.0 {
            ui_state.status_toast = None;
        }
    }

    let Some(ctx) = egui_ctx.try_ctx_mut() else {
        return;
    };
    if !ui_state.style_initialized {
        configure_scada_theme(ctx, settings.ui_scale);
        ui_state.style_initialized = true;
    }

    // Глобальные оперативные горячие клавиши СИУР
    if !ctx.wants_keyboard_input() {
        if keys.just_pressed(KeyCode::Tab) {
            ui_state.hide_side_panels = !ui_state.hide_side_panels;
            audio.trigger_click();
        }
        if keys.just_pressed(KeyCode::Space) {
            ui_state.paused = !ui_state.paused;
            audio.trigger_click();
        }
        if keys.just_pressed(KeyCode::Backspace) {
            sim.az5_cover_open = true;
            sim.trigger_scram("Экстренная клавиша АЗ-5 (Backspace)");
            audio.trigger_heavy_clunk();
        }
        if keys.just_pressed(KeyCode::F5) {
            if persistence.save_slot(0, "Быстрое сохранение (F5)", &sim).is_ok() {
                ui_state.notify("💾 Быстрое сохранение выполнено (F5)");
                audio.trigger_click();
            }
        }
        if keys.just_pressed(KeyCode::F9) {
            if let Ok(loaded) = persistence.load_slot(0) {
                *sim = loaded;
                ui_state.notify("📂 Загружено быстрое сохранение (F9)");
                audio.trigger_click();
            } else {
                ui_state.notify("⚠ Нет быстрого сохранения (сначала нажмите F5)");
            }
        }
    }

    if settings.auto_pause_on_meltdown
        && matches!(sim.state, ReactorState::CoreMeltdown | ReactorState::ContainmentBreach)
    {
        ui_state.paused = true;
    }

    // 1. ВЕРХНИЙ КОМАНДНЫЙ ЩИТ БЩУ + ПЕРЕКЛЮЧАТЕЛЬ 3D-РЕЖИМОВ + ТАБЛО СИГНАЛИЗАЦИИ
    egui::TopBottomPanel::top("top_command_bar")
        .show(ctx, |ui| {
            ui.add_space(3.0);
            ui.horizontal_wrapped(|ui| {
                // Эмблема и статус реактора
                let state_col = match sim.state {
                    ReactorState::PowerOperation => Color32::from_rgb(34, 197, 94),
                    ReactorState::CriticalLowPower | ReactorState::SubcriticalStartup => {
                        Color32::from_rgb(56, 189, 248)
                    }
                    ReactorState::ColdShutdown => Color32::from_rgb(148, 163, 184),
                    ReactorState::ScramEmergency => Color32::from_rgb(245, 158, 11),
                    ReactorState::CoreMeltdown | ReactorState::ContainmentBreach => {
                        Color32::from_rgb(239, 68, 68)
                    }
                };
                ui.label(
                    RichText::new("⚛ КРОНОС-IV")
                        .font(FontId::proportional(17.5))
                        .strong()
                        .color(Color32::from_rgb(103, 232, 249)),
                );
                egui::Frame::none()
                    .fill(state_col.gamma_multiply(0.22))
                    .stroke(Stroke::new(1.0_f32, state_col))
                    .rounding(Rounding::same(4.0))
                    .inner_margin(egui::Margin::symmetric(7.0, 3.0))
                    .show(ui, |ui| {
                        ui.label(RichText::new(sim.state.label_ru()).strong().size(12.0).color(state_col));
                    });

                ui.separator();

                // --- 3 КНОПКИ 3D РЕЖИМОВ ПРОСМОТРА ---
                for (mode, short_txt) in [
                    (CameraViewMode::ControlRoom, "[1] 🎛 Пульт БЩУ 3D"),
                    (CameraViewMode::InsideReactor, "[2] ⚛ Внутри реактора 3D"),
                    (CameraViewMode::ExteriorPlant, "[3] 🏭 Внешний вид 3D"),
                ] {
                    let selected = rig.mode == mode;
                    let btn = egui::Button::new(
                        RichText::new(short_txt)
                            .size(12.5)
                            .strong()
                            .color(if selected {
                                Color32::from_rgb(240, 253, 255)
                            } else {
                                Color32::from_rgb(185, 205, 224)
                            }),
                    )
                    .fill(if selected {
                        Color32::from_rgb(14, 116, 144)
                    } else {
                        Color32::from_rgb(24, 36, 50)
                    });
                    if ui.add(btn).clicked() {
                        rig.apply_preset(mode, !settings.smooth_camera_transitions);
                        audio.trigger_click();
                    }
                }
                if ui
                    .small_button("🎯 Сброс ракурса")
                    .on_hover_text("Вернуть камеру в стандартную точку выбранного 3D-режима")
                    .clicked()
                {
                    let cur_mode = rig.mode;
                    rig.apply_preset(cur_mode, !settings.smooth_camera_transitions);
                    audio.trigger_click();
                }

                ui.separator();

                // Управление временем
                let pause_btn = egui::Button::new(
                    RichText::new(if ui_state.paused { "▶ ПУСК" } else { "⏸ ПАУЗА" })
                        .strong()
                        .size(12.0),
                )
                .fill(if ui_state.paused {
                    Color32::from_rgb(180, 83, 9)
                } else {
                    Color32::from_rgb(26, 42, 58)
                });
                if ui.add(pause_btn).clicked() {
                    ui_state.paused = !ui_state.paused;
                    audio.trigger_click();
                }
                for spd in [0.5_f64, 1.0, 2.0, 5.0, 10.0] {
                    let sel = !ui_state.paused && (ui_state.time_warp - spd).abs() < 0.05;
                    if ui.selectable_label(sel, format!("{}x", spd)).clicked() {
                        ui_state.paused = false;
                        ui_state.time_warp = spd;
                        audio.trigger_click();
                    }
                }

                ui.separator();

                // Модальные разделы проекта
                if ui
                    .selectable_label(ui_state.modal == ActiveModal::Scenarios, "🎯 Сценарии")
                    .clicked()
                {
                    ui_state.modal = if ui_state.modal == ActiveModal::Scenarios {
                        ActiveModal::None
                    } else {
                        ActiveModal::Scenarios
                    };
                    audio.trigger_click();
                }
                if ui
                    .selectable_label(ui_state.modal == ActiveModal::Saves, "💾 Сохранения")
                    .clicked()
                {
                    persistence.refresh_slots();
                    ui_state.modal = if ui_state.modal == ActiveModal::Saves {
                        ActiveModal::None
                    } else {
                        ActiveModal::Saves
                    };
                    audio.trigger_click();
                }
                if ui
                    .selectable_label(ui_state.modal == ActiveModal::Settings, "⚙ Настройки")
                    .clicked()
                {
                    ui_state.modal = if ui_state.modal == ActiveModal::Settings {
                        ActiveModal::None
                    } else {
                        ActiveModal::Settings
                    };
                    audio.trigger_click();
                }
                if ui
                    .selectable_label(ui_state.modal == ActiveModal::Documentation, "📚 Физика и Справка")
                    .clicked()
                {
                    ui_state.modal = if ui_state.modal == ActiveModal::Documentation {
                        ActiveModal::None
                    } else {
                        ActiveModal::Documentation
                    };
                    audio.trigger_click();
                }
                if ui
                    .selectable_label(ui_state.hide_side_panels, "👁 Чистый 3D [Tab]")
                    .clicked()
                {
                    ui_state.hide_side_panels = !ui_state.hide_side_panels;
                    audio.trigger_click();
                }

                // Справа: Кнопка АЗ-5 с крышкой!
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if sim.scram_latched {
                        let rst = egui::Button::new(
                            RichText::new("🔓 СБРОСИТЬ АЗ-5").strong().color(Color32::WHITE),
                        )
                        .fill(Color32::from_rgb(180, 83, 9));
                        if ui.add(rst).clicked() {
                            sim.reset_scram();
                            audio.trigger_click();
                        }
                    } else if !sim.az5_cover_open {
                        let cov = egui::Button::new(
                            RichText::new("🟨 КРЫШКА АЗ-5").strong().color(Color32::BLACK),
                        )
                        .fill(Color32::from_rgb(234, 179, 8));
                        if ui
                            .add(cov)
                            .on_hover_text("Откинуть защитную пломбированную крышку кнопки АЗ-5")
                            .clicked()
                        {
                            sim.az5_cover_open = true;
                            audio.trigger_click();
                        }
                    } else {
                        let az5 = egui::Button::new(
                            RichText::new("🚨 УДАР АЗ-5 (SCRAM)").strong().color(Color32::WHITE),
                        )
                        .fill(Color32::from_rgb(220, 38, 38));
                        if ui.add(az5).clicked() {
                            sim.trigger_scram("Ручное нажатие кнопки АЗ-5 оператором");
                            audio.trigger_heavy_clunk();
                        }
                        if ui.small_button("Закр.").clicked() {
                            sim.az5_cover_open = false;
                            audio.trigger_click();
                        }
                    }
                });
            });

            ui.add_space(2.0);
            // --- 16-ЯЧЕЕЧНОЕ СВЕТОВОЕ ТАБЛО АВАРИЙНОЙ И ПРЕДУПРЕДИТЕЛЬНОЙ СИГНАЛИЗАЦИИ ---
            render_annunciator_strip(ui, &mut sim, &audio, time.elapsed_seconds());
            ui.add_space(2.0);
        });

    // Если открыт режим «Чистый 3D [Tab]» — показываем только компактную плавающую телеметрию поверх большого 3D-экрана!
    if ui_state.hide_side_panels {
        render_minimal_3d_overlay(ctx, &sim, &rig, &settings);
    } else {
        // 2. НИЖНЯЯ ПАНЕЛЬ: ЖУРНАЛ СОБЫТИЙ СИУР + АКТИВНЫЕ ЗАДАНИЯ СМЕНЫ + ЭКОНОМИКА
        egui::TopBottomPanel::bottom("bottom_telemetry_bar")
            .exact_height(126.0)
            .show(ctx, |ui| {
                render_bottom_bar(ui, &mut sim, &mut ui_state, &audio);
            });

        // 3. ЛЕВАЯ ПРИБОРНАЯ СТОЙКА: РЕАКТОР, СТЕРЖНИ СУЗ, БОР, ХИМИЯ, КД И 1-Й КОНТУР (ГЦН 1-4)
        egui::SidePanel::left("left_primary_panel")
            .default_width(342.0)
            .width_range(310.0..=395.0)
            .show(ctx, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    render_left_reactor_panel(ui, &mut sim, &settings, &audio);
                });
            });

        // 4. ПРАВАЯ ПРИБОРНАЯ СТОЙКА: 2-Й КОНТУР / СИНХРОНОСКОП / КАРТОГРАММА 37 ТВС / ОСЦИЛЛОГРАФЫ / РЕМОНТ
        egui::SidePanel::right("right_secondary_panel")
            .default_width(356.0)
            .width_range(320.0..=420.0)
            .show(ctx, |ui| {
                render_right_panel(ui, &mut sim, &mut rig, &mut ui_state, &audio);
            });
    }

    // 5. ПЛАВАЮЩАЯ ПОДСКАЗКА 3D-ЛУЧА И НАВИГАЦИИ В ЦЕНТРАЛЬНОМ ОКНЕ 3D
    render_3d_viewport_hud(ctx, &rig, &ui_state);

    // 6. МОДАЛЬНЫЕ ОКНА (СЦЕНАРИИ, СОХРАНЕНИЯ, НАСТРОЙКИ, ДОКУМЕНТАЦИЯ)
    render_modals(
        ctx,
        &mut sim,
        &mut rig,
        &mut ui_state,
        &mut settings,
        &mut persistence,
        &audio,
    );
}

fn render_annunciator_strip(
    ui: &mut egui::Ui,
    sim: &mut PlantSimulation,
    audio: &ReactorAudioController,
    elapsed_s: f32,
) {
    let blink_fast = (elapsed_s * 6.5).sin() > -0.15;
    let a = &sim.alarms;
    let tiles: &[(&str, bool, bool)] = &[
        ("АЗ-5 СБРОС", a.scram_active, true),
        ("РАЗГОН N", a.high_neutron_rate, false),
        ("P1 ОТКЛ.", a.primary_overpressure, true),
        ("КИПЕНИЕ 1К", a.primary_subcooling_low, true),
        ("ГЦН КАВИТ.", a.pump_cavitation_or_trip, false),
        ("ПЕРЕГРЕВ ТВЭЛ", a.core_clad_overheat, true),
        ("ТЕЧЬ / ИПУ", a.porv_open_or_loca, true),
        ("УРОВЕНЬ ПГ", a.sg_level_deviation, false),
        ("P2 ПАР ВЫС.", a.steam_pressure_high, false),
        ("ВИБР. ТУРБ.", a.turbine_vibration_high, false),
        ("СЕТЬ ОТКЛ.", a.grid_disconnected, false),
        ("ОБЕСТОЧ. SBO", a.station_blackout, true),
        ("РАБОТА РДГ", a.diesel_running, false),
        ("ОТРАВЛ. Xe", a.xenon_poisoning_high, false),
        ("КУПОЛ / H2", a.containment_pressure_or_h2, true),
        ("РАДИАЦИЯ", a.radiation_high, true),
    ];

    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = EguiVec2::new(3.5, 3.0);
        for (txt, active, is_crit) in tiles {
            let (bg, fg, border) = if *active {
                if *is_crit {
                    let fill = if blink_fast {
                        Color32::from_rgb(195, 28, 28)
                    } else {
                        Color32::from_rgb(95, 18, 18)
                    };
                    (fill, Color32::WHITE, Color32::from_rgb(252, 129, 129))
                } else {
                    (
                        Color32::from_rgb(161, 98, 7),
                        Color32::from_rgb(254, 249, 195),
                        Color32::from_rgb(250, 204, 21),
                    )
                }
            } else {
                (
                    Color32::from_rgb(15, 23, 32),
                    Color32::from_rgb(75, 95, 115),
                    Color32::from_rgb(30, 44, 58),
                )
            };

            egui::Frame::none()
                .fill(bg)
                .stroke(Stroke::new(1.0_f32, border))
                .rounding(Rounding::same(3.0))
                .inner_margin(egui::Margin::symmetric(5.0, 2.0))
                .show(ui, |ui| {
                    ui.label(RichText::new(*txt).size(10.0).strong().color(fg));
                });
        }

        if sim.alarms.any_warning() {
            let mute_lbl = if sim.alarm_horn_silenced {
                "🔇 Сирена квитирована"
            } else {
                "🔔 Квитировать звук"
            };
            if ui.small_button(mute_lbl).clicked() {
                sim.alarm_horn_silenced = !sim.alarm_horn_silenced;
                audio.trigger_click();
            }
        }
    });
}

fn render_left_reactor_panel(
    ui: &mut egui::Ui,
    sim: &mut PlantSimulation,
    settings: &AppSettings,
    audio: &ReactorAudioController,
) {
    ui.heading(
        RichText::new("⚛ РЕАКТОР И ПЕРВЫЙ КОНТУР")
            .size(14.0)
            .color(Color32::from_rgb(125, 211, 252)),
    );
    ui.add_space(4.0);

    // 2 Круговых стрелочных прибора (Тепловая мощность + Давление 1-го контура)
    ui.horizontal(|ui| {
        draw_analog_dial(
            ui,
            "МОЩНОСТЬ Q_т",
            sim.thermal_power_mw,
            0.0,
            3800.0,
            "МВт",
            3200.0,
            3520.0,
        );
        draw_analog_dial(
            ui,
            "ДАВЛЕНИЕ P1",
            sim.primary_pressure_mpa,
            0.0,
            24.0,
            "МПа",
            16.8,
            18.4,
        );
    });

    ui.add_space(4.0);
    // Сводка нейтронной кинетики и температур
    egui::Frame::group(ui.style()).show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.label(RichText::new("Реактивность:").size(11.5));
            let rho_col = if sim.rho_total_pcm.abs() < 40.0 {
                Color32::from_rgb(74, 222, 128)
            } else if sim.rho_total_pcm > 450.0 {
                Color32::from_rgb(248, 113, 113)
            } else {
                Color32::from_rgb(250, 204, 21)
            };
            ui.label(
                RichText::new(settings.reactivity_unit.format_value(sim.rho_total_pcm))
                    .strong()
                    .color(rho_col),
            );
            ui.separator();
            ui.label(
                RichText::new(format!("dN/dt: {:+.2} %/с", sim.power_rate_pct_s))
                    .size(11.5)
                    .color(Color32::from_rgb(186, 230, 253)),
            );
        });

        ui.collapsing("Баланс эффектов реактивности (6 слагаемых)", |ui| {
            let u = settings.reactivity_unit;
            egui::Grid::new("rho_grid").num_columns(2).striped(true).show(ui, |ui| {
                ui.label("Запас зоны − СУЗ:");
                ui.label(u.format_value(sim.rho_rods_pcm));
                ui.end_row();
                ui.label("Доплер топлива (U-238):");
                ui.label(u.format_value(sim.rho_doppler_pcm));
                ui.end_row();
                ui.label("Температура воды 1К:");
                ui.label(u.format_value(sim.rho_moderator_pcm));
                ui.end_row();
                ui.label("Паровой (пустотный) эффект:");
                ui.label(u.format_value(sim.rho_void_pcm));
                ui.end_row();
                ui.label("Борная кислота H3BO3:");
                ui.label(u.format_value(sim.rho_boron_pcm));
                ui.end_row();
                ui.label("Отравление Ксенон-135:");
                ui.label(u.format_value(sim.rho_xenon_pcm));
                ui.end_row();
            });
        });

        ui.separator();
        egui::Grid::new("core_temps_grid").num_columns(2).spacing([12.0, 2.5]).show(ui, |ui| {
            ui.label("Вход / Выход зоны:");
            ui.label(format!("{:.1} °C  →  {:.1} °C", sim.t_core_in, sim.t_core_out));
            ui.end_row();
            ui.label("Запас до кипения ΔT_sub:");
            let sub_col = if sim.subcooling_margin_c < 8.0 {
                Color32::from_rgb(248, 113, 113)
            } else {
                Color32::from_rgb(74, 222, 128)
            };
            ui.label(RichText::new(format!("{:+.1} °C (Пар: {:.1}%)", sim.subcooling_margin_c, sim.core_void_fraction * 100.0)).color(sub_col));
            ui.end_row();
            ui.label("Макс. топливо / твэл:");
            let clad_col = if sim.t_clad_max > 700.0 {
                Color32::from_rgb(248, 113, 113)
            } else {
                Color32::from_rgb(226, 232, 240)
            };
            ui.label(RichText::new(format!("{:.0} °C / {:.0} °C", sim.t_fuel_max, sim.t_clad_max)).color(clad_col));
            ui.end_row();
        });
    });

    ui.add_space(4.0);
    // --- СТЕРЖНИ СУЗ И АВТОМАТИЧЕСКИЙ РЕГУЛЯТОР АРМ ---
    egui::Frame::group(ui.style()).show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.label(RichText::new("СТЕРЖНИ СУЗ (4 ГРУППЫ)").strong().size(12.5));
            if ui.checkbox(&mut sim.auto_rod_pilot, "АРМ Авто").changed() {
                audio.trigger_click();
            }
        });
        if sim.auto_rod_pilot {
            ui.add(
                egui::Slider::new(&mut sim.auto_power_setpoint_mw, 50.0..=3300.0)
                    .text("Уставка МВт_т"),
            );
        }
        for g in 0..ROD_GROUPS {
            ui.horizontal(|ui| {
                let lbl = if g == 3 {
                    format!("Гр.4 (АРМ) [{:.0}%]", sim.rod_insertion[g] * 100.0)
                } else {
                    format!("Гр.{} (АЗ)  [{:.0}%]", g + 1, sim.rod_insertion[g] * 100.0)
                };
                ui.label(RichText::new(lbl).size(11.5).monospace());
                if sim.rod_jammed[g] {
                    ui.label(RichText::new("КЛИН!").strong().color(Color32::from_rgb(248, 113, 113)));
                } else {
                    let mut pct = sim.rod_target[g] * 100.0;
                    if ui
                        .add_enabled(!sim.scram_latched && !(g == 3 && sim.auto_rod_pilot), egui::Slider::new(&mut pct, 0.0..=100.0).suffix("% внизу"))
                        .changed()
                    {
                        sim.rod_target[g] = pct / 100.0;
                    }
                }
            });
        }
        ui.horizontal(|ui| {
            if ui
                .add_enabled(!sim.scram_latched, egui::Button::new("⬆ Извлечь Гр. 1–3"))
                .clicked()
            {
                for g in 0..3 {
                    if !sim.rod_jammed[g] {
                        sim.rod_target[g] = 0.0;
                    }
                }
                audio.trigger_click();
            }
            if ui
                .add_enabled(!sim.scram_latched, egui::Button::new("⬇ Опустить все"))
                .clicked()
            {
                sim.auto_rod_pilot = false;
                for g in 0..ROD_GROUPS {
                    if !sim.rod_jammed[g] {
                        sim.rod_target[g] = 1.0;
                    }
                }
                audio.trigger_click();
            }
        });
    });

    ui.add_space(4.0);
    // --- БОРНОЕ РЕГУЛИРОВАНИЕ И КСЕНОН-135 ---
    egui::Frame::group(ui.style()).show(ui, |ui| {
        ui.label(RichText::new("БОРНЫЙ УЗЕЛ И КСЕНОН-135").strong().size(12.5));
        ui.horizontal(|ui| {
            ui.label(format!("Бор H3BO3: {:.0} ppm", sim.boron_ppm));
            ui.separator();
            ui.label(format!("Xe-135: {:.0}% | I-135: {:.0}%", sim.xenon_135 * 100.0, sim.iodine_135 * 100.0));
        });
        ui.add(egui::Slider::new(&mut sim.boron_inject_valve, 0.0..=1.0).text("Ввод бора"));
        ui.add(egui::Slider::new(&mut sim.water_dilute_valve, 0.0..=1.0).text("Дистиллят"));
    });

    ui.add_space(4.0);
    // --- КОМПЕНСАТОР ДАВЛЕНИЯ (КД), ГЦН 1-4 И САОЗ ---
    egui::Frame::group(ui.style()).show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.label(RichText::new("КОМПЕНСАТОР ДАВЛЕНИЯ И САОЗ").strong().size(12.0));
            if ui.checkbox(&mut sim.auto_pressurizer, "Авто КД").changed() {
                audio.trigger_click();
            }
        });
        ui.label(format!(
            "Уровень КД: {:.1}% | Запас воды 1К: {:.1}% | T_КД: {:.1}°C",
            sim.pressurizer_level_pct,
            sim.primary_inventory * 100.0,
            sim.pressurizer_temp_c
        ));
        ui.add_enabled(
            !sim.auto_pressurizer,
            egui::Slider::new(&mut sim.pressurizer_heaters, 0.0..=1.0).text("ТЭНы КД"),
        );
        ui.add_enabled(
            !sim.auto_pressurizer,
            egui::Slider::new(&mut sim.pressurizer_spray, 0.0..=1.0).text("Впрыск КД"),
        );
        ui.horizontal_wrapped(|ui| {
            let porv_txt = if sim.porv_stuck_open {
                "⚠ ИПУ КД ЗАКЛИНИЛ!"
            } else if sim.porv_command_open {
                "💨 ИПУ КД: ОТКРЫТ"
            } else {
                "ИПУ КД: ЗАКР."
            };
            if ui.selectable_label(sim.porv_command_open || sim.porv_stuck_open, porv_txt).clicked() {
                sim.porv_command_open = !sim.porv_command_open;
                audio.trigger_click();
            }
            if ui.checkbox(&mut sim.eccs_pumps_on, "САОЗ Насосы").changed() {
                audio.trigger_click();
            }
            if ui.checkbox(&mut sim.eccs_auto, "АВР САОЗ").changed() {
                audio.trigger_click();
            }
        });
        ui.horizontal_wrapped(|ui| {
            if ui.checkbox(&mut sim.containment_sprinklers_on, "Спринклеры купола").changed() {
                audio.trigger_click();
            }
            if ui.checkbox(&mut sim.h2_recombiners_on, "Рекомбинаторы H2").changed() {
                audio.trigger_click();
            }
        });
    });

    ui.add_space(4.0);
    // --- 4 ГЛАВНЫХ ЦИРКУЛЯЦИОННЫХ НАСОСА (ГЦН 1..4) ---
    egui::Frame::group(ui.style()).show(ui, |ui| {
        ui.label(
            RichText::new(format!("ПЕТЛИ ГЦН 1–4 (Расход зоны: {:.1}%)", sim.coolant_flow_pct))
                .strong()
                .size(12.0),
        );
        for i in 0..4 {
            let p = &mut sim.pumps[i];
            ui.horizontal(|ui| {
                let mut en = p.enabled && !p.tripped;
                if ui.checkbox(&mut en, format!("ГЦН-{}", p.id)).changed() {
                    p.enabled = en;
                    if en && p.health > 0.25 {
                        p.tripped = false;
                    }
                    audio.trigger_click();
                }
                ui.add(egui::Slider::new(&mut p.speed_setpoint, 0.2..=1.0).show_value(false));
                let st_col = if p.tripped {
                    Color32::from_rgb(248, 113, 113)
                } else if p.cavitation > 0.2 {
                    Color32::from_rgb(250, 204, 21)
                } else {
                    Color32::from_rgb(148, 163, 184)
                };
                ui.label(
                    RichText::new(format!(
                        "{:.0}% | {:.1}мм/с",
                        p.speed_actual * 100.0,
                        p.vibration_mms
                    ))
                    .size(10.5)
                    .color(st_col),
                );
            });
        }
    });
}

fn render_right_panel(
    ui: &mut egui::Ui,
    sim: &mut PlantSimulation,
    rig: &mut CameraRigState,
    ui_state: &mut UiControlState,
    audio: &ReactorAudioController,
) {
    ui.horizontal_wrapped(|ui| {
        for (tab, title) in [
            (RightTab::SecondaryAndGrid, "⚡ Турбина и Сеть"),
            (RightTab::CoreHexMap, "🔷 37 ТВС"),
            (RightTab::Oscilloscopes, "📈 Графики"),
            (RightTab::DiagnosticsAndFaults, "🛠 Отказы"),
        ] {
            if ui.selectable_label(ui_state.right_tab == tab, title).clicked() {
                ui_state.right_tab = tab;
                audio.trigger_click();
            }
        }
    });
    ui.separator();

    egui::ScrollArea::vertical().show(ui, |ui| match ui_state.right_tab {
        RightTab::SecondaryAndGrid => render_secondary_and_grid_tab(ui, sim, audio),
        RightTab::CoreHexMap => render_hex_core_map_tab(ui, sim, rig, audio),
        RightTab::Oscilloscopes => render_oscilloscopes_tab(ui, sim, audio),
        RightTab::DiagnosticsAndFaults => render_diagnostics_and_faults_tab(ui, sim, ui_state, audio),
    });
}

fn render_secondary_and_grid_tab(
    ui: &mut egui::Ui,
    sim: &mut PlantSimulation,
    audio: &ReactorAudioController,
) {
    // 2 Круговых прибора 2-го контура (Давление пара P2 + Обороты турбины)
    ui.horizontal(|ui| {
        draw_analog_dial(
            ui,
            "ПАР ПГ P2",
            sim.steam_pressure_mpa,
            0.0,
            10.0,
            "МПа",
            7.4,
            8.3,
        );
        draw_analog_dial(
            ui,
            "ТУРБИНА К-1200",
            sim.turbine_rpm,
            0.0,
            3600.0,
            "об/мин",
            3080.0,
            3300.0,
        );
    });

    ui.add_space(4.0);
    // Парогенераторы и питательная вода
    egui::Frame::group(ui.style()).show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.label(RichText::new("ПАРОГЕНЕРАТОРЫ И БРУ").strong().size(12.0));
            if ui.checkbox(&mut sim.auto_sg_level, "Авто ур. ПГ").changed() {
                audio.trigger_click();
            }
        });
        ui.label(format!(
            "Уровень ПГ: {:.1}% | T_пара: {:.1}°C | Q_ПГ: {:.0} МВт",
            sim.sg_level_pct, sim.steam_temp_c, sim.sg_heat_transfer_mw
        ));
        ui.horizontal_wrapped(|ui| {
            if ui.checkbox(&mut sim.feedwater_pumps[0], "ПЭН-1").changed() {
                audio.trigger_click();
            }
            if ui.checkbox(&mut sim.feedwater_pumps[1], "ПЭН-2").changed() {
                audio.trigger_click();
            }
            if ui
                .checkbox(&mut sim.aux_feedwater_pump, "АПЭН (авар.)")
                .on_hover_text("Аварийный питательный насос — работает даже от дизель-генератора!")
                .changed()
            {
                audio.trigger_click();
            }
        });
        ui.add_enabled(
            !sim.auto_sg_level,
            egui::Slider::new(&mut sim.feedwater_valve, 0.0..=1.0).text("Клапан пит. воды"),
        );
        ui.horizontal(|ui| {
            if ui.checkbox(&mut sim.auto_steam_dump, "Авто БРУ-К").changed() {
                audio.trigger_click();
            }
            ui.label(format!("БРУ-К: {:.0}%", sim.bru_k_valve * 100.0));
        });
        ui.add(egui::Slider::new(&mut sim.bru_a_valve, 0.0..=1.0).text("БРУ-А (в атмосферу)"));
    });

    ui.add_space(4.0);
    // Турбина, конденсатор и градирни
    egui::Frame::group(ui.style()).show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.label(RichText::new("ТУРБИНА И ГРАДИРНИ").strong().size(12.0));
            if ui.checkbox(&mut sim.auto_turbine_governor, "Авто ЭГСР").changed() {
                audio.trigger_click();
            }
        });
        if sim.turbine_rpm > 1360.0 && sim.turbine_rpm < 1640.0 {
            ui.label(
                RichText::new("⚠ ЗОНА КРИТИЧЕСКОГО РЕЗОНАНСА ВАЛА (1400–1600 об/мин)!")
                    .strong()
                    .size(11.0)
                    .color(Color32::from_rgb(250, 204, 21)),
            );
        }
        ui.add_enabled(
            !sim.auto_turbine_governor && !sim.turbine_tripped,
            egui::Slider::new(&mut sim.turbine_valve, 0.0..=1.0).text("Клапан турбины"),
        );
        ui.horizontal(|ui| {
            ui.label(format!(
                "Вибрация: {:.2} мм/с | Вакуум: {:.1} кПа",
                sim.turbine_vibration_mms, sim.condenser_vacuum_kpa
            ));
            if sim.turbine_tripped && ui.small_button("Взвести стоп-клапан").clicked() {
                sim.turbine_tripped = false;
                audio.trigger_click();
            }
        });
        ui.horizontal(|ui| {
            if ui.checkbox(&mut sim.condenser_pumps[0], "Градирня ЦН-1").changed() {
                audio.trigger_click();
            }
            if ui.checkbox(&mut sim.condenser_pumps[1], "Градирня ЦН-2").changed() {
                audio.trigger_click();
            }
        });
    });

    ui.add_space(4.0);
    // --- ВЕКТОРНЫЙ СИНХРОНОСКОП И ЭНЕРГОСЕТЬ 500 кВ ---
    egui::Frame::group(ui.style()).show(ui, |ui| {
        ui.label(RichText::new("СИНХРОНОСКОП И ЭНЕРГОСЕТЬ 500 кВ").strong().size(12.0));
        ui.horizontal(|ui| {
            draw_synchronoscope(ui, sim);
            ui.vertical(|ui| {
                let f_gen = sim.turbine_rpm / 60.0;
                ui.label(format!("f_ген:  {:.2} Гц", f_gen));
                ui.label(format!("f_сети: {:.2} Гц", sim.grid_freq_hz));
                ui.label(format!("Угол Δφ: {:+.1}°", sim.sync_phase_deg));
                ui.label(
                    RichText::new(format!("Выдача: {:.0} МВт", sim.electric_power_mw))
                        .strong()
                        .color(Color32::from_rgb(74, 222, 128)),
                );
                ui.label(format!("Собств. нужды: {:.1} МВт", sim.house_load_mw));
                if ui.checkbox(&mut sim.generator_excitation, "Возбуждение ген.").changed() {
                    audio.trigger_click();
                }

                let btn_txt = if sim.grid_breaker_closed {
                    "🔌 ОТКЛЮЧИТЬ ГВГ 500 кВ"
                } else {
                    "⚡ ВКЛЮЧИТЬ ГВГ 500 кВ"
                };
                let btn_col = if sim.grid_breaker_closed {
                    Color32::from_rgb(21, 128, 61)
                } else {
                    Color32::from_rgb(30, 64, 175)
                };
                if ui.add(egui::Button::new(RichText::new(btn_txt).strong().size(11.5)).fill(btn_col)).clicked() {
                    sim.attempt_close_grid_breaker();
                    audio.trigger_heavy_clunk();
                }
            });
        });
    });

    ui.add_space(4.0);
    // --- РЕЗЕРВНЫЕ ДИЗЕЛЬ-ГЕНЕРАТОРЫ РДГ И АККУМУЛЯТОРЫ 220 В ---
    egui::Frame::group(ui.style()).show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.label(RichText::new("ДИЗЕЛЬ-ГЕНЕРАТОРЫ (РДЭС) И СН").strong().size(12.0));
            if ui.checkbox(&mut sim.auto_diesel_avr, "АВР").changed() {
                audio.trigger_click();
            }
        });
        ui.label(format!(
            "Шина 6 кВ: {} | АКБ 220В: {:.0}% | Дизтопливо: {:.0}%",
            if sim.ac_bus_powered { "ПИТАНИЕ НОРМА" } else { "ОБЕСТОЧЕНА!" },
            sim.battery_charge_pct,
            sim.diesel_fuel_pct
        ));
        ui.horizontal(|ui| {
            for d in 0..2 {
                let lbl = if sim.diesel_running[d] {
                    format!("РДГ-{} [РАБОТА]", d + 1)
                } else if sim.diesel_enabled[d] {
                    format!("РДГ-{} [ПУСК {:.0}%]", d + 1, sim.diesel_start_progress[d] * 100.0)
                } else {
                    format!("РДГ-{}", d + 1)
                };
                if ui.checkbox(&mut sim.diesel_enabled[d], lbl).changed() {
                    audio.trigger_click();
                }
            }
        });
    });
}

fn render_hex_core_map_tab(
    ui: &mut egui::Ui,
    sim: &PlantSimulation,
    rig: &mut CameraRigState,
    audio: &ReactorAudioController,
) {
    ui.label(
        RichText::new("ИНТЕРАКТИВНАЯ КАРТОГРАММА 37 ТВС АКТИВНОЙ ЗОНЫ")
            .strong()
            .color(Color32::from_rgb(125, 211, 252)),
    );
    ui.label(
        RichText::new("Кликните любую ТВС для инспекции (синхронизировано с 3D-видом внутри реактора!)")
            .size(11.0)
            .color(Color32::GRAY),
    );

    let desired = EguiVec2::new(ui.available_width().min(325.0), 275.0);
    let (rect, response) = ui.allocate_exact_size(desired, Sense::click());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 6.0, Color32::from_rgb(8, 13, 20));
    painter.rect_stroke(rect, 6.0, Stroke::new(1.0_f32, Color32::from_rgb(38, 58, 82)));

    let center = rect.center();
    let hex_r = 21.5_f32;
    painter.circle_stroke(center, 128.0, Stroke::new(2.0_f32, Color32::from_rgb(48, 72, 98)));

    let click_pos = if response.clicked() {
        response.interact_pointer_pos()
    } else {
        None
    };

    for asm in &sim.assemblies {
        let (wx, wz) = hex_to_world_xz(asm.q, asm.r, 1.0);
        let pos = Pos2::new(center.x + wx * hex_r * 0.92, center.y + wz * hex_r * 0.92);

        if let Some(cp) = click_pos {
            if cp.distance(pos) <= hex_r * 0.85 {
                rig.selected_assembly_idx = asm.index;
                audio.trigger_click();
            }
        }

        // Окраска ТВС по температуре твэла и потоку нейтронов
        let tc = asm.t_clad as f32;
        let fill = if asm.damage > 0.1 {
            Color32::from_rgb(220, 38, 38)
        } else if tc > 650.0 {
            Color32::from_rgb(249, 115, 22)
        } else {
            let blue = (85.0 + asm.local_flux as f32 * 145.0).clamp(45.0, 250.0) as u8;
            let green = (55.0 + ((tc - 250.0).max(0.0) * 0.7)).clamp(35.0, 215.0) as u8;
            Color32::from_rgb(22, green, blue)
        };

        let is_sel = rig.selected_assembly_idx == asm.index;
        draw_hexagon(&painter, pos, hex_r * 0.84, fill, is_sel);
        painter.text(
            pos - EguiVec2::new(0.0, 4.0),
            Align2::CENTER_CENTER,
            format!("{}", asm.index + 1),
            FontId::monospace(9.0),
            Color32::WHITE,
        );
        painter.text(
            pos + EguiVec2::new(0.0, 6.0),
            Align2::CENTER_CENTER,
            format!("{:.0}°", asm.t_clad),
            FontId::monospace(8.5),
            Color32::from_rgb(226, 232, 240),
        );
    }

    if let Some(sel) = sim.assemblies.get(rig.selected_assembly_idx) {
        ui.add_space(4.0);
        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.label(
                RichText::new(format!(
                    "Паспорт ТВС #{} (коорд. q={}, r={})",
                    sel.index + 1,
                    sel.q,
                    sel.r
                ))
                .strong(),
            );
            ui.label(format!("Локальный нейтронный поток: {:.1}% (K_q = {:.2})", sel.local_flux * 100.0, sel.radial_peaking));
            ui.label(format!("Температура топлива UO2:    {:.1} °C", sel.t_fuel));
            ui.label(format!("Температура оболочки Э110:  {:.1} °C", sel.t_clad));
            ui.label(format!("Окисление циркония ZrO2:    {:.2} %", sel.zr_oxidation * 100.0));
            ui.label(format!("Повреждение твэлов:         {:.2} %", sel.damage * 100.0));
            ui.label(match sel.rod_group {
                Some(g) => format!(
                    "Привод СУЗ: Группа №{} (погружение {:.0}%)",
                    g + 1,
                    sim.rod_insertion[g] * 100.0
                ),
                None => "Привод СУЗ: Периферийная ТВС без поглотителя".to_string(),
            });
            if ui.button("🔍 Показать эту ТВС внутри 3D-реактора").clicked() {
                rig.apply_preset(CameraViewMode::InsideReactor, false);
                audio.trigger_click();
            }
        });
    }
}

fn render_oscilloscopes_tab(
    ui: &mut egui::Ui,
    sim: &PlantSimulation,
    audio: &ReactorAudioController,
) {
    ui.label(RichText::new("МНОГОКАНАЛЬНЫЙ САМОПИСЕЦ БЩУ").strong());

    draw_strip_chart(
        ui,
        "Тепловая (голуб.) и Электрическая (зел.) мощность, МВт",
        0.0,
        3600.0,
        &[
            (
                Color32::from_rgb(56, 189, 248),
                sim.history.iter().map(|s| s.thermal_mw as f32).collect(),
            ),
            (
                Color32::from_rgb(74, 222, 128),
                sim.history.iter().map(|s| s.electric_mw as f32).collect(),
            ),
        ],
    );

    draw_strip_chart(
        ui,
        "Давление 1К P1 (оранж., МПа) и Уровень ПГ / 5 (бирюз.)",
        0.0,
        24.0,
        &[
            (
                Color32::from_rgb(251, 146, 60),
                sim.history.iter().map(|s| s.primary_pressure_mpa as f32).collect(),
            ),
            (
                Color32::from_rgb(45, 212, 191),
                sim.history.iter().map(|s| (s.sg_level_pct / 5.0) as f32).collect(),
            ),
        ],
    );

    draw_strip_chart(
        ui,
        "Макс. температура топлива UO2 (°C)",
        0.0,
        2600.0,
        &[(
            Color32::from_rgb(248, 113, 113),
            sim.history.iter().map(|s| s.t_fuel_max as f32).collect(),
        )],
    );

    // Живой осциллограф звукового синтезатора!
    ui.add_space(4.0);
    let wave = if let Ok(guard) = audio.shared.lock() {
        guard.waveform
    } else {
        [0.0; 128]
    };
    draw_strip_chart(
        ui,
        "Акустический осциллограф синтезатора (44.1 кГц)",
        -0.8,
        0.8,
        &[(Color32::from_rgb(192, 132, 252), wave.to_vec())],
    );

    ui.add_space(4.0);
    egui::Frame::group(ui.style()).show(ui, |ui| {
        ui.label(RichText::new("ГЕРМООБОЛОЧКА И РАДИАЦИЯ").strong().size(12.0));
        ui.label(format!(
            "Давление под куполом: {:.1} кПа | T: {:.1} °C",
            sim.containment_pressure_kpa, sim.containment_temp_c
        ));
        ui.label(format!(
            "Концентрация водорода H2: {:.2}% (взрыв > 8.5%)",
            sim.containment_h2_pct
        ));
        ui.label(format!(
            "Целостность купола: {:.0}% | Гамма-фон: {:.2} мкЗв/ч",
            sim.containment_integrity * 100.0,
            sim.dose_rate_usvh
        ));
    });
}

fn render_diagnostics_and_faults_tab(
    ui: &mut egui::Ui,
    sim: &mut PlantSimulation,
    ui_state: &mut UiControlState,
    audio: &ReactorAudioController,
) {
    ui.label(RichText::new("ДИАГНОСТИКА РЕСУРСА И РЕМОНТНАЯ СЛУЖБА").strong());
    ui.label(format!("Ремонтный бюджет станции: {:.1} тыс. кр.", sim.budget_kcredits));

    let repair_btn = egui::Button::new(
        RichText::new("🛠 ВЫЗВАТЬ АВАРИЙНО-РЕМОНТНЫЕ БРИГАДЫ (-35 тыс. кр.)")
            .strong()
            .color(Color32::WHITE),
    )
    .fill(Color32::from_rgb(14, 116, 144));
    if ui.add(repair_btn).clicked() {
        if sim.dispatch_repair_all_damaged() {
            ui_state.notify("🛠 Бригады направлены на восстановление агрегатов!");
            audio.trigger_click();
        } else {
            ui_state.notify("ℹ Все узлы исправны или недостаточно средств.");
        }
    }

    ui.add_space(6.0);
    egui::Frame::group(ui.style()).show(ui, |ui| {
        ui.label(RichText::new("Состояние основных агрегатов:").strong().size(12.0));
        for p in &sim.pumps {
            ui.label(format!(
                "• ГЦН-{}: ресурс {:.0}%, подшипник {:.1}°C, кавитация {:.0}% {}",
                p.id,
                p.health * 100.0,
                p.bearing_temp,
                p.cavitation * 100.0,
                if p.under_repair { "[РЕМОНТ...]" } else if p.tripped { "[АВАР. ОТКЛ]" } else { "" }
            ));
        }
        ui.label(format!("• Ротор и лопатки турбины: {:.0}%", sim.turbine_health * 100.0));
        ui.label(format!(
            "• Дизели РДГ-1 / РДГ-2: {:.0}% / {:.0}%",
            sim.diesel_health[0] * 100.0,
            sim.diesel_health[1] * 100.0
        ));
        ui.label(format!(
            "• Течь 1К (LOCA): {:.1}% | Течь трубок ПГ: {:.1}%",
            sim.loca_break_size * 100.0,
            sim.sg_tube_leak * 100.0
        ));
    });

    ui.add_space(6.0);
    // ИСПЫТАТЕЛЬНЫЙ СТЕНД ИНЖЕКЦИИ ОТКАЗОВ (позволяет игроку вручную смоделировать любую аварию!)
    egui::Frame::group(ui.style()).show(ui, |ui| {
        ui.label(
            RichText::new("⚡ СТЕНД РУЧНОГО МОДЕЛИРОВАНИЯ АВАРИЙ")
                .strong()
                .color(Color32::from_rgb(251, 146, 60)),
        );
        ui.label(
            RichText::new("Протестируйте взаимосвязь всех систем, вызвав отказ вручную:")
                .size(11.0)
                .color(Color32::GRAY),
        );
        if ui
            .button(if sim.external_grid_available {
                "🌩 Оборвать внешнюю ЛЭП 500 кВ (Обесточивание)"
            } else {
                "🔌 Восстановить внешнюю ЛЭП 500 кВ"
            })
            .clicked()
        {
            sim.external_grid_available = !sim.external_grid_available;
            let state_msg = if sim.external_grid_available {
                "Внешняя сеть 500 кВ восстановлена электромонтерами."
            } else {
                "ОБРЫВ ЛЭП 500 кВ! Потеря связи с внешней энергосистемой!"
            };
            sim.push_log(LogSeverity::Alarm, state_msg);
            audio.trigger_heavy_clunk();
        }
        if ui.button("💨 Заклинить клапан ИПУ КД в открытом положении").clicked() {
            sim.porv_stuck_open = true;
            sim.push_log(LogSeverity::Critical, "СТЕНД: Имитация залипания клапана ИПУ КД!");
            audio.trigger_click();
        }
        if ui.button("💧 Создать малую течь 1-го контура (LOCA 12%)").clicked() {
            sim.loca_break_size = (sim.loca_break_size + 0.12).min(0.65);
            sim.push_log(LogSeverity::Critical, "СТЕНД: Разгерметизация трубопровода 1-го контура (LOCA)!");
            audio.trigger_heavy_clunk();
        }
        if ui.button("⚙ Заклинить группу стержней СУЗ №1 и №2").clicked() {
            sim.rod_jammed[0] = true;
            sim.rod_jammed[1] = true;
            sim.push_log(LogSeverity::Alarm, "СТЕНД: Механическое заклинивание групп СУЗ №1 и №2!");
            audio.trigger_click();
        }
        if ui.button("🔧 Прорыв трубки парогенератора (течь 1К -> 2К)").clicked() {
            sim.sg_tube_leak = 0.12;
            sim.push_log(LogSeverity::Alarm, "СТЕНД: Межконтурная течь трубок парогенератора!");
            audio.trigger_click();
        }
    });
}

fn render_bottom_bar(
    ui: &mut egui::Ui,
    sim: &mut PlantSimulation,
    ui_state: &mut UiControlState,
    audio: &ReactorAudioController,
) {
    ui.columns(2, |cols| {
        // Левая колонка: задания текущей смены + диспетчерский график + статистика
        cols[0].horizontal(|ui| {
            ui.label(RichText::new(&sim.scenario_title).strong().color(Color32::from_rgb(125, 211, 252)));
            ui.separator();
            let mins = (sim.sim_time_s / 60.0).floor() as u64;
            let secs = (sim.sim_time_s % 60.0).floor() as u64;
            ui.label(format!("⏱ {:02}:{:02}", mins, secs));
            ui.separator();
            ui.label(format!("⚡ {:.2} МВт·ч", sim.total_energy_mwh));
            ui.separator();
            ui.label(format!("🏆 Рейтинг: {:.0}", sim.operator_score));
        });

        let objectives = evaluate_objectives(sim);
        egui::ScrollArea::vertical()
            .id_source("mission_objectives_scroll")
            .max_height(88.0)
            .show(&mut cols[0], |ui| {
                for obj in objectives {
                    let (icon, col) = if obj.completed {
                        ("✅", Color32::from_rgb(74, 222, 128))
                    } else {
                        ("⬜", Color32::from_rgb(203, 213, 225))
                    };
                    ui.label(RichText::new(format!("{} {}", icon, obj.text)).size(11.5).color(col));
                }
                ui.horizontal(|ui| {
                    if ui.checkbox(&mut sim.dynamic_grid_schedule, "Суточный график ОДУ").changed() {
                        audio.trigger_click();
                    }
                    ui.add_enabled(
                        !sim.dynamic_grid_schedule,
                        egui::Slider::new(&mut sim.grid_demand_mw, 200.0..=NOMINAL_ELECTRIC_MW).text("Задание МВт"),
                    );
                });
            });

        // Правая колонка: оперативный журнал БЩУ
        cols[1].horizontal(|ui| {
            ui.label(RichText::new("📋 ОПЕРАТИВНЫЙ ЖУРНАЛ СОБЫТИЙ СИУР").strong().size(12.0));
            if let Some((ref toast, _)) = ui_state.status_toast {
                ui.separator();
                ui.label(RichText::new(toast).strong().color(Color32::from_rgb(103, 232, 249)));
            }
        });
        egui::ScrollArea::vertical()
            .id_source("event_log_scroll")
            .stick_to_bottom(true)
            .max_height(92.0)
            .show(&mut cols[1], |ui| {
                for entry in &sim.event_log {
                    let col = match entry.severity {
                        LogSeverity::Info => Color32::from_rgb(186, 230, 253),
                        LogSeverity::Warning => Color32::from_rgb(253, 224, 71),
                        LogSeverity::Alarm => Color32::from_rgb(251, 146, 60),
                        LogSeverity::Critical => Color32::from_rgb(248, 113, 113),
                    };
                    let m = (entry.sim_time_s / 60.0).floor() as u64;
                    let s = (entry.sim_time_s % 60.0).floor() as u64;
                    ui.label(
                        RichText::new(format!("[{:02}:{:02}] {}", m, s, entry.message))
                            .size(11.0)
                            .monospace()
                            .color(col),
                    );
                }
            });
    });
}

fn render_minimal_3d_overlay(
    ctx: &egui::Context,
    sim: &PlantSimulation,
    rig: &CameraRigState,
    settings: &AppSettings,
) {
    egui::Window::new("3D ТЕЛЕМЕТРИЯ (Tab — вернуть все приборы)")
        .anchor(Align2::LEFT_BOTTOM, EguiVec2::new(14.0, -14.0))
        .resizable(false)
        .collapsible(false)
        .show(ctx, |ui| {
            ui.label(RichText::new(rig.mode.label_ru()).strong().color(Color32::from_rgb(103, 232, 249)));
            ui.label(format!(
                "Тепловая: {:.0} МВт | Сеть: {:.0} МВт | ρ: {}",
                sim.thermal_power_mw,
                sim.electric_power_mw,
                settings.reactivity_unit.format_value(sim.rho_total_pcm)
            ));
            ui.label(format!(
                "P1: {:.2} МПа | T_вых: {:.1} °C | Турбина: {:.0} об/мин",
                sim.primary_pressure_mpa, sim.t_core_out, sim.turbine_rpm
            ));
        });
}

fn render_3d_viewport_hud(ctx: &egui::Context, rig: &CameraRigState, ui_state: &UiControlState) {
    if let Some(ref hint) = rig.hovered_3d_hint {
        egui::Area::new(egui::Id::new("hover_3d_tooltip"))
            .anchor(
                Align2::CENTER_BOTTOM,
                EguiVec2::new(0.0, if ui_state.hide_side_panels { -22.0 } else { -136.0 }),
            )
            .show(ctx, |ui| {
                egui::Frame::none()
                    .fill(Color32::from_rgba_unmultiplied(10, 22, 34, 235))
                    .stroke(Stroke::new(1.2_f32, Color32::from_rgb(56, 189, 248)))
                    .rounding(Rounding::same(6.0))
                    .inner_margin(egui::Margin::symmetric(12.0, 6.0))
                    .show(ui, |ui| {
                        ui.label(
                            RichText::new(format!("🖱 ЛКМ в 3D: {}", hint))
                                .strong()
                                .size(12.5)
                                .color(Color32::from_rgb(224, 242, 254)),
                        );
                    });
            });
    }
}

#[allow(clippy::too_many_arguments)]
fn render_modals(
    ctx: &egui::Context,
    sim: &mut PlantSimulation,
    rig: &mut CameraRigState,
    ui_state: &mut UiControlState,
    settings: &mut AppSettings,
    persistence: &mut PersistenceManager,
    audio: &ReactorAudioController,
) {
    match ui_state.modal {
        ActiveModal::None => {}
        ActiveModal::Scenarios => {
            let mut open = true;
            egui::Window::new("🎯 ВЫБОР СЦЕНАРИЯ И РЕЖИМА СМЕНЫ (7 ПРОГРАММ)")
                .open(&mut open)
                .default_width(690.0)
                .anchor(Align2::CENTER_CENTER, EguiVec2::ZERO)
                .show(ctx, |ui| {
                    egui::ScrollArea::vertical().max_height(470.0).show(ui, |ui| {
                        for sc in SCENARIOS {
                            egui::Frame::group(ui.style()).show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new(sc.title)
                                            .strong()
                                            .size(14.5)
                                            .color(Color32::from_rgb(125, 211, 252)),
                                    );
                                    ui.label(
                                        RichText::new(format!("[{} | Сложность: {}]", sc.badge, sc.difficulty_label))
                                            .size(11.5)
                                            .color(Color32::from_rgb(250, 204, 21)),
                                    );
                                });
                                ui.label(sc.summary);
                                ui.label(
                                    RichText::new(format!("🔬 Физика сценария: {}", sc.physics_focus))
                                        .italics()
                                        .size(11.5)
                                        .color(Color32::from_rgb(148, 163, 184)),
                                );
                                if ui.button("▶ Запустить этот сценарий").clicked() {
                                    *sim = build_scenario(sc.id);
                                    ui_state.paused = false;
                                    ui_state.modal = ActiveModal::None;
                                    if sc.id == "cold_startup" {
                                        rig.apply_preset(CameraViewMode::ControlRoom, false);
                                    }
                                    ui_state.notify(format!("Запущен сценарий: {}", sc.title));
                                    audio.trigger_heavy_clunk();
                                }
                            });
                            ui.add_space(4.0);
                        }
                    });
                });
            if !open {
                ui_state.modal = ActiveModal::None;
            }
        }
        ActiveModal::Saves => {
            let mut open = true;
            egui::Window::new("💾 УПРАВЛЕНИЕ СОХРАНЕНИЯМИ ЭНЕРГОБЛОКА (ОФЛАЙН JSON)")
                .open(&mut open)
                .default_width(640.0)
                .anchor(Align2::CENTER_CENTER, EguiVec2::ZERO)
                .show(ctx, |ui| {
                    ui.label(
                        RichText::new(format!(
                            "Локальный каталог проекта: {} (папка saves/)",
                            persistence.base_dir.display()
                        ))
                        .size(11.0)
                        .color(Color32::GRAY),
                    );
                    ui.horizontal(|ui| {
                        ui.label("Подпись нового сохранения:");
                        ui.text_edit_singleline(&mut ui_state.custom_save_name);
                    });
                    ui.separator();

                    egui::ScrollArea::vertical().max_height(420.0).show(ui, |ui| {
                        for idx in 0..6 {
                            let slot_title = if idx == 0 {
                                "⚡ Быстрый слот (F5 / F9)".to_string()
                            } else {
                                format!("📁 Слот сохранения #{}", idx)
                            };
                            egui::Frame::group(ui.style()).show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new(&slot_title).strong().size(13.5));
                                    if let Some(meta) = persistence.slot_metas[idx].clone() {
                                        ui.label(
                                            RichText::new(format!(
                                                "— «{}» ({})",
                                                meta.label, meta.state_label
                                            ))
                                            .color(Color32::from_rgb(125, 211, 252)),
                                        );
                                    } else {
                                        ui.label(RichText::new("— [Свободно]").color(Color32::GRAY));
                                    }
                                });

                                if let Some(meta) = persistence.slot_metas[idx].clone() {
                                    ui.label(
                                        RichText::new(format!(
                                            "Сценарий: {} | Мощность: {:.0} МВт_т / {:.0} МВт_э | Выработка: {:.2} МВт·ч | Очки: {:.0}",
                                            meta.scenario_title, meta.thermal_mw, meta.electric_mw, meta.total_energy_mwh, meta.operator_score
                                        ))
                                        .size(11.5),
                                    );
                                }

                                ui.horizontal(|ui| {
                                    if ui.button("💾 Сохранить сюда").clicked() {
                                        let name = ui_state.custom_save_name.clone();
                                        match persistence.save_slot(idx, &name, sim) {
                                            Ok(()) => {
                                                ui_state.notify(format!("Сохранено в слот #{}", idx));
                                                audio.trigger_click();
                                            }
                                            Err(e) => ui_state.notify(format!("Ошибка: {}", e)),
                                        }
                                    }
                                    if persistence.slot_metas[idx].is_some() {
                                        if ui.button("📂 Загрузить").clicked() {
                                            match persistence.load_slot(idx) {
                                                Ok(loaded) => {
                                                    *sim = loaded;
                                                    ui_state.modal = ActiveModal::None;
                                                    ui_state.notify(format!("Загружен слот #{}", idx));
                                                    audio.trigger_heavy_clunk();
                                                }
                                                Err(e) => ui_state.notify(format!("Ошибка: {}", e)),
                                            }
                                        }
                                        if ui.button("🗑 Удалить").clicked() {
                                            let _ = persistence.delete_slot(idx);
                                            audio.trigger_click();
                                        }
                                    }
                                });
                            });
                            ui.add_space(3.0);
                        }
                    });
                });
            if !open {
                ui_state.modal = ActiveModal::None;
            }
        }
        ActiveModal::Settings => {
            let mut open = true;
            egui::Window::new("⚙ НАСТРОЙКИ СИМУЛЯТОРА, АУДИО И 3D-ГРАФИКИ")
                .open(&mut open)
                .default_width(540.0)
                .anchor(Align2::CENTER_CENTER, EguiVec2::ZERO)
                .show(ctx, |ui| {
                    let mut changed = false;

                    ui.heading("🔊 Процедурный звуковой синтезатор");
                    changed |= ui.checkbox(&mut settings.audio_enabled, "Включить звуковой движок (44.1 кГц)").changed();
                    changed |= ui.add(egui::Slider::new(&mut settings.master_volume, 0.0..=1.0).text("Общая громкость")).changed();
                    changed |= ui.add(egui::Slider::new(&mut settings.alarm_volume, 0.0..=1.0).text("Сирены и зуммер БЩУ")).changed();
                    changed |= ui.add(egui::Slider::new(&mut settings.geiger_volume, 0.0..=1.0).text("Счетчик Гейгера-Мюллера")).changed();
                    changed |= ui.add(egui::Slider::new(&mut settings.machinery_volume, 0.0..=1.0).text("Гул ГЦН, турбины и пара")).changed();

                    ui.separator();
                    ui.heading("🎥 3D-рендеринг и управление камерой");
                    changed |= ui.add(egui::Slider::new(&mut settings.cherenkov_glow_intensity, 0.2..=2.2).text("Яркость свечения Черенкова")).changed();
                    changed |= ui.add(egui::Slider::new(&mut settings.particle_density, 0.3..=1.5).text("Плотность 3D-облаков пара и пузырьков")).changed();
                    changed |= ui.checkbox(&mut settings.enable_shadows, "Динамические 3D-тени источников света").changed();
                    changed |= ui.checkbox(&mut settings.smooth_camera_transitions, "Плавный перелет между 3D-режимами").changed();
                    changed |= ui.add(egui::Slider::new(&mut settings.camera_fov_deg, 42.0..=78.0).text("Угол обзора 3D-камеры (FOV °)")).changed();
                    changed |= ui.add(egui::Slider::new(&mut settings.camera_sensitivity, 0.3..=2.5).text("Чувствительность вращения ПКМ")).changed();

                    ui.separator();
                    ui.heading("📐 Интерфейс и физические единицы");
                    if ui.add(egui::Slider::new(&mut settings.ui_scale, 0.85..=1.25).text("Масштаб приборов UI")).changed() {
                        configure_scada_theme(ctx, settings.ui_scale);
                        changed = true;
                    }
                    changed |= ui.checkbox(&mut settings.auto_pause_on_meltdown, "Автопауза при плавлении зоны / взрыве").changed();

                    ui.horizontal(|ui| {
                        ui.label("Единицы реактивности:");
                        for unit in [ReactivityUnit::Pcm, ReactivityUnit::Dollars, ReactivityUnit::PercentDkK] {
                            if ui.selectable_label(settings.reactivity_unit == unit, unit.label()).clicked() {
                                settings.reactivity_unit = unit;
                                changed = true;
                            }
                        }
                    });

                    ui.horizontal(|ui| {
                        ui.label("Режим износа и случайных отказов:");
                        for diff in [
                            FailureDifficulty::Training,
                            FailureDifficulty::Engineering,
                            FailureDifficulty::Hardcore,
                        ] {
                            if ui.selectable_label(sim.difficulty == diff, diff.label_ru()).clicked() {
                                sim.difficulty = diff;
                                audio.trigger_click();
                            }
                        }
                    });

                    if changed {
                        let _ = persistence.save_settings(settings);
                    }

                    ui.separator();
                    if ui.button("Сбросить настройки по умолчанию").clicked() {
                        *settings = AppSettings::default();
                        configure_scada_theme(ctx, settings.ui_scale);
                        let _ = persistence.save_settings(settings);
                        audio.trigger_click();
                    }
                });
            if !open {
                ui_state.modal = ActiveModal::None;
            }
        }
        ActiveModal::Documentation => {
            let mut open = true;
            egui::Window::new("📚 НАУЧНО-ИНЖЕНЕРНАЯ ДОКУМЕНТАЦИЯ И РУКОВОДСТВО СИУР")
                .open(&mut open)
                .default_width(760.0)
                .anchor(Align2::CENTER_CENTER, EguiVec2::ZERO)
                .show(ctx, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        for (idx, ch) in DOC_CHAPTERS.iter().enumerate() {
                            if ui
                                .selectable_label(ui_state.selected_doc_chapter == idx, ch.title)
                                .clicked()
                            {
                                ui_state.selected_doc_chapter = idx;
                                audio.trigger_click();
                            }
                        }
                    });
                    ui.separator();

                    if let Some(ch) = DOC_CHAPTERS.get(ui_state.selected_doc_chapter) {
                        ui.heading(
                            RichText::new(format!("[{}] {}", ch.code, ch.title))
                                .color(Color32::from_rgb(103, 232, 249)),
                        );
                        ui.label(RichText::new(ch.subtitle).italics().color(Color32::from_rgb(148, 163, 184)));
                        ui.add_space(6.0);
                        egui::ScrollArea::vertical().max_height(410.0).show(ui, |ui| {
                            for (sec_title, sec_body) in ch.sections {
                                egui::Frame::group(ui.style()).show(ui, |ui| {
                                    ui.label(
                                        RichText::new(*sec_title)
                                            .strong()
                                            .size(13.5)
                                            .color(Color32::from_rgb(250, 204, 21)),
                                    );
                                    ui.add_space(3.0);
                                    ui.label(RichText::new(*sec_body).size(12.5));
                                });
                                ui.add_space(5.0);
                            }
                        });
                    }
                });
            if !open {
                ui_state.modal = ActiveModal::None;
            }
        }
    }
}

// =========================================================================
// КАСТОМНЫЕ ВЕКТОРНЫЕ ИНЖЕНЕРНЫЕ ПРИБОРЫ (EGUI PAINTER)
// =========================================================================

#[allow(clippy::too_many_arguments)]
fn draw_analog_dial(
    ui: &mut egui::Ui,
    title: &str,
    value: f64,
    min_v: f64,
    max_v: f64,
    unit: &str,
    warn_thresh: f64,
    crit_thresh: f64,
) {
    let size = EguiVec2::new(152.0, 112.0);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let painter = ui.painter_at(rect);

    painter.rect_filled(rect, 6.0, Color32::from_rgb(9, 14, 21));
    painter.rect_stroke(rect, 6.0, Stroke::new(1.0_f32, Color32::from_rgb(36, 54, 74)));

    painter.text(
        Pos2::new(rect.center().x, rect.top() + 11.0),
        Align2::CENTER_CENTER,
        title,
        FontId::proportional(10.5),
        Color32::from_rgb(148, 163, 184),
    );

    let c = Pos2::new(rect.center().x, rect.top() + 66.0);
    let r = 38.0_f32;
    let a_start = std::f32::consts::PI * 0.78;
    let a_sweep = std::f32::consts::PI * 1.44;

    // Рисуем деления шкалы дуги
    for step in 0..=24 {
        let f = step as f32 / 24.0;
        let ang = a_start + f * a_sweep;
        let v_here = min_v + (f as f64) * (max_v - min_v);
        let tick_col = if v_here >= crit_thresh {
            Color32::from_rgb(239, 68, 68)
        } else if v_here >= warn_thresh {
            Color32::from_rgb(245, 158, 11)
        } else {
            Color32::from_rgb(56, 189, 248)
        };
        let r_in = if step % 4 == 0 { r - 6.5 } else { r - 3.5 };
        let p1 = Pos2::new(c.x + ang.cos() * r_in, c.y + ang.sin() * r_in);
        let p2 = Pos2::new(c.x + ang.cos() * r, c.y + ang.sin() * r);
        painter.line_segment([p1, p2], Stroke::new(if step % 4 == 0 { 2.0_f32 } else { 1.0_f32 }, tick_col));
    }

    // Стрелка манометра
    let norm = ((value - min_v) / (max_v - min_v)).clamp(0.0, 1.05) as f32;
    let needle_ang = a_start + norm * a_sweep;
    let tip = Pos2::new(
        c.x + needle_ang.cos() * (r - 4.0),
        c.y + needle_ang.sin() * (r - 4.0),
    );
    let needle_col = if value >= crit_thresh {
        Color32::from_rgb(248, 113, 113)
    } else {
        Color32::from_rgb(251, 191, 36)
    };
    painter.line_segment([c, tip], Stroke::new(2.4_f32, needle_col));
    painter.circle_filled(c, 4.0, Color32::from_rgb(226, 232, 240));

    // Цифровой индикатор внизу циферблата
    let val_str = if max_v >= 500.0 {
        format!("{:.0} {}", value, unit)
    } else {
        format!("{:.2} {}", value, unit)
    };
    painter.text(
        Pos2::new(rect.center().x, rect.bottom() - 12.0),
        Align2::CENTER_CENTER,
        val_str,
        FontId::monospace(12.0),
        Color32::WHITE,
    );
}

fn draw_synchronoscope(ui: &mut egui::Ui, sim: &PlantSimulation) {
    let size = EguiVec2::new(124.0, 128.0);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let painter = ui.painter_at(rect);

    painter.rect_filled(rect, 6.0, Color32::from_rgb(8, 13, 20));
    painter.rect_stroke(rect, 6.0, Stroke::new(1.0_f32, Color32::from_rgb(40, 62, 86)));

    let c = Pos2::new(rect.center().x, rect.center().y - 4.0);
    let r = 44.0_f32;
    painter.circle_stroke(c, r, Stroke::new(1.5_f32, Color32::from_rgb(71, 85, 105)));

    // Зеленый сектор допустимой синхронизации (±18° вокруг 12 часов = -PI/2)
    for deg in (-18..=18).step_by(3) {
        let a = (deg as f32 - 90.0).to_radians();
        let p1 = Pos2::new(c.x + a.cos() * (r - 6.0), c.y + a.sin() * (r - 6.0));
        let p2 = Pos2::new(c.x + a.cos() * r, c.y + a.sin() * r);
        painter.line_segment([p1, p2], Stroke::new(2.5_f32, Color32::from_rgb(34, 197, 94)));
    }

    let phase_rad = (sim.sync_phase_deg as f32 - 90.0).to_radians();
    let tip = Pos2::new(c.x + phase_rad.cos() * (r - 5.0), c.y + phase_rad.sin() * (r - 5.0));
    let in_sync = (sim.turbine_rpm / 60.0 - sim.grid_freq_hz).abs() <= 0.22 && sim.sync_phase_deg.abs() <= 18.0;

    let col = if sim.grid_breaker_closed || in_sync {
        Color32::from_rgb(74, 222, 128)
    } else {
        Color32::from_rgb(251, 146, 60)
    };
    painter.line_segment([c, tip], Stroke::new(2.6_f32, col));
    painter.circle_filled(c, 4.5, col);

    let status_lbl = if sim.grid_breaker_closed {
        "В СЕТИ (СИНХР.)"
    } else if in_sync && sim.generator_excitation {
        "ГОТОВ К ВКЛЮЧ.!"
    } else {
        "ЛОВИТЕ 12 ЧАСОВ"
    };
    painter.text(
        Pos2::new(rect.center().x, rect.bottom() - 10.0),
        Align2::CENTER_CENTER,
        status_lbl,
        FontId::monospace(9.5),
        col,
    );
}

fn draw_hexagon(painter: &egui::Painter, center: Pos2, radius: f32, fill: Color32, selected: bool) {
    let mut pts = Vec::with_capacity(6);
    for i in 0..6 {
        let angle = (60.0 * i as f32 - 30.0).to_radians();
        pts.push(Pos2::new(center.x + radius * angle.cos(), center.y + radius * angle.sin()));
    }
    let stroke = if selected {
        Stroke::new(2.4_f32, Color32::from_rgb(250, 204, 21))
    } else {
        Stroke::new(1.0_f32, Color32::from_rgb(15, 23, 35))
    };
    painter.add(egui::Shape::convex_polygon(pts, fill, stroke));
}

fn draw_strip_chart(
    ui: &mut egui::Ui,
    title: &str,
    min_y: f32,
    max_y: f32,
    series: &[(Color32, Vec<f32>)],
) {
    ui.label(RichText::new(title).size(11.0).color(Color32::from_rgb(186, 230, 253)));
    let desired = EguiVec2::new(ui.available_width(), 82.0);
    let (rect, _) = ui.allocate_exact_size(desired, Sense::hover());
    let painter = ui.painter_at(rect);

    painter.rect_filled(rect, 4.0, Color32::from_rgb(7, 11, 17));
    painter.rect_stroke(rect, 4.0, Stroke::new(1.0_f32, Color32::from_rgb(32, 48, 66)));

    // Сетка осциллографа
    for g in 1..4 {
        let y = rect.top() + rect.height() * (g as f32 / 4.0);
        painter.line_segment(
            [Pos2::new(rect.left(), y), Pos2::new(rect.right(), y)],
            Stroke::new(0.6_f32, Color32::from_rgb(20, 32, 45)),
        );
    }

    let span_y = (max_y - min_y).max(1e-4);
    for (color, data) in series {
        if data.len() < 2 {
            continue;
        }
        let n = data.len();
        let mut pts = Vec::with_capacity(n);
        for (i, &val) in data.iter().enumerate() {
            let x = rect.left() + 3.0 + (i as f32 / (n - 1) as f32) * (rect.width() - 6.0);
            let norm = ((val - min_y) / span_y).clamp(0.0, 1.0);
            let y = rect.bottom() - 3.0 - norm * (rect.height() - 6.0);
            pts.push(Pos2::new(x, y));
        }
        painter.add(egui::Shape::line(pts, Stroke::new(1.6_f32, *color)));
    }
}
