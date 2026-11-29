use bevy::prelude::*;
use rodio::{OutputStream, Sink, Source};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Какой 3D-режим камеры сейчас активен (влияет и на пространственную окраску звука!)
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AcousticSpace {
    ControlRoom,
    InsideReactor,
    ExteriorPlant,
}

#[derive(Clone, Debug)]
pub struct AudioSharedState {
    pub enabled: bool,
    pub master_vol: f32,
    pub alarm_vol: f32,
    pub geiger_vol: f32,
    pub machinery_vol: f32,
    pub space: AcousticSpace,

    // Физические входы от симуляции:
    pub neutron_flux: f32,
    pub dose_rate_usvh: f32,
    pub pump_flow_frac: f32,
    pub pump_cavitation: f32,
    pub core_void: f32,
    pub turbine_rpm: f32,
    pub turbine_vibration: f32,
    pub steam_vent_intensity: f32, // БРУ-А + ИПУ КД + ПК
    pub diesel_running_count: u8,
    pub grid_connected: bool,
    pub arc_flash_intensity: f32,
    pub rod_motion_speed: f32,

    // Тревоги (с учетом кнопки «Квитировать звук»):
    pub critical_siren: bool,
    pub warning_buzzer: bool,

    // Импульсные звуки нажатий кнопок / тумблеров / ударов:
    pub switch_click_impulse: f32,
    pub heavy_clunk_impulse: f32,

    // Буфер для отрисовки живого осциллографа звука в GUI
    pub waveform: [f32; 128],
    pub audio_device_active: bool,
}

impl Default for AudioSharedState {
    fn default() -> Self {
        Self {
            enabled: true,
            master_vol: 0.68,
            alarm_vol: 0.72,
            geiger_vol: 0.55,
            machinery_vol: 0.62,
            space: AcousticSpace::ControlRoom,

            neutron_flux: 1.0,
            dose_rate_usvh: 0.18,
            pump_flow_frac: 1.0,
            pump_cavitation: 0.0,
            core_void: 0.0,
            turbine_rpm: 3000.0,
            turbine_vibration: 1.8,
            steam_vent_intensity: 0.0,
            diesel_running_count: 0,
            grid_connected: true,
            arc_flash_intensity: 0.0,
            rod_motion_speed: 0.0,

            critical_siren: false,
            warning_buzzer: false,

            switch_click_impulse: 0.0,
            heavy_clunk_impulse: 0.0,

            waveform: [0.0; 128],
            audio_device_active: false,
        }
    }
}

#[derive(Resource, Clone)]
pub struct ReactorAudioController {
    pub shared: Arc<Mutex<AudioSharedState>>,
}

impl ReactorAudioController {
    pub fn start() -> Self {
        let shared = Arc::new(Mutex::new(AudioSharedState::default()));
        let thread_shared = Arc::clone(&shared);

        std::thread::Builder::new()
            .name("kronos-procedural-synth".to_string())
            .spawn(move || {
                if let Ok((_stream, stream_handle)) = OutputStream::try_default() {
                    if let Ok(sink) = Sink::try_new(&stream_handle) {
                        if let Ok(mut guard) = thread_shared.lock() {
                            guard.audio_device_active = true;
                        }
                        let synth = ProceduralPlantSynth::new(Arc::clone(&thread_shared));
                        sink.append(synth);
                        loop {
                            std::thread::sleep(Duration::from_millis(500));
                        }
                    }
                }
            })
            .ok();

        Self { shared }
    }

    pub fn trigger_click(&self) {
        if let Ok(mut s) = self.shared.lock() {
            s.switch_click_impulse = 1.0;
        }
    }

    pub fn trigger_heavy_clunk(&self) {
        if let Ok(mut s) = self.shared.lock() {
            s.heavy_clunk_impulse = 1.0;
        }
    }
}

/// Бесконечный процедурный генератор звука 44 100 Гц (моно -> микшируется аудиодрайвером во все каналы)
struct ProceduralPlantSynth {
    shared: Arc<Mutex<AudioSharedState>>,
    cached: AudioSharedState,
    sample_idx: u64,
    rng_state: u64,

    // Фазовые аккумуляторы осцилляторов (избегаем щелчков при плавной смене частот!)
    phase_pump: f32,
    phase_turbine: f32,
    phase_turbine_blade: f32,
    phase_grid_hum: f32,
    phase_diesel: f32,
    phase_siren: f32,
    phase_siren_mod: f32,
    phase_warn: f32,

    // Состояние огибающих и фильтров шума
    geiger_env: f32,
    steam_lp_state: f32,
    cavitation_bp_state: f32,
    click_env: f32,
    clunk_env: f32,
    wave_write_pos: usize,
}

impl ProceduralPlantSynth {
    fn new(shared: Arc<Mutex<AudioSharedState>>) -> Self {
        Self {
            shared,
            cached: AudioSharedState::default(),
            sample_idx: 0,
            rng_state: 0x9E37_79B9_7F4A_7C15,
            phase_pump: 0.0,
            phase_turbine: 0.0,
            phase_turbine_blade: 0.0,
            phase_grid_hum: 0.0,
            phase_diesel: 0.0,
            phase_siren: 0.0,
            phase_siren_mod: 0.0,
            phase_warn: 0.0,
            geiger_env: 0.0,
            steam_lp_state: 0.0,
            cavitation_bp_state: 0.0,
            click_env: 0.0,
            clunk_env: 0.0,
            wave_write_pos: 0,
        }
    }

    #[inline]
    fn fast_white_noise(&mut self) -> f32 {
        // Быстрый Xorshift64* генератор псевдослучайного шума [-1.0, 1.0]
        let mut x = self.rng_state;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.rng_state = x;
        let v = x.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 40;
        (v as f32 / 8_388_608.0) - 1.0
    }
}

impl Iterator for ProceduralPlantSynth {
    type Item = f32;

    fn next(&mut self) -> Option<Self::Item> {
        const SR: f32 = 44_100.0;
        const TAU: f32 = std::f32::consts::TAU;

        // Каждые 256 сэмплов (~5.8 мс) синхронизируем параметры с физическим движком
        if (self.sample_idx & 255) == 0 {
            if let Ok(mut guard) = self.shared.try_lock() {
                if guard.switch_click_impulse > 0.01 {
                    self.click_env = guard.switch_click_impulse;
                    guard.switch_click_impulse = 0.0;
                }
                if guard.heavy_clunk_impulse > 0.01 {
                    self.clunk_env = guard.heavy_clunk_impulse;
                    guard.heavy_clunk_impulse = 0.0;
                }
                guard.waveform = self.cached.waveform;
                let prev_wave = self.cached.waveform;
                self.cached = guard.clone();
                self.cached.waveform = prev_wave;
            }
        }
        self.sample_idx = self.sample_idx.wrapping_add(1);

        if !self.cached.enabled || self.cached.master_vol <= 0.001 {
            if (self.sample_idx & 63) == 0 {
                self.cached.waveform[self.wave_write_pos & 127] = 0.0;
                self.wave_write_pos = self.wave_write_pos.wrapping_add(1);
            }
            return Some(0.0);
        }

        let noise = self.fast_white_noise();

        // Пространственные коэффициенты микширования в зависимости от выбранной 3D-камеры!
        let (core_gain, turb_gain, room_gain, ext_gain): (f32, f32, f32, f32) = match self.cached.space {
            AcousticSpace::ControlRoom => (0.28, 0.30, 1.00, 0.35),
            AcousticSpace::InsideReactor => (1.35, 0.18, 0.40, 0.20),
            AcousticSpace::ExteriorPlant => (0.22, 0.95, 0.38, 1.25),
        };

        // 1. Гул главных циркуляционных насосов (ГЦН) + гидравлический поток и кавитационный треск
        let pump_freq = 48.5 + self.cached.pump_flow_frac * 51.5;
        self.phase_pump = (self.phase_pump + TAU * pump_freq / SR).rem_euclid(TAU);
        let pump_hum = (self.phase_pump.sin() * 0.65 + (self.phase_pump * 2.0).sin() * 0.35)
            * self.cached.pump_flow_frac
            * 0.085;

        // Полосовая фильтрация для звука кипения / кавитации ГЦН
        let cav_drive = (self.cached.pump_cavitation * 0.8 + self.cached.core_void * 0.6).min(1.4);
        self.cavitation_bp_state += 0.18 * (noise * cav_drive - self.cavitation_bp_state);
        let cavitation_sound = self.cavitation_bp_state * 0.16 * core_gain;

        // 2. Акустика паровой турбины и синхронного генератора (частота растет с 0 до 3000 об/мин!)
        let rpm_norm = (self.cached.turbine_rpm / 3000.0).clamp(0.0, 1.3);
        let turb_f0 = 25.0 + rpm_norm * 165.0;
        let blade_f = 320.0 + rpm_norm * 980.0;
        self.phase_turbine = (self.phase_turbine + TAU * turb_f0 / SR).rem_euclid(TAU);
        self.phase_turbine_blade = (self.phase_turbine_blade + TAU * blade_f / SR).rem_euclid(TAU);

        let vib_rumble = ((self.cached.turbine_vibration - 2.2).max(0.0) / 10.0).min(1.2);
        let turbine_tone = (self.phase_turbine.sin() * (0.055 + vib_rumble * 0.09)
            + self.phase_turbine_blade.sin() * 0.018 * rpm_norm)
            * rpm_norm.min(1.0)
            * turb_gain;

        // 3. Сетевой трансформатор 100 Гц + электрическая дуга при аварии на ОРУ
        self.phase_grid_hum = (self.phase_grid_hum + TAU * 100.0 / SR).rem_euclid(TAU);
        let grid_hum = if self.cached.grid_connected {
            (self.phase_grid_hum.sin() * 0.025 + (self.phase_grid_hum * 3.0).sin() * 0.008) * ext_gain
        } else {
            0.0
        };
        let arc_buzz = if self.cached.arc_flash_intensity > 0.01 {
            ((self.phase_grid_hum * 1.5).sin().signum() * 0.14 + noise * 0.18)
                * self.cached.arc_flash_intensity.min(1.0)
        } else {
            0.0
        };

        // 4. Резервные дизель-генераторы РДГ (характерный тактовый рокот при запуске)
        let diesel_sig = if self.cached.diesel_running_count > 0 {
            self.phase_diesel = (self.phase_diesel + TAU * 26.5 / SR).rem_euclid(TAU);
            let pulse = (self.phase_diesel.sin().max(0.0)).powi(3);
            pulse * 0.09 * (self.cached.diesel_running_count as f32 * 0.65) * ext_gain
        } else {
            0.0
        };

        // 5. Мощный рев сброса пара под высоким давлением (БРУ-А / ИПУ КД)
        self.steam_lp_state += 0.09 * (noise - self.steam_lp_state);
        let steam_roar = self.steam_lp_state * self.cached.steam_vent_intensity.clamp(0.0, 1.3) * 0.28 * ext_gain.max(0.6);

        // 6. Счетчик Гейгера-Мюллера (пуассоновские щелчки пропорционально радиации и потоку нейтронов)
        let rad_rate_hz = (1.5
            + self.cached.dose_rate_usvh * 3.5
            + self.cached.neutron_flux * if self.cached.space == AcousticSpace::InsideReactor { 55.0 } else { 6.5 })
        .clamp(0.8, 420.0);
        if (noise + 1.0) * 0.5 < (rad_rate_hz / SR) {
            self.geiger_env = 1.0;
        }
        self.geiger_env *= 0.965;
        let geiger_tick = self.geiger_env * (self.phase_turbine_blade * 2.7).sin() * 0.22 * self.cached.geiger_vol;

        // 7. Сирена АЗ-5 / критической аварии и предупредительный зуммер БЩУ
        let mut alarm_sig = 0.0;
        if self.cached.critical_siren {
            self.phase_siren_mod = (self.phase_siren_mod + TAU * 1.65 / SR).rem_euclid(TAU);
            let siren_freq = 640.0 + 280.0 * self.phase_siren_mod.sin();
            self.phase_siren = (self.phase_siren + TAU * siren_freq / SR).rem_euclid(TAU);
            // Мягкая гармоника прямоугольно-синусоидальной сирены БЩУ
            let raw_siren = (self.phase_siren.sin() * 1.8).tanh();
            alarm_sig += raw_siren * 0.16 * room_gain.max(0.55);
        } else if self.cached.warning_buzzer {
            self.phase_warn = (self.phase_warn + TAU * 2.5 / SR).rem_euclid(TAU);
            if self.phase_warn < std::f32::consts::PI * 0.55 {
                let beep_f = 880.0;
                self.phase_siren = (self.phase_siren + TAU * beep_f / SR).rem_euclid(TAU);
                alarm_sig += self.phase_siren.sin() * 0.08 * room_gain.max(0.5);
            }
        }
        alarm_sig *= self.cached.alarm_vol;

        // 8. Тактильные механические щелчки тумблеров и глухой удар контактора / привода СУЗ
        let mut ui_sfx = 0.0;
        if self.click_env > 0.001 {
            ui_sfx += (self.click_env * (self.sample_idx as f32 * 0.42).sin() + noise * 0.3 * self.click_env) * 0.28;
            self.click_env *= 0.986;
        }
        if self.clunk_env > 0.001 {
            ui_sfx += self.clunk_env * (self.sample_idx as f32 * 0.045).sin() * 0.42;
            self.clunk_env *= 0.9965;
        }

        let machinery_mix = (pump_hum * core_gain.max(0.5)
            + cavitation_sound
            + turbine_tone
            + grid_hum
            + arc_buzz
            + diesel_sig
            + steam_roar
            + (self.phase_pump * 4.5).sin() * self.cached.rod_motion_speed.min(1.5) * 0.045)
            * self.cached.machinery_vol;

        let out = ((machinery_mix + geiger_tick + alarm_sig + ui_sfx) * self.cached.master_vol).clamp(-0.92, 0.92);

        if (self.sample_idx & 127) == 0 {
            self.cached.waveform[self.wave_write_pos & 127] = out;
            self.wave_write_pos = self.wave_write_pos.wrapping_add(1);
        }

        Some(out)
    }
}

impl Source for ProceduralPlantSynth {
    fn current_frame_len(&self) -> Option<usize> {
        None
    }

    fn channels(&self) -> u16 {
        1
    }

    fn sample_rate(&self) -> u32 {
        44_100
    }

    fn total_duration(&self) -> Option<Duration> {
        None
    }
}
