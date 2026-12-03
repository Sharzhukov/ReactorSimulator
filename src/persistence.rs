use crate::physics::PlantSimulation;
use bevy::prelude::Resource;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ReactivityUnit {
    Pcm,
    Dollars,
    PercentDkK,
}

impl ReactivityUnit {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Pcm => "pcm (10⁻⁵ Δk/k)",
            Self::Dollars => "Доллары реактивности ($ = ρ/β)",
            Self::PercentDkK => "% Δk/k",
        }
    }

    pub fn format_value(&self, pcm: f64) -> String {
        match self {
            Self::Pcm => format!("{:+.0} pcm", pcm),
            Self::Dollars => format!("{:+.2} $", pcm / 650.0),
            Self::PercentDkK => format!("{:+.3} %", pcm * 0.001),
        }
    }
}

/// Полный набор пользовательских настроек приложения, сохраняемый офлайн в JSON
#[derive(Resource, Clone, Debug, Serialize, Deserialize)]
pub struct AppSettings {
    // --- Аудио ---
    pub audio_enabled: bool,
    pub master_volume: f32,
    pub alarm_volume: f32,
    pub geiger_volume: f32,
    pub machinery_volume: f32,

    // --- 3D Графика и Камера ---
    pub cherenkov_glow_intensity: f32,
    pub enable_shadows: bool,
    pub particle_density: f32,
    pub camera_fov_deg: f32,
    pub camera_sensitivity: f32,
    pub smooth_camera_transitions: bool,

    // --- Интерфейс и Симуляция ---
    pub ui_scale: f32,
    pub show_tooltips: bool,
    pub auto_pause_on_meltdown: bool,
    pub reactivity_unit: ReactivityUnit,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            audio_enabled: true,
            master_volume: 0.68,
            alarm_volume: 0.72,
            geiger_volume: 0.55,
            machinery_volume: 0.62,

            cherenkov_glow_intensity: 1.0,
            enable_shadows: true,
            particle_density: 1.0,
            camera_fov_deg: 54.0,
            camera_sensitivity: 1.0,
            smooth_camera_transitions: true,

            ui_scale: 1.0,
            show_tooltips: true,
            auto_pause_on_meltdown: false,
            reactivity_unit: ReactivityUnit::Pcm,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SaveSlotMeta {
    pub slot_index: usize,
    pub label: String,
    pub unix_timestamp: u64,
    pub scenario_title: String,
    pub state_label: String,
    pub sim_time_s: f64,
    pub electric_mw: f64,
    pub thermal_mw: f64,
    pub total_energy_mwh: f64,
    pub operator_score: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SaveBundle {
    pub meta: SaveSlotMeta,
    pub simulation: PlantSimulation,
}

#[derive(Resource)]
pub struct PersistenceManager {
    pub base_dir: PathBuf,
    pub saves_dir: PathBuf,
    pub settings_path: PathBuf,
    pub slot_metas: [Option<SaveSlotMeta>; 6], // 0 = QuickSave (F5), 1..=5 = Слоты 1..5
}

impl PersistenceManager {
    pub fn new() -> Self {
        let base_dir = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
        let saves_dir = base_dir.join("saves");
        let config_dir = base_dir.join("config");
        let _ = fs::create_dir_all(&saves_dir);
        let _ = fs::create_dir_all(&config_dir);

        let settings_path = config_dir.join("settings.json");
        let mut mgr = Self {
            base_dir,
            saves_dir,
            settings_path,
            slot_metas: Default::default(),
        };
        mgr.refresh_slots();
        mgr
    }

    fn slot_path(&self, slot_index: usize) -> PathBuf {
        if slot_index == 0 {
            self.saves_dir.join("quicksave.json")
        } else {
            self.saves_dir.join(format!("slot_{}.json", slot_index))
        }
    }

    pub fn load_settings(&self) -> AppSettings {
        if let Ok(raw) = fs::read_to_string(&self.settings_path) {
            if let Ok(parsed) = serde_json::from_str::<AppSettings>(&raw) {
                return parsed;
            }
        }
        let default_settings = AppSettings::default();
        let _ = self.save_settings(&default_settings);
        default_settings
    }

    pub fn save_settings(&self, settings: &AppSettings) -> Result<(), String> {
        let json = serde_json::to_string_pretty(settings).map_err(|e| e.to_string())?;
        fs::write(&self.settings_path, json).map_err(|e| e.to_string())
    }

    pub fn save_slot(&mut self, slot_index: usize, custom_label: &str, sim: &PlantSimulation) -> Result<(), String> {
        let now_ts = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);

        let label = if custom_label.trim().is_empty() {
            if slot_index == 0 {
                "Быстрое сохранение (F5)".to_string()
            } else {
                format!("Оперативный снимок смены #{}", slot_index)
            }
        } else {
            custom_label.trim().to_string()
        };

        let meta = SaveSlotMeta {
            slot_index,
            label,
            unix_timestamp: now_ts,
            scenario_title: sim.scenario_title.clone(),
            state_label: sim.state.label_ru().to_string(),
            sim_time_s: sim.sim_time_s,
            electric_mw: sim.electric_power_mw,
            thermal_mw: sim.thermal_power_mw,
            total_energy_mwh: sim.total_energy_mwh,
            operator_score: sim.operator_score,
        };

        let bundle = SaveBundle {
            meta: meta.clone(),
            simulation: sim.clone(),
        };

        let path = self.slot_path(slot_index);
        let json = serde_json::to_string_pretty(&bundle).map_err(|e| e.to_string())?;
        fs::write(&path, json).map_err(|e| e.to_string())?;
        if slot_index < self.slot_metas.len() {
            self.slot_metas[slot_index] = Some(meta);
        }
        Ok(())
    }

    pub fn load_slot(&mut self, slot_index: usize) -> Result<PlantSimulation, String> {
        let path = self.slot_path(slot_index);
        Self::read_bundle(&path).map(|b| b.simulation)
    }

    pub fn delete_slot(&mut self, slot_index: usize) -> Result<(), String> {
        let path = self.slot_path(slot_index);
        if path.exists() {
            fs::remove_file(&path).map_err(|e| e.to_string())?;
        }
        if slot_index < self.slot_metas.len() {
            self.slot_metas[slot_index] = None;
        }
        Ok(())
    }

    pub fn refresh_slots(&mut self) {
        for idx in 0..self.slot_metas.len() {
            let path = self.slot_path(idx);
            self.slot_metas[idx] = Self::read_bundle(&path).ok().map(|b| b.meta);
        }
    }

    fn read_bundle(path: &Path) -> Result<SaveBundle, String> {
        let raw = fs::read_to_string(path).map_err(|e| format!("Ошибка чтения файла: {}", e))?;
        serde_json::from_str::<SaveBundle>(&raw).map_err(|e| format!("Ошибка формата сохранения: {}", e))
    }
}
