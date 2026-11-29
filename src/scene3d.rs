use crate::audio::{AcousticSpace, ReactorAudioController};
use crate::persistence::AppSettings;
use crate::physics::{PlantSimulation, ReactorState, NOMINAL_THERMAL_MW};
use bevy::core_pipeline::bloom::BloomSettings;
use bevy::input::mouse::{MouseMotion, MouseWheel};
use bevy::prelude::*;
use bevy::window::PrimaryWindow;
use bevy_egui::EguiContexts;

/// Три основных 3D-режима просмотра, полностью синхронизированные с физикой и звуком
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum CameraViewMode {
    #[default]
    ControlRoom,
    InsideReactor,
    ExteriorPlant,
}

impl CameraViewMode {
    pub fn label_ru(&self) -> &'static str {
        match self {
            Self::ControlRoom => "1. Пульт БЩУ (3D из-за пультов)",
            Self::InsideReactor => "2. Внутри реактора (3D активная зона)",
            Self::ExteriorPlant => "3. Внешний вид АЭС (3D комплекс)",
        }
    }

    pub fn acoustic_space(&self) -> AcousticSpace {
        match self {
            Self::ControlRoom => AcousticSpace::ControlRoom,
            Self::InsideReactor => AcousticSpace::InsideReactor,
            Self::ExteriorPlant => AcousticSpace::ExteriorPlant,
        }
    }
}

/// Ресурс управления 3D-камерой и выбранными в 3D объектами
#[derive(Resource)]
pub struct CameraRigState {
    pub mode: CameraViewMode,
    pub target_focus: Vec3,
    pub current_focus: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    pub distance: f32,
    pub target_yaw: f32,
    pub target_pitch: f32,
    pub target_distance: f32,
    pub hovered_3d_hint: Option<String>,
    pub selected_assembly_idx: usize,
}

impl Default for CameraRigState {
    fn default() -> Self {
        let mut s = Self {
            mode: CameraViewMode::ControlRoom,
            target_focus: Vec3::new(0.0, 46.15, -1.6),
            current_focus: Vec3::new(0.0, 46.15, -1.6),
            yaw: 0.0,
            pitch: 0.14,
            distance: 3.35,
            target_yaw: 0.0,
            target_pitch: 0.14,
            target_distance: 3.35,
            hovered_3d_hint: None,
            selected_assembly_idx: 18, // Центральная ТВС (q=0, r=0)
        };
        s.apply_preset(CameraViewMode::ControlRoom, true);
        s
    }
}

impl CameraRigState {
    pub fn apply_preset(&mut self, mode: CameraViewMode, snap_immediately: bool) {
        self.mode = mode;
        match mode {
            CameraViewMode::ControlRoom => {
                self.target_focus = Vec3::new(0.0, 46.15, -1.55);
                self.target_yaw = 0.0;
                self.target_pitch = 0.15;
                self.target_distance = 3.35;
            }
            CameraViewMode::InsideReactor => {
                self.target_focus = Vec3::new(0.0, -45.0, 0.0);
                self.target_yaw = 0.42;
                self.target_pitch = 0.26;
                self.target_distance = 11.2;
            }
            CameraViewMode::ExteriorPlant => {
                self.target_focus = Vec3::new(4.0, 6.5, 0.0);
                self.target_yaw = -0.62;
                self.target_pitch = 0.34;
                self.target_distance = 58.0;
            }
        }
        if snap_immediately {
            self.current_focus = self.target_focus;
            self.yaw = self.target_yaw;
            self.pitch = self.target_pitch;
            self.distance = self.target_distance;
        }
    }
}

#[derive(Component)]
pub struct Main3dCamera;

// --- КОМПОНЕНТЫ ИНТЕРАКТИВНОГО 3D ПУЛЬТА БЩУ ---

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConsoleAction3d {
    TogglePump(usize),
    ToggleFeedPump(usize),
    ToggleAutoRod,
    ToggleAutoPressurizer,
    TogglePorv,
    ToggleBruA,
    ToggleEccs,
    ToggleGridBreaker,
    Az5CoverOrPress,
    SelectAssembly(usize),
}

#[derive(Component)]
pub struct Interactive3dTarget {
    pub action: ConsoleAction3d,
    pub hit_radius: f32,
    pub label: String,
}

#[derive(Component)]
pub struct ConsoleToggleVisual {
    pub action: ConsoleAction3d,
    pub is_lever: bool,
}

#[derive(Component)]
pub struct Az5CoverVisual;

#[derive(Component)]
pub struct Az5PlungerVisual;

#[derive(Clone, Copy)]
pub enum GaugeKind3d {
    ThermalPower,
    PrimaryPressure,
    CoreTemp,
    TurbineRpm,
}

#[derive(Component)]
pub struct ConsoleNeedle3d {
    pub kind: GaugeKind3d,
}

#[derive(Component)]
pub struct WallMimicBar3d {
    pub bar_kind: MimicBarKind,
    pub max_height: f32,
    pub base_y: f32,
}

#[derive(Clone, Copy)]
pub enum MimicBarKind {
    RodGroup(usize),
    PressurizerLevel,
    SgLevel,
    PowerOutput,
}

#[derive(Component)]
pub struct ControlRoomCeilingLight;

#[derive(Component)]
pub struct AlarmBeaconRotor {
    pub phase_offset: f32,
}

#[derive(Component)]
pub struct AlarmBeaconLight;

// --- КОМПОНЕНТЫ 3D ВНУТРИ РЕАКТОРА ---

#[derive(Component)]
pub struct CoreAssemblyVisual {
    pub index: usize,
    pub base_pos: Vec3,
}

#[derive(Component)]
pub struct ControlRodClusterVisual {
    pub group: usize,
    pub base_x: f32,
    pub base_z: f32,
}

#[derive(Component)]
pub struct CherenkovVolumeShell {
    pub layer_scale: f32,
}

#[derive(Component)]
pub struct CorePointLight;

#[derive(Component)]
pub struct CoriumPoolVisual;

#[derive(Component)]
pub struct CoolantBubble3d {
    pub lane_x: f32,
    pub lane_z: f32,
    pub y_offset: f32,
    pub speed_mult: f32,
    pub is_eccs_jet: bool,
}

// --- КОМПОНЕНТЫ 3D ВНЕШНЕГО КОМПЛЕКСА АЭС ---

#[derive(Component)]
pub struct ExteriorTurbineRotor;

#[derive(Component)]
pub struct ExteriorLoopPipe {
    pub is_hot_leg: bool,
}

#[derive(Component)]
pub struct CoolingTowerCloud {
    pub tower_center: Vec3,
    pub phase: f32,
    pub radial_jitter: Vec2,
}

#[derive(Component)]
pub struct ReliefSteamPlume {
    pub origin: Vec3,
    pub phase: f32,
    pub is_containment_breach_smoke: bool,
}

#[derive(Component)]
pub struct DieselExhaustPuff {
    pub diesel_idx: usize,
    pub origin: Vec3,
    pub phase: f32,
}

#[derive(Component)]
pub struct SwitchyardArcVisual;

#[derive(Component)]
pub struct ExteriorSunLight;

/// Хелпер для конвертации осевых гексагональных координат (q, r) в 3D координаты внутри зоны
pub fn hex_to_world_xz(q: i32, r: i32, spacing: f32) -> (f32, f32) {
    let qf = q as f32;
    let rf = r as f32;
    let x = spacing * (3.0_f32.sqrt() * qf + (3.0_f32.sqrt() * 0.5) * rf);
    let z = spacing * (1.5 * rf);
    (x, z)
}

/// Инициализация всей 3D-сцены со всеми 3 взаимосвязанными локациями
pub fn setup_3d_world(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    sim: Res<PlantSimulation>,
) {
    // Глобальный мягкий фоновый свет
    commands.insert_resource(AmbientLight {
        color: Color::srgb(0.68, 0.76, 0.88),
        brightness: 160.0,
    });

    // Главная 3D-камера с HDR и физическим свечением Bloom (для эффекта Черенкова, ламп БЩУ и дуг!)
    commands.spawn((
        Camera3dBundle {
            camera: Camera {
                hdr: true,
                clear_color: ClearColorConfig::Custom(Color::srgb(0.035, 0.055, 0.09)),
                ..default()
            },
            projection: Projection::Perspective(PerspectiveProjection {
                fov: 54.0_f32.to_radians(),
                near: 0.1,
                far: 350.0,
                ..default()
            }),
            transform: Transform::from_xyz(0.0, 47.0, 1.8).looking_at(Vec3::new(0.0, 46.15, -1.55), Vec3::Y),
            ..default()
        },
        BloomSettings::NATURAL,
        Main3dCamera,
    ));

    spawn_control_room_3d(&mut commands, &mut meshes, &mut materials);
    spawn_reactor_interior_3d(&mut commands, &mut meshes, &mut materials, &sim);
    spawn_exterior_plant_3d(&mut commands, &mut meshes, &mut materials);
}

// =========================================================================
// ЛОКАЦИЯ 1: БЩУ — БЛОЧНЫЙ ЩИТ УПРАВЛЕНИЯ (ПРОСМОТР ИЗ-ЗА ПУЛЬТОВ 3D)
// =========================================================================
fn spawn_control_room_3d(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
) {
    let y0 = 45.0_f32;

    let floor_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.11, 0.14, 0.18),
        perceptual_roughness: 0.45,
        metallic: 0.2,
        ..default()
    });
    let wall_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.16, 0.20, 0.25),
        perceptual_roughness: 0.75,
        ..default()
    });
    let console_body_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.14, 0.18, 0.22),
        metallic: 0.65,
        perceptual_roughness: 0.35,
        ..default()
    });
    let console_top_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.09, 0.13, 0.16),
        metallic: 0.45,
        perceptual_roughness: 0.3,
        ..default()
    });
    let trim_teal_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.08, 0.45, 0.52),
        emissive: LinearRgba::new(0.02, 0.28, 0.35, 1.0),
        ..default()
    });

    // Пол, потолок и стены зала БЩУ
    commands.spawn(PbrBundle {
        mesh: meshes.add(Cuboid::new(16.0, 0.2, 12.0)),
        material: floor_mat,
        transform: Transform::from_xyz(0.0, y0 - 0.1, -1.0),
        ..default()
    });
    commands.spawn(PbrBundle {
        mesh: meshes.add(Cuboid::new(16.0, 0.2, 12.0)),
        material: wall_mat.clone(),
        transform: Transform::from_xyz(0.0, y0 + 4.6, -1.0),
        ..default()
    });
    // Передняя стена с главной мнемосхемой
    commands.spawn(PbrBundle {
        mesh: meshes.add(Cuboid::new(16.0, 4.8, 0.25)),
        material: wall_mat.clone(),
        transform: Transform::from_xyz(0.0, y0 + 2.3, -5.8),
        ..default()
    });
    // Боковые и задняя стены
    commands.spawn(PbrBundle {
        mesh: meshes.add(Cuboid::new(0.25, 4.8, 12.0)),
        material: wall_mat.clone(),
        transform: Transform::from_xyz(-7.9, y0 + 2.3, -1.0),
        ..default()
    });
    commands.spawn(PbrBundle {
        mesh: meshes.add(Cuboid::new(0.25, 4.8, 12.0)),
        material: wall_mat.clone(),
        transform: Transform::from_xyz(7.9, y0 + 2.3, -1.0),
        ..default()
    });
    commands.spawn(PbrBundle {
        mesh: meshes.add(Cuboid::new(16.0, 4.8, 0.25)),
        material: wall_mat,
        transform: Transform::from_xyz(0.0, y0 + 2.3, 4.9),
        ..default()
    });

    // Панорамное бронестекло на правой стене с индустриальной подсветкой реакторного зала
    let glass_mat = materials.add(StandardMaterial {
        base_color: Color::srgba(0.12, 0.42, 0.65, 0.42),
        emissive: LinearRgba::new(0.04, 0.22, 0.45, 1.0),
        alpha_mode: AlphaMode::Blend,
        perceptual_roughness: 0.1,
        ..default()
    });
    commands.spawn(PbrBundle {
        mesh: meshes.add(Cuboid::new(0.08, 2.2, 5.5)),
        material: glass_mat,
        transform: Transform::from_xyz(7.72, y0 + 2.3, -1.2),
        ..default()
    });

    // Потолочные светильники БЩУ (меняют цвет при обесточивании!)
    for lx in [-3.4_f32, 3.4] {
        commands.spawn((
            PointLightBundle {
                point_light: PointLight {
                    color: Color::srgb(0.92, 0.96, 1.0),
                    intensity: 145_000.0,
                    range: 18.0,
                    shadows_enabled: true,
                    ..default()
                },
                transform: Transform::from_xyz(lx, y0 + 4.15, -1.2),
                ..default()
            },
            ControlRoomCeilingLight,
        ));
    }

    // Два вращающихся аварийных красных маяка на колоннах БЩУ!
    let beacon_dome_mat = materials.add(StandardMaterial {
        base_color: Color::srgba(0.95, 0.1, 0.1, 0.75),
        emissive: LinearRgba::new(2.5, 0.05, 0.02, 1.0),
        alpha_mode: AlphaMode::Blend,
        ..default()
    });
    for (i, bx) in [-5.4_f32, 5.4].into_iter().enumerate() {
        commands.spawn((
            PbrBundle {
                mesh: meshes.add(Cylinder::new(0.16, 0.28)),
                material: beacon_dome_mat.clone(),
                transform: Transform::from_xyz(bx, y0 + 3.85, -5.3),
                ..default()
            },
            AlarmBeaconRotor {
                phase_offset: i as f32 * 1.57,
            },
        ));
        commands.spawn((
            PointLightBundle {
                point_light: PointLight {
                    color: Color::srgb(1.0, 0.12, 0.08),
                    intensity: 0.0,
                    range: 14.0,
                    shadows_enabled: false,
                    ..default()
                },
                transform: Transform::from_xyz(bx, y0 + 3.7, -5.0),
                ..default()
            },
            AlarmBeaconLight,
        ));
    }

    // --- ТРЁХСЕКЦИОННЫЙ ОПЕРАТОРСКИЙ ПУЛЬТ СИУР ---
    let sections = [
        // (x, z, yaw_deg, width)
        (0.0_f32, -1.85_f32, 0.0_f32, 3.1_f32),
        (-2.65_f32, -1.35_f32, 24.0_f32, 2.35_f32),
        (2.65_f32, -1.35_f32, -24.0_f32, 2.35_f32),
    ];
    for (sx, sz, yaw_deg, w) in sections {
        let rot = Quat::from_rotation_y(yaw_deg.to_radians());
        // Тумба пульта
        commands.spawn(PbrBundle {
            mesh: meshes.add(Cuboid::new(w, 0.88, 1.05)),
            material: console_body_mat.clone(),
            transform: Transform::from_xyz(sx, y0 + 0.44, sz).with_rotation(rot),
            ..default()
        });
        // Наклонная приборная столешница
        commands.spawn(PbrBundle {
            mesh: meshes.add(Cuboid::new(w + 0.06, 0.10, 0.92)),
            material: console_top_mat.clone(),
            transform: Transform::from_xyz(sx, y0 + 0.92, sz + 0.06)
                .with_rotation(rot * Quat::from_rotation_x(0.22)),
            ..default()
        });
        // Верхний козырек со стрелочными приборами
        commands.spawn(PbrBundle {
            mesh: meshes.add(Cuboid::new(w + 0.04, 0.46, 0.28)),
            material: console_body_mat.clone(),
            transform: Transform::from_xyz(sx, y0 + 1.18, sz - 0.34)
                .with_rotation(rot * Quat::from_rotation_x(-0.14)),
            ..default()
        });
        // Светящийся кант безопасности
        commands.spawn(PbrBundle {
            mesh: meshes.add(Cuboid::new(w + 0.08, 0.03, 0.04)),
            material: trim_teal_mat.clone(),
            transform: Transform::from_xyz(sx, y0 + 0.86, sz + 0.52).with_rotation(rot),
            ..default()
        });
    }

    // Кресло оператора позади/сбоку для атмосферы масштаба
    let chair_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.15, 0.16, 0.20),
        perceptual_roughness: 0.6,
        ..default()
    });
    commands.spawn(PbrBundle {
        mesh: meshes.add(Cuboid::new(0.68, 0.10, 0.65)),
        material: chair_mat.clone(),
        transform: Transform::from_xyz(-1.35, y0 + 0.52, 0.35),
        ..default()
    });
    commands.spawn(PbrBundle {
        mesh: meshes.add(Cuboid::new(0.64, 0.78, 0.10)),
        material: chair_mat,
        transform: Transform::from_xyz(-1.35, y0 + 0.92, 0.65),
        ..default()
    });

    // --- 4 ФИЗИЧЕСКИХ 3D СТРЕЛОЧНЫХ МАНОМЕТРА / ПРИБОРА НА КОЗЫРЬКЕ ПУЛЬТА ---
    let dial_face_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.05, 0.08, 0.11),
        emissive: LinearRgba::new(0.03, 0.12, 0.18, 1.0),
        ..default()
    });
    let needle_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(1.0, 0.38, 0.12),
        emissive: LinearRgba::new(2.2, 0.55, 0.08, 1.0),
        ..default()
    });
    let gauges = [
        (-1.05_f32, GaugeKind3d::ThermalPower),
        (-0.35_f32, GaugeKind3d::PrimaryPressure),
        (0.35_f32, GaugeKind3d::CoreTemp),
        (1.05_f32, GaugeKind3d::TurbineRpm),
    ];
    for (gx, kind) in gauges {
        commands.spawn(PbrBundle {
            mesh: meshes.add(Cylinder::new(0.16, 0.04)),
            material: dial_face_mat.clone(),
            transform: Transform::from_xyz(gx, y0 + 1.20, -2.06)
                .with_rotation(Quat::from_rotation_x(std::f32::consts::FRAC_PI_2 - 0.14)),
            ..default()
        });
        commands.spawn((
            PbrBundle {
                mesh: meshes.add(Cuboid::new(0.018, 0.13, 0.018)),
                material: needle_mat.clone(),
                transform: Transform::from_xyz(gx, y0 + 1.20, -2.03),
                ..default()
            },
            ConsoleNeedle3d { kind },
        ));
    }

    // --- ЗНАМЕНИТАЯ 3D-КНОПКА АВАРИЙНОЙ ЗАЩИТЫ АЗ-5 С ОТКИДНОЙ КРЫШКОЙ! ---
    let az5_pos = Vec3::new(0.0, y0 + 0.99, -1.62);
    let hazard_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.92, 0.72, 0.08),
        metallic: 0.3,
        perceptual_roughness: 0.4,
        ..default()
    });
    let az5_red_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.95, 0.08, 0.08),
        emissive: LinearRgba::new(1.8, 0.06, 0.04, 1.0),
        ..default()
    });
    let cover_glass_mat = materials.add(StandardMaterial {
        base_color: Color::srgba(0.95, 0.85, 0.25, 0.34),
        alpha_mode: AlphaMode::Blend,
        perceptual_roughness: 0.08,
        ..default()
    });
    commands.spawn((
        PbrBundle {
            mesh: meshes.add(Cuboid::new(0.28, 0.05, 0.28)),
            material: hazard_mat,
            transform: Transform::from_translation(az5_pos),
            ..default()
        },
        Interactive3dTarget {
            action: ConsoleAction3d::Az5CoverOrPress,
            hit_radius: 0.19,
            label: "Кнопка АЗ-5 (1-й клик: крышка, 2-й клик: СБРОС АЗ-5!)".to_string(),
        },
    ));
    commands.spawn((
        PbrBundle {
            mesh: meshes.add(Cylinder::new(0.085, 0.07)),
            material: az5_red_mat,
            transform: Transform::from_translation(az5_pos + Vec3::new(0.0, 0.055, 0.0)),
            ..default()
        },
        Az5PlungerVisual,
    ));
    commands.spawn((
        PbrBundle {
            mesh: meshes.add(Cuboid::new(0.24, 0.09, 0.24)),
            material: cover_glass_mat,
            transform: Transform::from_translation(az5_pos + Vec3::new(0.0, 0.075, -0.02)),
            ..default()
        },
        Az5CoverVisual,
    ));

    // --- 12 ИНТЕРАКТИВНЫХ 3D-ТУМБЛЕРОВ И СВЕТОДИОДОВ НА ПУЛЬТЕ БЩУ ---
    let controls_layout: &[(Vec3, ConsoleAction3d, &str)] = &[
        // Левая секция и левый край центра: ГЦН 1..4 и САОЗ, АРМ
        (Vec3::new(-1.25, y0 + 0.99, -1.72), ConsoleAction3d::TogglePump(0), "Тумблер ГЦН-1 (Петля 1)"),
        (Vec3::new(-0.98, y0 + 0.99, -1.72), ConsoleAction3d::TogglePump(1), "Тумблер ГЦН-2 (Петля 2)"),
        (Vec3::new(-0.71, y0 + 0.99, -1.72), ConsoleAction3d::TogglePump(2), "Тумблер ГЦН-3 (Петля 3)"),
        (Vec3::new(-0.44, y0 + 0.99, -1.72), ConsoleAction3d::TogglePump(3), "Тумблер ГЦН-4 (Петля 4)"),
        (Vec3::new(-0.98, y0 + 0.95, -1.46), ConsoleAction3d::ToggleAutoRod, "Авторегулятор мощности АРМ"),
        (Vec3::new(-0.56, y0 + 0.95, -1.46), ConsoleAction3d::ToggleEccs, "Насосы САОЗ высокого давления"),
        // Правая сторона центра: КД, ИПУ КД, ПЭН-1/2, БРУ-А, ГВГ 500 кВ
        (Vec3::new(0.44, y0 + 0.99, -1.72), ConsoleAction3d::ToggleFeedPump(0), "Питательный насос ПЭН-1"),
        (Vec3::new(0.71, y0 + 0.99, -1.72), ConsoleAction3d::ToggleFeedPump(1), "Питательный насос ПЭН-2"),
        (Vec3::new(0.98, y0 + 0.99, -1.72), ConsoleAction3d::ToggleBruA, "Клапан сброса пара в атмосферу БРУ-А"),
        (Vec3::new(1.25, y0 + 0.99, -1.72), ConsoleAction3d::ToggleGridBreaker, "Главный выключатель сети ГВГ 500 кВ"),
        (Vec3::new(0.56, y0 + 0.95, -1.46), ConsoleAction3d::ToggleAutoPressurizer, "Авторегулятор давления КД"),
        (Vec3::new(0.98, y0 + 0.95, -1.46), ConsoleAction3d::TogglePorv, "Импульсный клапан ИПУ КД (PORV)"),
    ];

    let bezel_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.24, 0.28, 0.34),
        metallic: 0.8,
        perceptual_roughness: 0.25,
        ..default()
    });

    for (pos, action, label) in controls_layout {
        // Основание тумблера + интерактивная зона клика мышью в 3D!
        commands.spawn((
            PbrBundle {
                mesh: meshes.add(Cylinder::new(0.055, 0.025)),
                material: bezel_mat.clone(),
                transform: Transform::from_translation(*pos),
                ..default()
            },
            Interactive3dTarget {
                action: *action,
                hit_radius: 0.11,
                label: (*label).to_string(),
            },
        ));
        // Подвижный рычажок 3D-тумблера
        let lever_mat = materials.add(StandardMaterial {
            base_color: Color::srgb(0.78, 0.84, 0.90),
            metallic: 0.9,
            perceptual_roughness: 0.2,
            ..default()
        });
        commands.spawn((
            PbrBundle {
                mesh: meshes.add(Cylinder::new(0.016, 0.095)),
                material: lever_mat,
                transform: Transform::from_translation(*pos + Vec3::new(0.0, 0.045, 0.0)),
                ..default()
            },
            ConsoleToggleVisual {
                action: *action,
                is_lever: true,
            },
        ));
        // Светящийся 3D светодиод состояния над каждым тумблером
        let led_mat = materials.add(StandardMaterial {
            base_color: Color::srgb(0.1, 0.9, 0.35),
            emissive: LinearRgba::new(0.1, 2.2, 0.45, 1.0),
            ..default()
        });
        commands.spawn((
            PbrBundle {
                mesh: meshes.add(Sphere::new(0.024)),
                material: led_mat,
                transform: Transform::from_translation(*pos + Vec3::new(0.0, 0.022, -0.075)),
                ..default()
            },
            ConsoleToggleVisual {
                action: *action,
                is_lever: false,
            },
        ));
    }

    // --- НАСТЕННАЯ 3D-МНЕМОСХЕМА ЭНЕРГОБЛОКА НА ПЕРЕДНЕЙ СТЕНЕ БЩУ ---
    let board_bg_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.05, 0.08, 0.12),
        perceptual_roughness: 0.4,
        ..default()
    });
    commands.spawn(PbrBundle {
        mesh: meshes.add(Cuboid::new(8.6, 2.5, 0.08)),
        material: board_bg_mat,
        transform: Transform::from_xyz(0.0, y0 + 2.55, -5.62),
        ..default()
    });

    // Светящиеся 3D-столбики положения 4 групп стержней СУЗ + КД + ПГ + Мощность на стене!
    let bar_specs = [
        (-3.2_f32, MimicBarKind::RodGroup(0)),
        (-2.65_f32, MimicBarKind::RodGroup(1)),
        (-2.10_f32, MimicBarKind::RodGroup(2)),
        (-1.55_f32, MimicBarKind::RodGroup(3)),
        (-0.35_f32, MimicBarKind::PressurizerLevel),
        (1.15_f32, MimicBarKind::SgLevel),
        (2.65_f32, MimicBarKind::PowerOutput),
    ];
    for (bx, kind) in bar_specs {
        let bar_mat = materials.add(StandardMaterial {
            base_color: Color::srgb(0.15, 0.85, 0.95),
            emissive: LinearRgba::new(0.1, 1.6, 2.4, 1.0),
            ..default()
        });
        commands.spawn((
            PbrBundle {
                mesh: meshes.add(Cuboid::new(0.28, 1.0, 0.06)),
                material: bar_mat,
                transform: Transform::from_xyz(bx, y0 + 2.45, -5.54),
                ..default()
            },
            WallMimicBar3d {
                bar_kind: kind,
                max_height: 1.65,
                base_y: y0 + 1.68,
            },
        ));
    }
}

// =========================================================================
// ЛОКАЦИЯ 2: ВНУТРИ РЕАКТОРА 3D (РАЗРЕЗ КОРПУСА ВВЭР-1200 И АКТИВНАЯ ЗОНА)
// =========================================================================
fn spawn_reactor_interior_3d(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    sim: &PlantSimulation,
) {
    let cy = -45.0_f32;

    let steel_vessel_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.28, 0.32, 0.38),
        metallic: 0.88,
        perceptual_roughness: 0.28,
        ..default()
    });
    let dark_cavity_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.07, 0.09, 0.13),
        perceptual_roughness: 0.85,
        ..default()
    });

    // Бетонная шахта реактора вокруг корпуса
    commands.spawn(PbrBundle {
        mesh: meshes.add(Cylinder::new(8.5, 0.5)),
        material: dark_cavity_mat,
        transform: Transform::from_xyz(0.0, cy - 5.2, 0.0),
        ..default()
    });

    // Задняя полусфера/полуцилиндр разрезанного корпуса ВВЭР (собран из дуги стальных сегментов, чтобы передняя часть была открыта для обзора 3D!)
    for i in 0..9 {
        let angle = std::f32::consts::PI * 0.72 + (i as f32 / 8.0) * std::f32::consts::PI * 0.96;
        let r = 4.15_f32;
        let sx = angle.cos() * r;
        let sz = angle.sin() * r;
        commands.spawn(PbrBundle {
            mesh: meshes.add(Cuboid::new(1.65, 9.2, 0.42)),
            material: steel_vessel_mat.clone(),
            transform: Transform::from_xyz(sx, cy + 0.4, sz)
                .with_rotation(Quat::from_rotation_y(-angle + std::f32::consts::FRAC_PI_2)),
            ..default()
        });
    }

    // Нижнее днище корпуса ВВЭР и верхний блок крышки с приводами ШЭМ
    commands.spawn(PbrBundle {
        mesh: meshes.add(Cylinder::new(4.35, 0.55)),
        material: steel_vessel_mat.clone(),
        transform: Transform::from_xyz(0.0, cy - 4.25, 0.0),
        ..default()
    });
    commands.spawn(PbrBundle {
        mesh: meshes.add(Cylinder::new(4.45, 0.65)),
        material: steel_vessel_mat.clone(),
        transform: Transform::from_xyz(0.0, cy + 5.15, 0.0),
        ..default()
    });

    // Расплав кориума на нижнем днище корпуса (невидим при норме, разрастается и раскаляется при плавлении зоны!)
    let corium_mat = materials.add(StandardMaterial {
        base_color: Color::srgba(1.0, 0.35, 0.05, 0.95),
        emissive: LinearRgba::new(8.0, 1.8, 0.15, 1.0),
        ..default()
    });
    commands.spawn((
        PbrBundle {
            mesh: meshes.add(Sphere::new(2.4)),
            material: corium_mat,
            transform: Transform::from_xyz(0.0, cy - 3.9, 0.0).with_scale(Vec3::ZERO),
            ..default()
        },
        CoriumPoolVisual,
    ));

    // Патрубки главного циркуляционного контура на корпусе ВВЭР
    for side in [-1.0_f32, 1.0] {
        commands.spawn(PbrBundle {
            mesh: meshes.add(Cylinder::new(0.52, 2.6)),
            material: steel_vessel_mat.clone(),
            transform: Transform::from_xyz(side * 4.8, cy + 2.9, -1.2)
                .with_rotation(Quat::from_rotation_z(std::f32::consts::FRAC_PI_2)),
            ..default()
        });
    }

    // --- 37 ГЕКСАГОНАЛЬНЫХ ТЕПЛОВЫДЕЛЯЮЩИХ СБОРОК (ТВС) ---
    let hex_spacing = 0.50_f32;
    let assembly_mesh = meshes.add(Cylinder::new(0.36, 4.4));
    let rod_mesh = meshes.add(Cylinder::new(0.13, 4.35));

    for asm in &sim.assemblies {
        let (ax, az) = hex_to_world_xz(asm.q, asm.r, hex_spacing);
        let base_pos = Vec3::new(ax, cy - 1.1, az);
        let asm_mat = materials.add(StandardMaterial {
            base_color: Color::srgb(0.20, 0.36, 0.58),
            emissive: LinearRgba::new(0.08, 0.65, 2.2, 1.0),
            metallic: 0.65,
            perceptual_roughness: 0.32,
            ..default()
        });

        commands.spawn((
            PbrBundle {
                mesh: assembly_mesh.clone(),
                material: asm_mat,
                transform: Transform::from_translation(base_pos),
                ..default()
            },
            CoreAssemblyVisual {
                index: asm.index,
                base_pos,
            },
            Interactive3dTarget {
                action: ConsoleAction3d::SelectAssembly(asm.index),
                hit_radius: 0.42,
                label: format!(
                    "ТВС #{} (q={}, r={}) — клик для инспекции твэлов",
                    asm.index + 1,
                    asm.q,
                    asm.r
                ),
            },
        ));

        // Если в этой ячейке установлена группа стержней СУЗ — создаем 3D поглощающую сборку ПЭЛ + штангу ШЭМ!
        if let Some(group) = asm.rod_group {
            let rod_mat = materials.add(StandardMaterial {
                base_color: Color::srgb(0.18, 0.20, 0.24),
                metallic: 0.92,
                perceptual_roughness: 0.22,
                ..default()
            });
            commands.spawn((
                PbrBundle {
                    mesh: rod_mesh.clone(),
                    material: rod_mat,
                    transform: Transform::from_xyz(ax, cy + 2.8, az),
                    ..default()
                },
                ControlRodClusterVisual {
                    group,
                    base_x: ax,
                    base_z: az,
                },
            ));
            // Чехол привода ШЭМ над крышкой реактора
            commands.spawn(PbrBundle {
                mesh: meshes.add(Cylinder::new(0.11, 2.4)),
                material: steel_vessel_mat.clone(),
                transform: Transform::from_xyz(ax, cy + 6.4, az),
                ..default()
            });
        }
    }

    // --- ОБЪЕМНОЕ СВЕЧЕНИЕ ВАВИЛОВА-ЧЕРЕНКОВА (ВЛОЖЕННЫЕ ПОЛУПРОЗРАЧНЫЕ ОБОЛОЧКИ + POINT LIGHT) ---
    for scale in [1.0_f32, 1.18] {
        let cherenkov_mat = materials.add(StandardMaterial {
            base_color: Color::srgba(0.06, 0.55, 1.0, 0.16),
            emissive: LinearRgba::new(0.12, 1.45, 5.2, 1.0),
            alpha_mode: AlphaMode::Add,
            unlit: true,
            ..default()
        });
        commands.spawn((
            PbrBundle {
                mesh: meshes.add(Cylinder::new(3.25 * scale, 5.4)),
                material: cherenkov_mat,
                transform: Transform::from_xyz(0.0, cy - 0.8, 0.0),
                ..default()
            },
            CherenkovVolumeShell { layer_scale: scale },
        ));
    }

    // Мощный динамический источник света активной зоны
    commands.spawn((
        PointLightBundle {
            point_light: PointLight {
                color: Color::srgb(0.18, 0.68, 1.0),
                intensity: 650_000.0,
                range: 24.0,
                shadows_enabled: false,
                ..default()
            },
            transform: Transform::from_xyz(0.0, cy + 0.5, 1.8),
            ..default()
        },
        CorePointLight,
    ));
    // Подсветка снаружи разреза, чтобы стальной корпус читался рельефно даже на 0% мощности!
    commands.spawn(PointLightBundle {
        point_light: PointLight {
            color: Color::srgb(0.75, 0.84, 0.96),
            intensity: 190_000.0,
            range: 28.0,
            shadows_enabled: false,
            ..default()
        },
        transform: Transform::from_xyz(5.5, cy + 4.0, 7.5),
        ..default()
    });

    // --- 84 ЧАСТИЦЫ ПОТОКА ТЕПЛОНОСИТЕЛЯ, ПУЗЫРЬКОВ КИПЕНИЯ И СТРУЙ САОЗ ---
    let bubble_mesh = meshes.add(Sphere::new(0.075));
    for i in 0..84 {
        let angle = (i as f32) * 2.39996; // золотой угол Фибоначчи для равномерного заполнения зоны
        let rad = ((i % 70) as f32 / 70.0).sqrt() * 2.95;
        let is_eccs = i >= 70;
        let bubble_mat = materials.add(StandardMaterial {
            base_color: Color::srgba(0.45, 0.85, 1.0, 0.45),
            emissive: LinearRgba::new(0.2, 1.1, 2.2, 1.0),
            alpha_mode: AlphaMode::Blend,
            ..default()
        });
        commands.spawn((
            PbrBundle {
                mesh: bubble_mesh.clone(),
                material: bubble_mat,
                transform: Transform::from_xyz(angle.cos() * rad, cy - 3.2, angle.sin() * rad),
                ..default()
            },
            CoolantBubble3d {
                lane_x: angle.cos() * rad,
                lane_z: angle.sin() * rad,
                y_offset: (i as f32 / 84.0) * 7.5,
                speed_mult: 0.75 + (i % 7) as f32 * 0.08,
                is_eccs_jet: is_eccs,
            },
        ));
    }
}

// =========================================================================
// ЛОКАЦИЯ 3: ВНЕШНИЙ КОМПЛЕКС АЭС 3D (ГЕРМООБОЛОЧКА, МАШЗАЛ, ГРАДИРНИ, ОРУ)
// =========================================================================
fn spawn_exterior_plant_3d(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
) {
    // Солнечный направленный свет промплощадки АЭС
    commands.spawn((
        DirectionalLightBundle {
            directional_light: DirectionalLight {
                color: Color::srgb(1.0, 0.96, 0.90),
                illuminance: 11_500.0,
                shadows_enabled: true,
                ..default()
            },
            transform: Transform::from_xyz(35.0, 52.0, 28.0).looking_at(Vec3::ZERO, Vec3::Y),
            ..default()
        },
        ExteriorSunLight,
    ));

    let ground_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.13, 0.17, 0.15),
        perceptual_roughness: 0.92,
        ..default()
    });
    let concrete_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.52, 0.55, 0.58),
        perceptual_roughness: 0.82,
        ..default()
    });
    let steel_blue_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.18, 0.28, 0.40),
        metallic: 0.6,
        perceptual_roughness: 0.4,
        ..default()
    });
    let hall_glass_mat = materials.add(StandardMaterial {
        base_color: Color::srgba(0.16, 0.35, 0.52, 0.28),
        alpha_mode: AlphaMode::Blend,
        perceptual_roughness: 0.12,
        ..default()
    });

    // Промплощадка АЭС и асфальтовый периметр
    commands.spawn(PbrBundle {
        mesh: meshes.add(Cuboid::new(150.0, 0.5, 130.0)),
        material: ground_mat,
        transform: Transform::from_xyz(0.0, -0.25, 0.0),
        ..default()
    });

    // 1. ЗДАНИЕ РЕАКТОРА — ГЕРМООБОЛОЧКА (КОНТАЙНМЕНТ ВВЭР-1200) в (-12, 0, 0)
    commands.spawn(PbrBundle {
        mesh: meshes.add(Cuboid::new(18.5, 5.0, 18.5)),
        material: steel_blue_mat.clone(),
        transform: Transform::from_xyz(-12.0, 2.5, 0.0),
        ..default()
    });
    commands.spawn(PbrBundle {
        mesh: meshes.add(Cylinder::new(7.8, 17.0)),
        material: concrete_mat.clone(),
        transform: Transform::from_xyz(-12.0, 11.5, 0.0),
        ..default()
    });
    commands.spawn(PbrBundle {
        mesh: meshes.add(Sphere::new(7.8)),
        material: concrete_mat.clone(),
        transform: Transform::from_xyz(-12.0, 20.0, 0.0),
        ..default()
    });
    // Пассивная система отвода тепла СПОТ (кольцевой дефлектор наверху купола ВВЭР-1200!)
    commands.spawn(PbrBundle {
        mesh: meshes.add(Torus::new(3.4, 4.1)),
        material: steel_blue_mat.clone(),
        transform: Transform::from_xyz(-12.0, 26.8, 0.0),
        ..default()
    });

    // 2. МАШИННЫЙ ЗАЛ (полупрозрачный остекленный фасад, чтобы снаружи было видно вращение 3D-турбины и парогенераторы!)
    commands.spawn(PbrBundle {
        mesh: meshes.add(Cuboid::new(22.0, 0.6, 15.0)),
        material: concrete_mat.clone(),
        transform: Transform::from_xyz(8.5, 0.3, 0.0),
        ..default()
    });
    commands.spawn(PbrBundle {
        mesh: meshes.add(Cuboid::new(22.0, 10.5, 15.0)),
        material: hall_glass_mat,
        transform: Transform::from_xyz(8.5, 5.8, 0.0),
        ..default()
    });

    // Вращающийся 3D-валопровод паровой турбины К-1200 + генератора внутри машзала!
    let rotor_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.75, 0.80, 0.88),
        emissive: LinearRgba::new(0.05, 0.18, 0.30, 1.0),
        metallic: 0.92,
        perceptual_roughness: 0.18,
        ..default()
    });
    commands
        .spawn((
            SpatialBundle {
                transform: Transform::from_xyz(9.5, 3.6, 0.0),
                ..default()
            },
            ExteriorTurbineRotor,
        ))
        .with_children(|parent| {
            // Главный вал
            parent.spawn(PbrBundle {
                mesh: meshes.add(Cylinder::new(0.45, 15.5)),
                material: rotor_mat.clone(),
                transform: Transform::from_rotation(Quat::from_rotation_z(std::f32::consts::FRAC_PI_2)),
                ..default()
            });
            // Диски ступеней ЦВД и 3 ЦНД с лопатками (крестообразные ребра, чтобы вращение отчетливо читалось глазом!)
            for (dx, r_stage) in [(-5.0_f32, 1.45_f32), (-2.2, 2.05), (0.5, 2.25), (3.2, 2.25)] {
                parent.spawn(PbrBundle {
                    mesh: meshes.add(Cylinder::new(r_stage, 1.35)),
                    material: rotor_mat.clone(),
                    transform: Transform::from_xyz(dx, 0.0, 0.0)
                        .with_rotation(Quat::from_rotation_z(std::f32::consts::FRAC_PI_2)),
                    ..default()
                });
                parent.spawn(PbrBundle {
                    mesh: meshes.add(Cuboid::new(1.4, r_stage * 2.25, 0.28)),
                    material: rotor_mat.clone(),
                    transform: Transform::from_xyz(dx, 0.0, 0.0),
                    ..default()
                });
            }
            // Ротор синхронного генератора ТВВ-1200
            parent.spawn(PbrBundle {
                mesh: meshes.add(Cylinder::new(1.55, 3.4)),
                material: materials.add(StandardMaterial {
                    base_color: Color::srgb(0.88, 0.52, 0.14),
                    metallic: 0.7,
                    perceptual_roughness: 0.3,
                    ..default()
                }),
                transform: Transform::from_xyz(6.3, 0.0, 0.0)
                    .with_rotation(Quat::from_rotation_z(std::f32::consts::FRAC_PI_2)),
                ..default()
            });
        });

    // Главные паропроводы между гермооболочкой и турбинным залом (светятся по температуре!)
    for (pz, is_hot) in [(-2.6_f32, true), (2.6_f32, false)] {
        let pipe_mat = materials.add(StandardMaterial {
            base_color: Color::srgb(0.75, 0.32, 0.18),
            emissive: LinearRgba::new(0.35, 0.08, 0.02, 1.0),
            metallic: 0.75,
            ..default()
        });
        commands.spawn((
            PbrBundle {
                mesh: meshes.add(Cylinder::new(0.48, 9.0)),
                material: pipe_mat,
                transform: Transform::from_xyz(-1.8, 5.2, pz)
                    .with_rotation(Quat::from_rotation_z(std::f32::consts::FRAC_PI_2)),
                ..default()
            },
            ExteriorLoopPipe { is_hot_leg: is_hot },
        ));
    }

    // 3. ДВЕ ГИПЕРБОЛИЧЕСКИЕ ГРАДИРНИ (в (30, 0, -15) и (30, 0, 15))
    for tz in [-15.5_f32, 15.5_f32] {
        let center = Vec3::new(30.0, 0.0, tz);
        // Строим гиперболоид вращения из 6 плавных колец!
        let profile = [
            (2.2_f32, 8.8_f32, 4.4_f32),
            (6.4, 7.6, 4.4),
            (10.6, 6.6, 4.4),
            (14.8, 5.9, 4.4),
            (19.0, 5.6, 4.4),
            (23.0, 6.1, 3.8),
        ];
        for (hy, rad, h_seg) in profile {
            commands.spawn(PbrBundle {
                mesh: meshes.add(Cylinder::new(rad, h_seg)),
                material: concrete_mat.clone(),
                transform: Transform::from_xyz(center.x, hy, center.z),
                ..default()
            });
        }

        // Динамические клубы водяного пара над каждой градирней (14 объемных облаков на башню)
        for k in 0..14 {
            let cloud_mat = materials.add(StandardMaterial {
                base_color: Color::srgba(0.92, 0.95, 1.0, 0.38),
                alpha_mode: AlphaMode::Blend,
                perceptual_roughness: 1.0,
                ..default()
            });
            let ang = (k as f32) * 1.9;
            commands.spawn((
                PbrBundle {
                    mesh: meshes.add(Sphere::new(3.2)),
                    material: cloud_mat,
                    transform: Transform::from_xyz(center.x, 26.0, center.z),
                    ..default()
                },
                CoolingTowerCloud {
                    tower_center: Vec3::new(center.x, 24.8, center.z),
                    phase: k as f32 / 14.0,
                    radial_jitter: Vec2::new(ang.cos() * 1.6, ang.sin() * 1.6),
                },
            ));
        }
    }

    // Струи аварийного сброса пара БРУ-А / предохранительных клапанов на крыше реакторного отделения
    for k in 0..16 {
        let is_smoke = k >= 10;
        let plume_mat = materials.add(StandardMaterial {
            base_color: if is_smoke {
                Color::srgba(0.18, 0.14, 0.12, 0.65)
            } else {
                Color::srgba(0.95, 0.98, 1.0, 0.55)
            },
            emissive: if is_smoke {
                LinearRgba::new(1.4, 0.25, 0.04, 1.0)
            } else {
                LinearRgba::BLACK
            },
            alpha_mode: AlphaMode::Blend,
            ..default()
        });
        commands.spawn((
            PbrBundle {
                mesh: meshes.add(Sphere::new(1.5)),
                material: plume_mat,
                transform: Transform::from_xyz(-3.5, 11.5, -5.0).with_scale(Vec3::ZERO),
                ..default()
            },
            ReliefSteamPlume {
                origin: if is_smoke {
                    Vec3::new(-12.0, 24.0, 0.0)
                } else {
                    Vec3::new(-2.8, 11.2, -5.2)
                },
                phase: (k % 10) as f32 / 10.0,
                is_containment_breach_smoke: is_smoke,
            },
        ));
    }

    // 4. РЕЗЕРВНАЯ ДИЗЕЛЬ-ГЕНЕРАТОРНАЯ СТАНЦИЯ (РДЭС) в (-28, 0, -18)
    commands.spawn(PbrBundle {
        mesh: meshes.add(Cuboid::new(9.5, 4.8, 7.0)),
        material: steel_blue_mat.clone(),
        transform: Transform::from_xyz(-28.0, 2.4, -18.5),
        ..default()
    });
    for d in 0..2 {
        let stack_x = -30.2 + d as f32 * 4.4;
        commands.spawn(PbrBundle {
            mesh: meshes.add(Cylinder::new(0.32, 4.0)),
            material: concrete_mat.clone(),
            transform: Transform::from_xyz(stack_x, 6.2, -18.5),
            ..default()
        });
        for p in 0..6 {
            let puff_mat = materials.add(StandardMaterial {
                base_color: Color::srgba(0.22, 0.24, 0.27, 0.52),
                alpha_mode: AlphaMode::Blend,
                ..default()
            });
            commands.spawn((
                PbrBundle {
                    mesh: meshes.add(Sphere::new(0.85)),
                    material: puff_mat,
                    transform: Transform::from_xyz(stack_x, 8.4, -18.5).with_scale(Vec3::ZERO),
                    ..default()
                },
                DieselExhaustPuff {
                    diesel_idx: d,
                    origin: Vec3::new(stack_x, 8.2, -18.5),
                    phase: p as f32 / 6.0,
                },
            ));
        }
    }

    // 5. ОРУ-500 кВ (ТРАНСФОРМАТОРЫ И ОПОРЫ ВЫСОКОВОЛЬТНЫХ ЛЭП) в (-26, 0, 18)
    for tx in [-22.0_f32, -32.0_f32] {
        // Порталы ЛЭП 500 кВ
        commands.spawn(PbrBundle {
            mesh: meshes.add(Cylinder::new(0.28, 13.0)),
            material: concrete_mat.clone(),
            transform: Transform::from_xyz(tx, 6.5, 16.0),
            ..default()
        });
        commands.spawn(PbrBundle {
            mesh: meshes.add(Cylinder::new(0.28, 13.0)),
            material: concrete_mat.clone(),
            transform: Transform::from_xyz(tx, 6.5, 23.0),
            ..default()
        });
        commands.spawn(PbrBundle {
            mesh: meshes.add(Cuboid::new(0.45, 0.45, 9.2)),
            material: concrete_mat.clone(),
            transform: Transform::from_xyz(tx, 12.6, 19.5),
            ..default()
        });
    }
    // Блочный повышающий трансформатор 24/500 кВ
    commands.spawn(PbrBundle {
        mesh: meshes.add(Cuboid::new(4.8, 3.8, 3.6)),
        material: steel_blue_mat,
        transform: Transform::from_xyz(14.0, 1.9, 12.0),
        ..default()
    });
    // Электрическая дуга на ОРУ при несинхронном включении генератора!
    let arc_mat = materials.add(StandardMaterial {
        base_color: Color::srgba(0.55, 0.85, 1.0, 0.9),
        emissive: LinearRgba::new(4.0, 12.0, 28.0, 1.0),
        alpha_mode: AlphaMode::Add,
        unlit: true,
        ..default()
    });
    commands.spawn((
        PbrBundle {
            mesh: meshes.add(Sphere::new(2.3)),
            material: arc_mat,
            transform: Transform::from_xyz(14.0, 4.6, 12.0).with_scale(Vec3::ZERO),
            ..default()
        },
        SwitchyardArcVisual,
    ));
}

// =========================================================================
// СИСТЕМЫ УПРАВЛЕНИЯ 3D-КАМЕРОЙ, 3D-КЛИКАМИ И ЖИВОЙ СИНХРОНИЗАЦИЕЙ С ФИЗИКОЙ
// =========================================================================

pub fn update_camera_rig_system(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    mouse_buttons: Res<ButtonInput<MouseButton>>,
    mut motion_evr: EventReader<MouseMotion>,
    mut scroll_evr: EventReader<MouseWheel>,
    mut egui_ctx: EguiContexts,
    settings: Res<AppSettings>,
    mut rig: ResMut<CameraRigState>,
    mut cam_q: Query<(&mut Transform, &mut Projection), With<Main3dCamera>>,
) {
    let dt = time.delta_seconds().min(0.1);
    let (pointer_over_ui, kb_in_ui) = if let Some(ctx) = egui_ctx.try_ctx_mut() {
        (ctx.wants_pointer_input() || ctx.is_pointer_over_area(), ctx.wants_keyboard_input())
    } else {
        (false, false)
    };

    // Быстрое переключение 3D-камер клавишами 1, 2, 3
    if !kb_in_ui {
        if keys.just_pressed(KeyCode::Digit1) {
            rig.apply_preset(CameraViewMode::ControlRoom, !settings.smooth_camera_transitions);
        } else if keys.just_pressed(KeyCode::Digit2) {
            rig.apply_preset(CameraViewMode::InsideReactor, !settings.smooth_camera_transitions);
        } else if keys.just_pressed(KeyCode::Digit3) {
            rig.apply_preset(CameraViewMode::ExteriorPlant, !settings.smooth_camera_transitions);
        }
    }

    // Вращение 3D-камеры зажатием Правой или Средней кнопки мыши
    let mut mouse_delta = Vec2::ZERO;
    for ev in motion_evr.read() {
        mouse_delta += ev.delta;
    }
    if !pointer_over_ui && (mouse_buttons.pressed(MouseButton::Right) || mouse_buttons.pressed(MouseButton::Middle)) {
        let sens = 0.0045 * settings.camera_sensitivity;
        rig.target_yaw -= mouse_delta.x * sens;
        rig.target_pitch = (rig.target_pitch + mouse_delta.y * sens).clamp(-0.35, 1.32);
    }

    // Масштабирование колесом мыши в любом из 3 режимов!
    let mut scroll_y = 0.0;
    for ev in scroll_evr.read() {
        scroll_y += ev.y;
    }
    if !pointer_over_ui && scroll_y.abs() > 0.001 {
        let (min_d, max_d) = match rig.mode {
            CameraViewMode::ControlRoom => (1.45, 5.8),
            CameraViewMode::InsideReactor => (4.5, 19.0),
            CameraViewMode::ExteriorPlant => (18.0, 105.0),
        };
        rig.target_distance = (rig.target_distance * (1.0 - scroll_y * 0.08)).clamp(min_d, max_d);
    }

    // Свободный сдвиг фокуса клавишами WASD / QE внутри выбранной зоны
    if !kb_in_ui {
        let move_spd = match rig.mode {
            CameraViewMode::ControlRoom => 2.6,
            CameraViewMode::InsideReactor => 6.0,
            CameraViewMode::ExteriorPlant => 22.0,
        } * dt;
        let forward_xz = Vec3::new(-rig.yaw.sin(), 0.0, -rig.yaw.cos());
        let right_xz = Vec3::new(rig.yaw.cos(), 0.0, -rig.yaw.sin());
        if keys.pressed(KeyCode::KeyW) {
            rig.target_focus += forward_xz * move_spd;
        }
        if keys.pressed(KeyCode::KeyS) {
            rig.target_focus -= forward_xz * move_spd;
        }
        if keys.pressed(KeyCode::KeyA) {
            rig.target_focus -= right_xz * move_spd;
        }
        if keys.pressed(KeyCode::KeyD) {
            rig.target_focus += right_xz * move_spd;
        }
        if keys.pressed(KeyCode::KeyE) {
            rig.target_focus.y += move_spd * 0.7;
        }
        if keys.pressed(KeyCode::KeyQ) {
            rig.target_focus.y -= move_spd * 0.7;
        }
    }

    // Плавная интерполяция при переключении режимов
    let lerp_k = if settings.smooth_camera_transitions {
        (dt * 8.5).min(1.0)
    } else {
        1.0
    };
    rig.current_focus = rig.current_focus.lerp(rig.target_focus, lerp_k);
    rig.yaw += (rig.target_yaw - rig.yaw) * lerp_k;
    rig.pitch += (rig.target_pitch - rig.pitch) * lerp_k;
    rig.distance += (rig.target_distance - rig.distance) * lerp_k;

    if let Ok((mut tf, mut proj)) = cam_q.get_single_mut() {
        if let Projection::Perspective(ref mut p) = *proj {
            p.fov = settings.camera_fov_deg.clamp(38.0, 82.0).to_radians();
        }
        let offset = Vec3::new(
            rig.yaw.sin() * rig.pitch.cos() * rig.distance,
            rig.pitch.sin() * rig.distance,
            rig.yaw.cos() * rig.pitch.cos() * rig.distance,
        );
        tf.translation = rig.current_focus + offset;
        tf.look_at(rig.current_focus, Vec3::Y);
    }
}

/// Интерактивный 3D Raycasting: клик мышью прямо по 3D-тумблерам, 3D-кнопке АЗ-5 или 3D-ТВС в реакторе!
pub fn handle_3d_console_picking_system(
    windows_q: Query<&Window, With<PrimaryWindow>>,
    cam_q: Query<(&Camera, &GlobalTransform), With<Main3dCamera>>,
    mouse_buttons: Res<ButtonInput<MouseButton>>,
    mut egui_ctx: EguiContexts,
    targets_q: Query<(&GlobalTransform, &Interactive3dTarget)>,
    mut rig: ResMut<CameraRigState>,
    mut sim: ResMut<PlantSimulation>,
    audio: Res<ReactorAudioController>,
) {
    rig.hovered_3d_hint = None;
    if let Some(ctx) = egui_ctx.try_ctx_mut() {
        if ctx.wants_pointer_input() || ctx.is_pointer_over_area() {
            return;
        }
    }

    let Ok(window) = windows_q.get_single() else { return };
    let Some(cursor_pos) = window.cursor_position() else { return };
    let Ok((camera, cam_gtf)) = cam_q.get_single() else { return };
    let Some(ray) = camera.viewport_to_world(cam_gtf, cursor_pos) else { return };

    let mut best_hit: Option<(f32, ConsoleAction3d, String)> = None;
    for (gtf, target) in &targets_q {
        let center = gtf.translation();
        let to_center = center - ray.origin;
        let t_proj = to_center.dot(*ray.direction);
        if !(0.15..=26.0).contains(&t_proj) {
            continue;
        }
        let closest_pt = ray.origin + *ray.direction * t_proj;
        let dist_sq = closest_pt.distance_squared(center);
        if dist_sq <= target.hit_radius * target.hit_radius {
            if best_hit.as_ref().map_or(true, |(best_t, _, _)| t_proj < *best_t) {
                best_hit = Some((t_proj, target.action, target.label.clone()));
            }
        }
    }

    if let Some((_, action, label)) = best_hit {
        rig.hovered_3d_hint = Some(label);
        if mouse_buttons.just_pressed(MouseButton::Left) {
            match action {
                ConsoleAction3d::TogglePump(idx) => {
                    sim.pumps[idx].enabled = !sim.pumps[idx].enabled;
                    audio.trigger_click();
                }
                ConsoleAction3d::ToggleFeedPump(idx) => {
                    sim.feedwater_pumps[idx] = !sim.feedwater_pumps[idx];
                    audio.trigger_click();
                }
                ConsoleAction3d::ToggleAutoRod => {
                    sim.auto_rod_pilot = !sim.auto_rod_pilot;
                    audio.trigger_click();
                }
                ConsoleAction3d::ToggleAutoPressurizer => {
                    sim.auto_pressurizer = !sim.auto_pressurizer;
                    audio.trigger_click();
                }
                ConsoleAction3d::TogglePorv => {
                    sim.porv_command_open = !sim.porv_command_open;
                    audio.trigger_click();
                }
                ConsoleAction3d::ToggleBruA => {
                    sim.bru_a_valve = if sim.bru_a_valve > 0.2 { 0.0 } else { 0.85 };
                    audio.trigger_click();
                }
                ConsoleAction3d::ToggleEccs => {
                    sim.eccs_pumps_on = !sim.eccs_pumps_on;
                    audio.trigger_click();
                }
                ConsoleAction3d::ToggleGridBreaker => {
                    sim.attempt_close_grid_breaker();
                    audio.trigger_heavy_clunk();
                }
                ConsoleAction3d::Az5CoverOrPress => {
                    if !sim.az5_cover_open {
                        sim.az5_cover_open = true;
                        audio.trigger_click();
                    } else if !sim.scram_latched {
                        sim.trigger_scram("Нажата 3D-кнопка АЗ-5 на пульте БЩУ");
                        audio.trigger_heavy_clunk();
                    } else {
                        sim.reset_scram();
                        audio.trigger_click();
                    }
                }
                ConsoleAction3d::SelectAssembly(idx) => {
                    rig.selected_assembly_idx = idx;
                    audio.trigger_click();
                }
            }
        }
    }
}

/// Синхронизация 3D-пульта БЩУ и активной зоны реактора с физическим ядром
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn sync_3d_control_room_and_core_system(
    time: Res<Time>,
    sim: Res<PlantSimulation>,
    settings: Res<AppSettings>,
    rig: Res<CameraRigState>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut param_set: ParamSet<(
        Query<(&mut Transform, &Handle<StandardMaterial>, &ConsoleToggleVisual)>,
        Query<&mut Transform, With<Az5CoverVisual>>,
        Query<&mut Transform, With<Az5PlungerVisual>>,
        Query<(&mut Transform, &ConsoleNeedle3d)>,
        Query<(&mut Transform, &Handle<StandardMaterial>, &WallMimicBar3d)>,
        Query<(&mut Transform, &Handle<StandardMaterial>, &CoreAssemblyVisual)>,
        Query<(&mut Transform, &Handle<StandardMaterial>, &ControlRodClusterVisual)>,
        Query<(&mut Transform, &Handle<StandardMaterial>, &CherenkovVolumeShell)>,
    )>,
) {
    let t = time.elapsed_seconds();

    // 1. Обновление 3D тумблеров и светодиодов на пульте БЩУ
    for (mut tf, mat_h, toggle) in &mut param_set.p0() {
        let (is_on, is_fault) = match toggle.action {
            ConsoleAction3d::TogglePump(i) => (sim.pumps[i].enabled && !sim.pumps[i].tripped, sim.pumps[i].tripped),
            ConsoleAction3d::ToggleFeedPump(i) => (sim.feedwater_pumps[i], !sim.ac_bus_powered),
            ConsoleAction3d::ToggleAutoRod => (sim.auto_rod_pilot, sim.scram_latched),
            ConsoleAction3d::ToggleAutoPressurizer => (sim.auto_pressurizer, false),
            ConsoleAction3d::TogglePorv => (sim.porv_actual_open > 0.05, sim.porv_stuck_open),
            ConsoleAction3d::ToggleBruA => (sim.bru_a_valve > 0.05, false),
            ConsoleAction3d::ToggleEccs => (sim.eccs_pumps_on, false),
            ConsoleAction3d::ToggleGridBreaker => (sim.grid_breaker_closed, !sim.external_grid_available),
            _ => (false, false),
        };
        if toggle.is_lever {
            let tilt = if is_on { -0.45_f32 } else { 0.45_f32 };
            tf.rotation = Quat::from_rotation_x(tilt);
        } else if let Some(mat) = materials.get_mut(mat_h) {
            if !sim.ac_bus_powered && sim.battery_charge_pct < 1.0 {
                mat.emissive = LinearRgba::BLACK;
                mat.base_color = Color::srgb(0.08, 0.08, 0.08);
            } else if is_fault {
                let blink = ((t * 7.0).sin() * 0.5 + 0.5) * 3.2;
                mat.base_color = Color::srgb(1.0, 0.15, 0.10);
                mat.emissive = LinearRgba::new(blink, 0.1, 0.05, 1.0);
            } else if is_on {
                mat.base_color = Color::srgb(0.12, 0.95, 0.42);
                mat.emissive = LinearRgba::new(0.1, 2.4, 0.55, 1.0);
            } else {
                mat.base_color = Color::srgb(0.22, 0.25, 0.28);
                mat.emissive = LinearRgba::new(0.02, 0.03, 0.04, 1.0);
            }
        }
    }

    // 2. Крышка и толкатель 3D-кнопки АЗ-5
    for mut tf in &mut param_set.p1() {
        let open_angle = if sim.az5_cover_open { -1.25_f32 } else { 0.0_f32 };
        tf.rotation = Quat::from_rotation_x(open_angle);
    }
    for mut tf in &mut param_set.p2() {
        tf.translation.y = 45.99 + if sim.scram_latched { 0.025 } else { 0.058 };
    }

    // 3. 3D-стрелки аналоговых манометров на пульте БЩУ
    for (mut tf, needle) in &mut param_set.p3() {
        let frac = match needle.kind {
            GaugeKind3d::ThermalPower => (sim.thermal_power_mw / 3600.0) as f32,
            GaugeKind3d::PrimaryPressure => (sim.primary_pressure_mpa / 22.0) as f32,
            GaugeKind3d::CoreTemp => ((sim.t_core_out - 50.0) / 400.0) as f32,
            GaugeKind3d::TurbineRpm => (sim.turbine_rpm / 3600.0) as f32,
        }
        .clamp(0.0, 1.1);
        let angle = 2.1 - frac * 4.2;
        tf.rotation = Quat::from_rotation_x(-0.14) * Quat::from_rotation_z(angle);
    }

    // 4. Настенная 3D-мнемосхема БЩУ
    for (mut tf, mat_h, bar) in &mut param_set.p4() {
        let (frac, is_warn) = match bar.bar_kind {
            MimicBarKind::RodGroup(g) => ((1.0 - sim.rod_insertion[g]) as f32, sim.rod_jammed[g]),
            MimicBarKind::PressurizerLevel => ((sim.pressurizer_level_pct / 100.0) as f32, sim.porv_actual_open > 0.05),
            MimicBarKind::SgLevel => ((sim.sg_level_pct / 100.0) as f32, !(32.0..=68.0).contains(&sim.sg_level_pct)),
            MimicBarKind::PowerOutput => ((sim.electric_power_mw / 1200.0) as f32, sim.scram_latched),
        };
        let h = (frac.clamp(0.04, 1.0)) * bar.max_height;
        tf.scale.y = h;
        tf.translation.y = bar.base_y + h * 0.5;
        if let Some(mat) = materials.get_mut(mat_h) {
            if is_warn {
                mat.emissive = LinearRgba::new(2.8, 0.75, 0.08, 1.0);
                mat.base_color = Color::srgb(1.0, 0.55, 0.12);
            } else {
                mat.emissive = LinearRgba::new(0.08, 1.5, 2.3, 1.0);
                mat.base_color = Color::srgb(0.15, 0.85, 0.95);
            }
        }
    }

    // 5. 37 ТВС внутри 3D-реактора: Черенковское свечение, каление оболочек, деформация плавления и выделение!
    let cherenkov_mult = settings.cherenkov_glow_intensity;
    let boron_green_tint = (sim.boron_ppm as f32 / 2200.0).clamp(0.0, 0.6);
    for (mut tf, mat_h, vis) in &mut param_set.p5() {
        let Some(asm) = sim.assemblies.get(vis.index) else { continue };
        let flux_f = (asm.local_flux as f32).clamp(0.0, 2.5);
        let tc = asm.t_clad as f32;
        let dmg = asm.damage as f32;
        let is_selected = rig.selected_assembly_idx == vis.index && rig.mode == CameraViewMode::InsideReactor;

        // Оседание и наклон расплавляющихся ТВС
        let slump_y = 1.0 - dmg * 0.55;
        tf.scale = Vec3::new(if is_selected { 1.12 } else { 1.0 }, slump_y, if is_selected { 1.12 } else { 1.0 });
        tf.translation = vis.base_pos - Vec3::new(0.0, (1.0 - slump_y) * 2.2, 0.0);
        tf.rotation = Quat::from_rotation_z(dmg * 0.25 * ((vis.index as f32).sin()));

        if let Some(mat) = materials.get_mut(mat_h) {
            // Тепловое инкандесцентное каление при перегреве оболочки выше 550 °C
            let heat_glow = ((tc - 550.0) / 950.0).clamp(0.0, 2.2);
            let ch_blue = flux_f * 2.8 * cherenkov_mult;
            let sel_boost = if is_selected { 0.45 } else { 0.0 };

            let r = heat_glow * 5.5 + sel_boost;
            let g = ch_blue * (0.34 + boron_green_tint * 0.35) + heat_glow.powi(2) * 1.6 + sel_boost;
            let b = ch_blue * (1.0 - boron_green_tint * 0.25) + heat_glow.powi(3) * 0.3;

            mat.emissive = LinearRgba::new(r, g, b, 1.0);
            mat.base_color = if heat_glow > 0.25 {
                Color::srgb((0.45 + heat_glow * 0.5).min(1.0), 0.22, 0.14)
            } else {
                Color::srgb(0.20, 0.34 + boron_green_tint * 0.18, 0.56)
            };
        }
    }

    // 6. Реальное вертикальное перемещение 4 групп 3D-стержней СУЗ!
    for (mut tf, mat_h, rod) in &mut param_set.p6() {
        let ins = sim.rod_insertion[rod.group] as f32;
        // При ins = 0.0 (извлечены) стержни подняты в верхнюю камеру (cy + 3.45), при ins = 1.0 погружены в ТВС (cy - 1.05)
        tf.translation = Vec3::new(rod.base_x, -45.0 + 3.45 - ins * 4.50, rod.base_z);
        if let Some(mat) = materials.get_mut(mat_h) {
            if sim.rod_jammed[rod.group] {
                mat.emissive = LinearRgba::new(2.6, 0.55, 0.05, 1.0);
                mat.base_color = Color::srgb(0.95, 0.45, 0.12);
            } else {
                mat.emissive = LinearRgba::new(0.02, 0.04, 0.06, 1.0);
                mat.base_color = Color::srgb(0.20, 0.22, 0.27);
            }
        }
    }

    // 7. Объемная оболочка свечения Вавилова-Черенкова внутри воды реактора
    let power_frac = (sim.thermal_power_mw / NOMINAL_THERMAL_MW).clamp(0.0, 1.6) as f32;
    for (mut tf, mat_h, shell) in &mut param_set.p7() {
        let inv_scale = (sim.primary_inventory as f32).clamp(0.15, 1.05);
        tf.scale.y = inv_scale;
        tf.translation.y = -45.8 - (1.0 - inv_scale) * 2.5;
        if let Some(mat) = materials.get_mut(mat_h) {
            let glow = power_frac * 3.4 * cherenkov_mult / shell.layer_scale;
            let overheat_red = ((sim.t_clad_max as f32 - 850.0) / 700.0).clamp(0.0, 2.5);
            mat.emissive = LinearRgba::new(
                overheat_red * 2.2 + glow * 0.05,
                glow * (0.38 + boron_green_tint * 0.3) + overheat_red * 0.35,
                glow * 1.35,
                1.0,
            );
        }
    }
}

/// Синхронизация 3D-частиц кипения, САОЗ, вращения турбины, градирен, РДГ и дуги ОРУ
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn sync_3d_particles_and_exterior_system(
    time: Res<Time>,
    sim: Res<PlantSimulation>,
    settings: Res<AppSettings>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut particles_set: ParamSet<(
        Query<&mut Transform, With<CoriumPoolVisual>>,
        Query<(&mut Transform, &Handle<StandardMaterial>, &CoolantBubble3d)>,
        Query<&mut Transform, With<ExteriorTurbineRotor>>,
        Query<(&Handle<StandardMaterial>, &ExteriorLoopPipe)>,
        Query<(&mut Transform, &CoolingTowerCloud)>,
        Query<(&mut Transform, &ReliefSteamPlume)>,
        Query<(&mut Transform, &DieselExhaustPuff)>,
        Query<&mut Transform, With<SwitchyardArcVisual>>,
    )>,
) {
    let t = time.elapsed_seconds();
    let dt = time.delta_seconds().min(0.05);

    // 8. Кориум на днище, пузырьки потока/пара, ротор турбины, градирни, дым РДГ и дуга ОРУ!
    let max_dmg = sim.assemblies.iter().map(|a| a.damage).fold(0.0_f64, f64::max) as f32;
    for mut tf in &mut particles_set.p0() {
        let s = ((max_dmg - 0.15).max(0.0) * 1.2).min(1.0);
        tf.scale = Vec3::new(s * 1.3, s * 0.42, s * 1.3);
    }

    let flow_spd = (sim.coolant_flow_pct as f32 / 100.0).clamp(0.05, 1.4) * 5.2;
    let void_f = sim.core_void_fraction as f32;
    let eccs_active = sim.eccs_flow_kgs > 2.0;
    let dens = settings.particle_density.clamp(0.2, 1.5);
    for (mut tf, mat_h, b) in &mut particles_set.p1() {
        if b.is_eccs_jet {
            if eccs_active {
                let jet_prog = (t * 2.6 + b.y_offset).fract();
                let x_in = 4.2 * (1.0 - jet_prog) * b.lane_x.signum();
                tf.translation = Vec3::new(x_in, -45.0 + 2.6 - jet_prog * 4.2, b.lane_z * 0.5);
                tf.scale = Vec3::splat(1.35 * dens);
            } else {
                tf.scale = Vec3::ZERO;
            }
        } else {
            let y_prog = (t * flow_spd * b.speed_mult * 0.22 + b.y_offset).rem_euclid(7.2);
            tf.translation = Vec3::new(b.lane_x, -48.6 + y_prog, b.lane_z);
            let bubble_size = (0.55 + void_f * 2.2) * dens;
            tf.scale = Vec3::splat(bubble_size);
            if let Some(mat) = materials.get_mut(mat_h) {
                if void_f > 0.05 {
                    mat.base_color = Color::srgba(0.95, 0.98, 1.0, 0.72);
                    mat.emissive = LinearRgba::new(0.8, 0.9, 1.1, 1.0);
                } else {
                    mat.base_color = Color::srgba(0.35, 0.82, 1.0, 0.42);
                    mat.emissive = LinearRgba::new(0.1, 0.8, 1.8, 1.0);
                }
            }
        }
    }

    // Вращение 3D-турбины в машзале пропорционально оборотам ротора!
    let omega_rad_s = (sim.turbine_rpm as f32 / 60.0) * std::f32::consts::TAU * 0.22; // визуально читаемая стробоскопическая гармоника
    for mut tf in &mut particles_set.p2() {
        tf.rotate_x(omega_rad_s * dt);
    }

    // Температурное свечение главных паропроводов
    for (mat_h, pipe) in &particles_set.p3() {
        if let Some(mat) = materials.get_mut(mat_h) {
            let temp = if pipe.is_hot_leg { sim.t_core_out } else { sim.steam_temp_c } as f32;
            let glow = ((temp - 180.0) / 220.0).clamp(0.0, 1.5);
            mat.emissive = LinearRgba::new(glow * 0.65, glow * 0.16, 0.04, 1.0);
        }
    }

    // Паровые облака над градирнями
    let plume = (sim.cooling_plume_intensity as f32 * settings.particle_density).clamp(0.0, 1.5);
    for (mut tf, cloud) in &mut particles_set.p4() {
        if plume < 0.05 {
            tf.scale = Vec3::ZERO;
        } else {
            let age = (t * (0.12 + plume * 0.14) + cloud.phase).fract();
            let y = cloud.tower_center.y + age * (18.0 + plume * 14.0);
            let drift_x = age * 6.5;
            tf.translation = Vec3::new(
                cloud.tower_center.x + cloud.radial_jitter.x * (1.0 + age) + drift_x,
                y,
                cloud.tower_center.z + cloud.radial_jitter.y * (1.0 + age),
            );
            let sc = (0.7 + age * 1.9) * plume.min(1.15) * (1.0 - age * 0.55);
            tf.scale = Vec3::splat(sc.max(0.0));
        }
    }

    // Аварийный сброс пара БРУ-А и огненно-дымовой шлейф при разрушении гермооболочки!
    let vent_amt = (sim.bru_a_valve + sim.porv_actual_open * 0.6).clamp(0.0, 1.2) as f32;
    let breached = sim.state == ReactorState::ContainmentBreach || sim.containment_integrity < 0.6;
    for (mut tf, p) in &mut particles_set.p5() {
        let active = if p.is_containment_breach_smoke {
            if breached { 1.2 } else { 0.0 }
        } else {
            vent_amt
        };
        if active < 0.04 {
            tf.scale = Vec3::ZERO;
        } else {
            let age = (t * 0.85 + p.phase).fract();
            tf.translation = p.origin + Vec3::new(age * 3.0, age * 19.0, 0.0);
            tf.scale = Vec3::splat((0.5 + age * 2.2) * active * (1.0 - age * 0.6));
        }
    }

    // Выхлоп резервных дизель-генераторов РДГ-1 и РДГ-2
    for (mut tf, puff) in &mut particles_set.p6() {
        if sim.diesel_running[puff.diesel_idx] {
            let age = (t * 0.65 + puff.phase).fract();
            tf.translation = puff.origin + Vec3::new(age * 2.5, age * 8.5, 0.0);
            tf.scale = Vec3::splat((0.4 + age * 1.4) * (1.0 - age * 0.65));
        } else {
            tf.scale = Vec3::ZERO;
        }
    }

    // Электрическая дуга на ОРУ-500 кВ
    for mut tf in &mut particles_set.p7() {
        if sim.grid_arc_flash_timer > 0.01 {
            let pulse = (t * 38.0).sin().abs() * (sim.grid_arc_flash_timer as f32).min(1.2);
            tf.scale = Vec3::splat(0.6 + pulse * 1.6);
        } else {
            tf.scale = Vec3::ZERO;
        }
    }
}

/// Синхронизация всех динамических 3D-источников света и аварийных маяков
#[allow(clippy::type_complexity)]
pub fn sync_3d_lights_system(
    time: Res<Time>,
    sim: Res<PlantSimulation>,
    settings: Res<AppSettings>,
    mut lights_set: ParamSet<(
        Query<&mut PointLight, With<ControlRoomCeilingLight>>,
        Query<(&mut Transform, &AlarmBeaconRotor)>,
        Query<&mut PointLight, With<AlarmBeaconLight>>,
        Query<&mut PointLight, With<CorePointLight>>,
        Query<&mut DirectionalLight, With<ExteriorSunLight>>,
    )>,
) {
    let t = time.elapsed_seconds();
    let dt = time.delta_seconds().min(0.05);
    let power_frac = (sim.thermal_power_mw / NOMINAL_THERMAL_MW).clamp(0.0, 1.6) as f32;
    let cherenkov_mult = settings.cherenkov_glow_intensity;
    let breached = sim.state == ReactorState::ContainmentBreach || sim.containment_integrity < 0.6;

    // 9. Освещение зала БЩУ, маяки тревоги, свет активной зоны и тени!
    for mut light in &mut lights_set.p0() {
        light.shadows_enabled = settings.enable_shadows;
        if sim.ac_bus_powered {
            light.color = Color::srgb(0.92, 0.96, 1.0);
            light.intensity = 145_000.0;
        } else if sim.battery_charge_pct > 1.0 {
            // Аварийное аккумуляторное красно-янтарное освещение при Station Blackout!
            light.color = Color::srgb(1.0, 0.32, 0.16);
            light.intensity = 42_000.0;
        } else {
            light.intensity = 2_000.0;
        }
    }

    let alarm_on = sim.alarms.any_critical();
    for (mut tf, rotor) in &mut lights_set.p1() {
        if alarm_on {
            tf.rotate_y(dt * 8.5);
        } else {
            tf.rotation = Quat::from_rotation_y(rotor.phase_offset);
        }
    }
    for mut blight in &mut lights_set.p2() {
        if alarm_on {
            let sweep = ((t * 8.5).sin() * 0.5 + 0.5).powi(2);
            blight.intensity = 95_000.0 * sweep;
        } else {
            blight.intensity = 0.0;
        }
    }

    for mut clight in &mut lights_set.p3() {
        let overheat = ((sim.t_clad_max as f32 - 800.0) / 800.0).clamp(0.0, 1.0);
        clight.color = Color::srgb(0.15 + overheat * 0.85, 0.65 - overheat * 0.35, 1.0 - overheat * 0.85);
        clight.intensity = (120_000.0 + power_frac * 680_000.0 * cherenkov_mult + overheat * 500_000.0).min(1_500_000.0);
    }

    for mut sun in &mut lights_set.p4() {
        sun.shadows_enabled = settings.enable_shadows;
        sun.illuminance = if breached { 4_500.0 } else { 11_500.0 };
        sun.color = if breached {
            Color::srgb(1.0, 0.68, 0.55)
        } else {
            Color::srgb(1.0, 0.96, 0.90)
        };
    }
}
