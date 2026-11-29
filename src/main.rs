mod audio;
mod docs;
mod persistence;
mod physics;
mod scenarios;
mod scene3d;
mod ui;

use audio::ReactorAudioController;
use bevy::prelude::*;
use bevy::window::WindowResolution;
use bevy_egui::EguiPlugin;
use persistence::{AppSettings, PersistenceManager};
use physics::PlantSimulation;
use scene3d::{
    handle_3d_console_picking_system, setup_3d_world, sync_3d_control_room_and_core_system,
    sync_3d_lights_system, sync_3d_particles_and_exterior_system, update_camera_rig_system,
    CameraRigState,
};
use ui::{render_scada_ui_system, UiControlState};

fn main() {
    let persistence = PersistenceManager::new();
    let settings = persistence.load_settings();
    let audio_ctrl = ReactorAudioController::start();

    App::new()
        .add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window {
                title: "КРОНОС-IV: ВВЭР-1200 — Научно-Игровой 3D Комплекс Управления АЭС".to_string(),
                resolution: WindowResolution::new(1520.0, 920.0),
                present_mode: bevy::window::PresentMode::AutoVsync,
                ..default()
            }),
            ..default()
        }))
        .add_plugins(EguiPlugin)
        .insert_resource(PlantSimulation::new_nominal_100pct())
        .insert_resource(persistence)
        .insert_resource(settings)
        .insert_resource(audio_ctrl)
        .init_resource::<CameraRigState>()
        .init_resource::<UiControlState>()
        .add_systems(Startup, setup_3d_world)
        .add_systems(
            Update,
            (
                step_physics_and_audio_system,
                render_scada_ui_system,
                update_camera_rig_system,
                handle_3d_console_picking_system,
                sync_3d_control_room_and_core_system,
                sync_3d_particles_and_exterior_system,
                sync_3d_lights_system,
            )
                .chain(),
        )
        .run();
}

/// Единый связующий шаг: интегрирование системы ОДУ энергоблока + передача состояния в звуковой синтезатор
fn step_physics_and_audio_system(
    time: Res<Time>,
    mut sim: ResMut<PlantSimulation>,
    ui_state: Res<UiControlState>,
    settings: Res<AppSettings>,
    rig: Res<CameraRigState>,
    audio: Res<ReactorAudioController>,
) {
    let raw_dt = time.delta_seconds_f64().min(0.05);

    let prev_rods = sim.rod_insertion;
    if !ui_state.paused {
        let sim_dt = raw_dt * ui_state.time_warp;
        sim.step(sim_dt);
    }
    let rod_speed = sim
        .rod_insertion
        .iter()
        .zip(prev_rods.iter())
        .map(|(a, b)| (a - b).abs() / raw_dt.max(1e-4))
        .fold(0.0_f64, f64::max) as f32;

    if let Ok(mut guard) = audio.shared.lock() {
        guard.enabled = settings.audio_enabled && !ui_state.paused;
        guard.master_vol = settings.master_volume;
        guard.alarm_vol = settings.alarm_volume;
        guard.geiger_vol = settings.geiger_volume;
        guard.machinery_vol = settings.machinery_volume;
        guard.space = rig.mode.acoustic_space();

        guard.neutron_flux = sim.neutron_flux as f32;
        guard.dose_rate_usvh = sim.dose_rate_usvh as f32;
        guard.pump_flow_frac = (sim.coolant_flow_pct / 100.0).clamp(0.0, 1.2) as f32;
        guard.pump_cavitation = sim
            .pumps
            .iter()
            .map(|p| p.cavitation)
            .fold(0.0_f64, f64::max) as f32;
        guard.core_void = sim.core_void_fraction as f32;
        guard.turbine_rpm = sim.turbine_rpm as f32;
        guard.turbine_vibration = sim.turbine_vibration_mms as f32;
        guard.steam_vent_intensity =
            (sim.bru_a_valve + sim.porv_actual_open * 0.8 + sim.bru_k_valve * 0.25) as f32;
        guard.diesel_running_count =
            (sim.diesel_running[0] as u8) + (sim.diesel_running[1] as u8);
        guard.grid_connected = sim.grid_breaker_closed && sim.external_grid_available;
        guard.arc_flash_intensity = sim.grid_arc_flash_timer as f32;
        guard.rod_motion_speed = rod_speed;

        let crit = sim.alarms.any_critical() && !sim.alarm_horn_silenced;
        let warn = sim.alarms.any_warning() && !crit && !sim.alarm_horn_silenced;
        guard.critical_siren = crit;
        guard.warning_buzzer = warn;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::ecs::schedule::Schedule;

    #[test]
    fn bevy_ecs_systems_have_zero_b0001_conflicts() {
        let mut world = World::new();
        let mut startup_schedule = Schedule::default();
        startup_schedule.add_systems(setup_3d_world);
        startup_schedule
            .initialize(&mut world)
            .expect("Startup schedule must have zero B0001 conflicts");

        let mut update_schedule = Schedule::default();
        update_schedule.add_systems(
            (
                step_physics_and_audio_system,
                render_scada_ui_system,
                update_camera_rig_system,
                handle_3d_console_picking_system,
                sync_3d_control_room_and_core_system,
                sync_3d_particles_and_exterior_system,
                sync_3d_lights_system,
            )
                .chain(),
        );
        update_schedule
            .initialize(&mut world)
            .expect("Update schedule must have zero B0001 conflicts");

        // Дополнительно прогоняем реальное создание всех 3D-мешей/материалов и 3D-синхронизацию в памяти!
        world.insert_resource(Assets::<Mesh>::default());
        world.insert_resource(Assets::<StandardMaterial>::default());
        world.insert_resource(Time::<()>::default());
        world.insert_resource(PlantSimulation::new_nominal_100pct());
        world.insert_resource(AppSettings::default());
        world.insert_resource(CameraRigState::default());

        startup_schedule.run(&mut world);

        let mut visual_sync_schedule = Schedule::default();
        visual_sync_schedule.add_systems(
            (
                sync_3d_control_room_and_core_system,
                sync_3d_particles_and_exterior_system,
                sync_3d_lights_system,
            )
                .chain(),
        );
        visual_sync_schedule.run(&mut world);
    }
}
