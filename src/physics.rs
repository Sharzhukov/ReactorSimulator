use bevy::prelude::Resource;
use rand::Rng;
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;

/// Количество ТВС (тепловыделяющих сборок) в моделируемой гексагональной активной зоне
pub const NUM_ASSEMBLIES: usize = 37;
/// Количество групп запаздывающих нейтронов (классическая 6-групповая модель Кипина для U-235)
pub const DELAYED_GROUPS: usize = 6;
/// Количество групп стержней СУЗ (Группы 1-3: АЗ и компенсация, Группа 4: рабочая регулирующая)
pub const ROD_GROUPS: usize = 4;
/// Максимальная длина кольцевого буфера осциллографов
pub const HISTORY_LEN: usize = 360;

/// Доли запаздывающих нейтронов beta_i для U-235 (суммарная beta = 0.00650)
pub const BETA_I: [f64; DELAYED_GROUPS] = [0.000215, 0.001424, 0.001274, 0.002568, 0.000748, 0.000271];
pub const BETA_TOTAL: f64 = 0.00650;
/// Постоянные распада предшественников запаздывающих нейтронов lambda_i (1/с)
pub const LAMBDA_I: [f64; DELAYED_GROUPS] = [0.0124, 0.0305, 0.1110, 0.3010, 1.1400, 3.0100];
/// Время жизни мгновенных нейтронов в ВВЭР (с)
pub const PROMPT_LIFETIME: f64 = 0.000025;

/// Номинальная тепловая мощность энергоблока ВВЭР-1200 (МВт_тепл)
pub const NOMINAL_THERMAL_MW: f64 = 3200.0;
/// Номинальная электрическая мощность энергоблока (МВт_эл)
pub const NOMINAL_ELECTRIC_MW: f64 = 1200.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ReactorState {
    ColdShutdown,
    SubcriticalStartup,
    CriticalLowPower,
    PowerOperation,
    ScramEmergency,
    CoreMeltdown,
    ContainmentBreach,
}

impl ReactorState {
    pub fn label_ru(&self) -> &'static str {
        match self {
            Self::ColdShutdown => "ХОЛОДНЫЙ ОСТАНОВ",
            Self::SubcriticalStartup => "ПОДКРИТИЧЕСКИЙ ПУСК",
            Self::CriticalLowPower => "МКУ (КРИТИЧНОСТЬ)",
            Self::PowerOperation => "ЭНЕРГЕТИЧЕСКИЙ РЕЖИМ",
            Self::ScramEmergency => "АВАРИЙНЫЙ ОСТАНОВ (АЗ-5)",
            Self::CoreMeltdown => "РАСПЛАВЛЕНИЕ АКТИВНОЙ ЗОНЫ",
            Self::ContainmentBreach => "РАЗРУШЕНИЕ ГЕРМООБОЛОЧКИ",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum FailureDifficulty {
    Training,
    Engineering,
    Hardcore,
}

impl FailureDifficulty {
    pub fn label_ru(&self) -> &'static str {
        match self {
            Self::Training => "Учебный (без случайных сбоев)",
            Self::Engineering => "Инженерный (реалистичный износ)",
            Self::Hardcore => "Хардкор (каскадные отказы)",
        }
    }

    pub fn hazard_multiplier(&self) -> f64 {
        match self {
            Self::Training => 0.0,
            Self::Engineering => 1.0,
            Self::Hardcore => 3.4,
        }
    }
}

/// Состояние отдельной тепловыделяющей сборки (ТВС) в гексагональной решетке (37 шт.)
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FuelAssembly {
    pub index: usize,
    /// Координаты в гексагональной сетке (q, r), радиус 0..=3
    pub q: i32,
    pub r: i32,
    /// Радиальный коэффициент неравномерности энерговыделения K_q
    pub radial_peaking: f64,
    /// Привязанная группа СУЗ (0..4) или None для периферийных ТВС без ПЭЛ
    pub rod_group: Option<usize>,
    /// Локальная относительная плотность потока нейтронов
    pub local_flux: f64,
    /// Температура топливных таблеток UO2 (°C)
    pub t_fuel: f64,
    /// Температура циркониевой оболочки твэлов Э110 (°C)
    pub t_clad: f64,
    /// Доля окисления циркония ZrO2 (0.0 .. 1.0)
    pub zr_oxidation: f64,
    /// Степень механического повреждения / оплавления сборки (0.0 .. 1.0)
    pub damage: f64,
}

/// Состояние одного Главного Циркуляционного Насоса (ГЦН-1..4)
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PrimaryPump {
    pub id: usize,
    pub enabled: bool,
    /// Заданная частота вращения (0.0 .. 1.0)
    pub speed_setpoint: f64,
    /// Фактическая частота вращения с учетом инерции маховика и питания (0.0 .. 1.05)
    pub speed_actual: f64,
    /// Температура подшипников (°C)
    pub bearing_temp: f64,
    /// Вибрация вала (мм/с, норма < 4.5, защита > 11.2)
    pub vibration_mms: f64,
    /// Интенсивность кавитации (0.0 .. 1.0)
    pub cavitation: f64,
    /// Исправность агрегата (0.0 = сгорел/разрушен .. 1.0 = новый)
    pub health: f64,
    /// Заклинивание или аварийное отключение защитой
    pub tripped: bool,
    /// Запущен ли процесс ремонта бригадой
    pub under_repair: bool,
}

impl PrimaryPump {
    pub fn new(id: usize) -> Self {
        Self {
            id,
            enabled: true,
            speed_setpoint: 1.0,
            speed_actual: 1.0,
            bearing_temp: 54.0,
            vibration_mms: 1.6,
            cavitation: 0.0,
            health: 1.0,
            tripped: false,
            under_repair: false,
        }
    }
}

/// Запись оперативного журнала событий БЩУ
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct EventLogEntry {
    pub sim_time_s: f64,
    pub severity: LogSeverity,
    pub message: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum LogSeverity {
    Info,
    Warning,
    Alarm,
    Critical,
}

/// Точка истории для многоканального самописца
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
pub struct TelemetrySample {
    pub time_s: f64,
    pub thermal_mw: f64,
    pub electric_mw: f64,
    pub reactivity_pcm: f64,
    pub primary_pressure_mpa: f64,
    pub t_core_out: f64,
    pub t_fuel_max: f64,
    pub sg_level_pct: f64,
    pub xenon_worth_pcm: f64,
    pub containment_h2_pct: f64,
}

/// Активные флаги светового табло сигнализации БЩУ (16 ячеек аннунциатора)
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
pub struct AlarmFlags {
    pub scram_active: bool,
    pub high_neutron_rate: bool,
    pub primary_overpressure: bool,
    pub primary_subcooling_low: bool,
    pub pump_cavitation_or_trip: bool,
    pub core_clad_overheat: bool,
    pub porv_open_or_loca: bool,
    pub sg_level_deviation: bool,
    pub steam_pressure_high: bool,
    pub turbine_vibration_high: bool,
    pub grid_disconnected: bool,
    pub station_blackout: bool,
    pub diesel_running: bool,
    pub xenon_poisoning_high: bool,
    pub containment_pressure_or_h2: bool,
    pub radiation_high: bool,
}

impl AlarmFlags {
    pub fn any_critical(&self) -> bool {
        self.scram_active
            || self.primary_overpressure
            || self.core_clad_overheat
            || self.station_blackout
            || self.containment_pressure_or_h2
            || self.radiation_high
    }

    pub fn any_warning(&self) -> bool {
        self.any_critical()
            || self.high_neutron_rate
            || self.primary_subcooling_low
            || self.pump_cavitation_or_trip
            || self.porv_open_or_loca
            || self.sg_level_deviation
            || self.steam_pressure_high
            || self.turbine_vibration_high
            || self.grid_disconnected
            || self.diesel_running
            || self.xenon_poisoning_high
    }
}

/// Главная структура полного физического и игрового состояния энергоблока
#[derive(Resource, Clone, Debug, Serialize, Deserialize)]
pub struct PlantSimulation {
    pub scenario_id: String,
    pub scenario_title: String,
    pub sim_time_s: f64,
    pub state: ReactorState,

    // --- НЕЙТРОННАЯ ФИЗИКА И СУЗ ---
    /// Относительная нейтронная мощность n(t) (1.0 = 3200 МВт_т)
    pub neutron_flux: f64,
    /// Концентрации предшественников 6 групп запаздывающих нейтронов (нормированные)
    pub precursors: [f64; DELAYED_GROUPS],
    /// Скорость изменения мощности (период разгона / декады в мин или %/с)
    pub power_rate_pct_s: f64,
    /// Остаточное тепловыделение продуктов деления (доля от номинала, напр. 0.065 сразу после останова)
    pub decay_heat_fraction: [f64; 3],
    /// Полная тепловая мощность в активной зоне (деление + остаточное тепло + экзотермика Zr), МВт
    pub thermal_power_mw: f64,

    /// Положение 4 групп стержней СУЗ: 0.0 = полностью извлечены (верх), 1.0 = полностью погружены (низ)
    pub rod_insertion: [f64; ROD_GROUPS],
    /// Уставка положения для рабочей группы / ручного управления
    pub rod_target: [f64; ROD_GROUPS],
    /// Заклинивание групп СУЗ (авария приводов ШЭМ)
    pub rod_jammed: [bool; ROD_GROUPS],
    /// Автоматический регулятор мощности АРМ (удерживает заданную тепловую мощность группой №4)
    pub auto_rod_pilot: bool,
    pub auto_power_setpoint_mw: f64,
    /// Защитная крышка кнопки АЗ-5 открыта?
    pub az5_cover_open: bool,
    /// Кнопка АЗ-5 нажата (фиксация аварийного сброса)?
    pub scram_latched: bool,

    /// Баланс реактивности (в pcm: 1 pcm = 10^-5 dk/k; beta = 650 pcm = 1 $)
    pub rho_rods_pcm: f64,
    pub rho_doppler_pcm: f64,
    pub rho_moderator_pcm: f64,
    pub rho_void_pcm: f64,
    pub rho_boron_pcm: f64,
    pub rho_xenon_pcm: f64,
    pub rho_total_pcm: f64,

    // --- БОРНОЕ РЕГУЛИРОВАНИЕ И КСЕНОН-135 ---
    /// Концентрация борной кислоты H3BO3 в 1-м контуре (ppm / мг/кг B-10 экв., 0 .. 2600)
    pub boron_ppm: f64,
    /// Насос подачи концентрированного бора (0.0 .. 1.0)
    pub boron_inject_valve: f64,
    /// Насос подачи чистого дистиллята для разбавления бора (0.0 .. 1.0)
    pub water_dilute_valve: f64,
    /// Нормированная концентрация Йода-135 (1.0 = равновесие на 100% мощности)
    pub iodine_135: f64,
    /// Нормированная концентрация Ксенона-135 (1.0 = равновесие на 100% мощности, ~ -2850 pcm)
    pub xenon_135: f64,
    /// Выгорание топливной загрузки (эффективных суток)
    pub fuel_burnup_efpd: f64,

    // --- ПЕРВЫЙ КОНТУР, АКТИВНАЯ ЗОНА (37 ТВС) И КОМПЕНСАТОР ДАВЛЕНИЯ ---
    pub assemblies: Vec<FuelAssembly>,
    pub t_core_in: f64,
    pub t_core_out: f64,
    pub t_coolant_avg: f64,
    pub t_fuel_avg: f64,
    pub t_fuel_max: f64,
    pub t_clad_max: f64,
    /// Объемное паросодержание (пустотная доля кипения) в активной зоне (0.0 .. 1.0)
    pub core_void_fraction: f64,
    /// Запас до вскипания в горячей нитке (°C)
    pub subcooling_margin_c: f64,

    /// Давление в 1-м контуре (МПа, номинал 16.2 МПа, предохранит. 18.5, разрушение корпуса 24.5)
    pub primary_pressure_mpa: f64,
    /// Масса теплоносителя в 1-м контуре (отн. ед., 1.0 = 280 тонн)
    pub primary_inventory: f64,
    /// Компенсатор давления (КД): уровень воды (% от высоты, норма 60%)
    pub pressurizer_level_pct: f64,
    /// Температура в компенсаторе давления (°C, норма ~348 °C на линии насыщения 16.2 МПа)
    pub pressurizer_temp_c: f64,
    /// Мощность электронагревателей КД (0.0 .. 1.0, макс 2.4 МВт)
    pub pressurizer_heaters: f64,
    /// Клапан впрыска «холодной» нитки в КД для снижения давления (0.0 .. 1.0)
    pub pressurizer_spray: f64,
    /// Автоматический регулятор давления 1-го контура (КД)
    pub auto_pressurizer: bool,
    /// Импульсно-предохранительное устройство ИПУ КД (PORV) — команда оператора
    pub porv_command_open: bool,
    /// Заклинило ли ИПУ КД в открытом положении (сценарий TMI-2!)
    pub porv_stuck_open: bool,
    /// Фактическое открытие сброса из 1-го контура (ИПУ + ПК) (0.0 .. 1.0)
    pub porv_actual_open: f64,
    /// Эквивалентный размер течи 1-го контура LOCA (0.0 = герметичен .. 1.0 = гильотинный разрыв)
    pub loca_break_size: f64,

    /// 4 Главных Циркуляционных Насоса
    pub pumps: [PrimaryPump; 4],
    /// Суммарный массовый расход через активную зону (% от номинала)
    pub coolant_flow_pct: f64,

    // --- САОЗ (ECCS) И ГЕРМООБОЛОЧКА ---
    /// Насосы САОЗ высокого/низкого давления включены
    pub eccs_pumps_on: bool,
    /// Автоматический пуск САОЗ по низкому давлению / уровню
    pub eccs_auto: bool,
    /// Гидроемкости пассивного залива САОЗ (запас борированной воды 0.0 .. 1.0)
    pub eccs_accumulator_water: f64,
    /// Фактический расход впрыска САОЗ в зону (кг/с)
    pub eccs_flow_kgs: f64,
    /// Давление внутри гермооболочки (кПа абс., норма 101.3 кПа, проектное 500 кПа, разрыв 820 кПа)
    pub containment_pressure_kpa: f64,
    /// Температура атмосферы гермооболочки (°C)
    pub containment_temp_c: f64,
    /// Объемная концентрация водорода H2 в гермооболочке (%, детонация > 8.0%!)
    pub containment_h2_pct: f64,
    /// Спринклерная система орошения под куполом гермооболочки
    pub containment_sprinklers_on: bool,
    /// Пассивные/активные каталитические рекомбинаторы водорода
    pub h2_recombiners_on: bool,
    /// Уровень гамма-фона в гермооболочке / промплощадке (мкЗв/ч)
    pub dose_rate_usvh: f64,
    /// Целостность сталежелезобетонного купола гермооболочки (0.0 .. 1.0)
    pub containment_integrity: f64,

    // --- ВТОРОЙ КОНТУР, ПАРОГЕНЕРАТОРЫ И ТУРБОАГРЕГАТ ---
    /// Питательные электронасосы ПЭН-1 и ПЭН-2 (вкл/выкл)
    pub feedwater_pumps: [bool; 2],
    /// Аварийный питательный турбо/электронасос АПЭН (работает даже от аккумуляторной/дизельной шины)
    pub aux_feedwater_pump: bool,
    /// Клапан регулирования питательной воды в ПГ (0.0 .. 1.0)
    pub feedwater_valve: f64,
    /// Авторегулятор уровня воды в парогенераторах (ПИД)
    pub auto_sg_level: bool,
    /// Уровень воды в парогенераторах (% от номинального зеркала испарения, норма 50%)
    pub sg_level_pct: f64,
    /// Давление свежего пара во 2-м контуре (МПа, номинал 6.9 МПа)
    pub steam_pressure_mpa: f64,
    /// Температура пара в ПГ (°C)
    pub steam_temp_c: f64,
    /// Теплопередача из 1-го контура во 2-й через трубки 4 ПГ (МВт)
    pub sg_heat_transfer_mw: f64,
    /// Течь трубок парогенератора из 1-го во 2-й контур (0.0 .. 1.0)
    pub sg_tube_leak: f64,
    /// БРУ-К (быстродействующая редукционная установка сброса пара в конденсатор, 0.0 .. 1.0)
    pub bru_k_valve: f64,
    /// БРУ-А (аварийный сброс пара в атмосферу с шумом и клубами пара в 3D, 0.0 .. 1.0)
    pub bru_a_valve: f64,
    /// Автомат сброса пара БРУ-К при превышении давления > 7.25 МПа
    pub auto_steam_dump: bool,

    /// Стопорно-регулирующий клапан паровой турбины К-1200 (0.0 .. 1.0)
    pub turbine_valve: f64,
    /// Авторегулятор оборотов и мощности турбины (ЭГСР)
    pub auto_turbine_governor: bool,
    /// Аварийный автомат безопасности турбины (стоп-клапан закрыт при разносе/вибрации)
    pub turbine_tripped: bool,
    /// Обороты ротора турбогенератора (об/мин, синхронные = 3000.0 об/мин = 50.0 Гц)
    pub turbine_rpm: f64,
    /// Вибрация подшипников турбоагрегата (мм/с, критический резонанс в зоне 1380..1620 об/мин!)
    pub turbine_vibration_mms: f64,
    /// Исправность лопаток и валопровода турбины (0.0 .. 1.0)
    pub turbine_health: f64,

    /// Циркуляционные насосы градирен (ЦН-1, ЦН-2) для охлаждения конденсатора
    pub condenser_pumps: [bool; 2],
    /// Абсолютное давление в конденсаторе (кПа, глубокий вакуум = 4.5 кПа, срыв вакуума > 22 кПа)
    pub condenser_vacuum_kpa: f64,
    /// Температура воды в чашах градирен (°C)
    pub cooling_tower_temp_c: f64,
    /// Интенсивность парового факела над градирнями (0.0 .. 1.0, управляет 3D-облаками!)
    pub cooling_plume_intensity: f64,

    // --- ГЕНЕРАТОР, СИНХРОНОСКОП, ЭНЕРГОСЕТЬ 500 кВ И ДИЗЕЛЬ-ГЕНЕРАТОРЫ ---
    /// Возбуждение ротора синхронного генератора включено
    pub generator_excitation: bool,
    /// Главный выключатель генератора 500 кВ (ГВГ) замкнут на энергосистему
    pub grid_breaker_closed: bool,
    /// Разность фаз между генератором и энергосистемой (-180° .. +180°) на синхроноскопе
    pub sync_phase_deg: f64,
    /// Частота внешней энергосистемы (Гц, ~50.00 Гц)
    pub grid_freq_hz: f64,
    /// Внешняя высоковольтная сеть 500 кВ исправна (false = обрыв ЛЭП / внешнее обесточивание!)
    pub external_grid_available: bool,
    /// Выдаваемая в сеть электрическая мощность (МВт_эл)
    pub electric_power_mw: f64,
    /// Потребление собственных нужд станции (ГЦН, ПЭН, КД, САОЗ, вентиляция), МВт_эл
    pub house_load_mw: f64,
    /// Индикатор высоковольтной дуги / удара при несинхронном включении (таймер с секундами для 3D вспышек)
    pub grid_arc_flash_timer: f64,

    /// Резервные дизель-генераторы РДГ-1 и РДГ-2 (по 6.3 МВт каждый для аварийных шин)
    pub diesel_enabled: [bool; 2],
    pub diesel_running: [bool; 2],
    pub diesel_start_progress: [f64; 2],
    pub diesel_fuel_pct: f64,
    pub diesel_health: [f64; 2],
    /// Автозапуск РДГ при потере собственных нужд (АВР)
    pub auto_diesel_avr: bool,
    /// Заряд аккумуляторных батарей оперативного постоянного тока 220 В (БЩУ и приборы!)
    pub battery_charge_pct: f64,
    /// Наличие переменного напряжения 6 кВ на шинах собственных нужд
    pub ac_bus_powered: bool,

    // --- ДАТЧИКИ, РЕМОНТ, ЭКОНОМИКА И ИГРОВАЯ СТАТИСТИКА ---
    /// Погрешность/шум канала датчиков А (калибровка снижает дрейф до 0)
    pub sensor_drift: f64,
    /// Диспетчерское задание мощности от энергосистемы (МВт_эл)
    pub grid_demand_mw: f64,
    /// Автоматическая смена диспетчерского графика
    pub dynamic_grid_schedule: bool,
    /// Накопленная выработка электроэнергии (МВт·ч)
    pub total_energy_mwh: f64,
    /// Баланс бюджета энергоблока (тыс. кредитов / руб.)
    pub budget_kcredits: f64,
    /// Научно-инженерный рейтинг смены (очки СИУР)
    pub operator_score: f64,
    /// Подавление звуковой сирены оператором («Квитирование звука»)
    pub alarm_horn_silenced: bool,

    pub alarms: AlarmFlags,
    pub difficulty: FailureDifficulty,
    pub event_log: VecDeque<EventLogEntry>,
    pub history: VecDeque<TelemetrySample>,
    #[serde(skip)]
    pub sample_accum_s: f64,
    #[serde(skip)]
    pub prev_flux: f64,
}

impl Default for PlantSimulation {
    fn default() -> Self {
        Self::new_nominal_100pct()
    }
}

impl PlantSimulation {
    /// Создание гексагональной сетки из 37 ТВС (центр + 3 концентрических шестиугольных кольца: 1 + 6 + 12 + 18 = 37)
    pub fn build_hex_assemblies(t_cool: f64, t_fuel: f64, flux: f64) -> Vec<FuelAssembly> {
        let mut list = Vec::with_capacity(NUM_ASSEMBLIES);
        let mut idx = 0usize;
        for q in -3i32..=3 {
            for r in -3i32..=3 {
                let s = -q - r;
                let ring = q.abs().max(r.abs()).max(s.abs());
                if ring <= 3 {
                    // Радиальный профиль функции Бесселя J_0 с профилированием обогащения ВВЭР
                    let radial_peaking = match ring {
                        0 => 1.24,
                        1 => 1.18,
                        2 => 1.04,
                        _ => 0.84,
                    };
                    // Распределение 4 групп СУЗ по симметричным позициям зоны:
                    // Группа 4 (рабочая АРМ): центр + внутренние углы
                    // Группы 1, 2, 3 (АЗ / компенсация): кольца 1, 2 и часть кольца 3
                    let rod_group = if ring == 0 || (ring == 2 && (q == 0 || r == 0 || s == 0)) {
                        Some(3) // Группа №4 (рабочая, индекс 3)
                    } else if ring == 1 {
                        Some(0) // Группа №1
                    } else if ring == 2 {
                        Some(1) // Группа №2
                    } else if (q - r).rem_euclid(3) == 0 {
                        Some(2) // Группа №3
                    } else {
                        None
                    };

                    let local_f = flux * radial_peaking;
                    let tf = t_cool + (t_fuel - t_cool) * radial_peaking;
                    let tc = t_cool + (tf - t_cool) * 0.14;
                    list.push(FuelAssembly {
                        index: idx,
                        q,
                        r,
                        radial_peaking,
                        rod_group,
                        local_flux: local_f,
                        t_fuel: tf,
                        t_clad: tc,
                        zr_oxidation: 0.0,
                        damage: 0.0,
                    });
                    idx += 1;
                }
            }
        }
        list
    }

    /// Номинальный энергетический режим 100% (3200 МВт_тепл / 1200 МВт_эл), полностью сбалансированный стационар!
    pub fn new_nominal_100pct() -> Self {
        let mut precursors = [0.0; DELAYED_GROUPS];
        for i in 0..DELAYED_GROUPS {
            precursors[i] = BETA_I[i] / (PROMPT_LIFETIME * LAMBDA_I[i]);
        }

        // На номинале группы 1-3 полностью извлечены (0.0), рабочая группа 4 погружена на 22%,
        // концентрация бора подобрана точно под нулевой баланс реактивности при равновесном ксеноне!
        let mut sim = Self {
            scenario_id: "nominal_shift".to_string(),
            scenario_title: "Штатная смена: ВВЭР-1200 (Номинал 100%)".to_string(),
            sim_time_s: 0.0,
            state: ReactorState::PowerOperation,

            neutron_flux: 1.0,
            precursors,
            power_rate_pct_s: 0.0,
            decay_heat_fraction: [0.025, 0.022, 0.018], // Суммарно 6.5% остаточного тепла в равновесии
            thermal_power_mw: NOMINAL_THERMAL_MW,

            rod_insertion: [0.0, 0.0, 0.0, 0.22],
            rod_target: [0.0, 0.0, 0.0, 0.22],
            rod_jammed: [false; ROD_GROUPS],
            auto_rod_pilot: true,
            auto_power_setpoint_mw: NOMINAL_THERMAL_MW,
            az5_cover_open: false,
            scram_latched: false,

            rho_rods_pcm: 0.0,
            rho_doppler_pcm: 0.0,
            rho_moderator_pcm: 0.0,
            rho_void_pcm: 0.0,
            rho_boron_pcm: 0.0,
            rho_xenon_pcm: -2850.0,
            rho_total_pcm: 0.0,

            boron_ppm: 615.0,
            boron_inject_valve: 0.0,
            water_dilute_valve: 0.0,
            iodine_135: 1.0,
            xenon_135: 1.0,
            fuel_burnup_efpd: 142.5,

            assemblies: Self::build_hex_assemblies(312.0, 745.0, 1.0),
            t_core_in: 296.0,
            t_core_out: 328.0,
            t_coolant_avg: 312.0,
            t_fuel_avg: 745.0,
            t_fuel_max: 880.0,
            t_clad_max: 348.0,
            core_void_fraction: 0.0,
            subcooling_margin_c: 20.5,

            primary_pressure_mpa: 16.2,
            primary_inventory: 1.0,
            pressurizer_level_pct: 60.0,
            pressurizer_temp_c: 348.2,
            pressurizer_heaters: 0.32,
            pressurizer_spray: 0.0,
            auto_pressurizer: true,
            porv_command_open: false,
            porv_stuck_open: false,
            porv_actual_open: 0.0,
            loca_break_size: 0.0,

            pumps: [
                PrimaryPump::new(1),
                PrimaryPump::new(2),
                PrimaryPump::new(3),
                PrimaryPump::new(4),
            ],
            coolant_flow_pct: 100.0,

            eccs_pumps_on: false,
            eccs_auto: true,
            eccs_accumulator_water: 1.0,
            eccs_flow_kgs: 0.0,
            containment_pressure_kpa: 101.3,
            containment_temp_c: 34.0,
            containment_h2_pct: 0.02,
            containment_sprinklers_on: false,
            h2_recombiners_on: true,
            dose_rate_usvh: 0.18,
            containment_integrity: 1.0,

            feedwater_pumps: [true, true],
            aux_feedwater_pump: false,
            feedwater_valve: 0.68,
            auto_sg_level: true,
            sg_level_pct: 50.0,
            steam_pressure_mpa: 6.90,
            steam_temp_c: 284.8,
            sg_heat_transfer_mw: NOMINAL_THERMAL_MW,
            sg_tube_leak: 0.0,
            bru_k_valve: 0.0,
            bru_a_valve: 0.0,
            auto_steam_dump: true,

            turbine_valve: 0.78,
            auto_turbine_governor: true,
            turbine_tripped: false,
            turbine_rpm: 3000.0,
            turbine_vibration_mms: 1.85,
            turbine_health: 1.0,

            condenser_pumps: [true, true],
            condenser_vacuum_kpa: 4.8,
            cooling_tower_temp_c: 27.5,
            cooling_plume_intensity: 0.82,

            generator_excitation: true,
            grid_breaker_closed: true,
            sync_phase_deg: 0.0,
            grid_freq_hz: 50.0,
            external_grid_available: true,
            electric_power_mw: 1196.0,
            house_load_mw: 64.0,
            grid_arc_flash_timer: 0.0,

            diesel_enabled: [false, false],
            diesel_running: [false, false],
            diesel_start_progress: [0.0, 0.0],
            diesel_fuel_pct: 100.0,
            diesel_health: [1.0, 1.0],
            auto_diesel_avr: true,
            battery_charge_pct: 100.0,
            ac_bus_powered: true,

            sensor_drift: 0.0,
            grid_demand_mw: 1200.0,
            dynamic_grid_schedule: true,
            total_energy_mwh: 0.0,
            budget_kcredits: 250.0,
            operator_score: 1000.0,
            alarm_horn_silenced: false,

            alarms: AlarmFlags::default(),
            difficulty: FailureDifficulty::Engineering,
            event_log: VecDeque::with_capacity(150),
            history: VecDeque::with_capacity(HISTORY_LEN + 4),
            sample_accum_s: 0.0,
            prev_flux: 1.0,
        };

        // Точная автокалибровка концентрации бора для идеального стационара rho_total = 0.0 pcm на старте
        sim.recompute_reactivity_components();
        let residual_pcm = sim.rho_total_pcm;
        // Чувствительность к бору: -8.5 pcm / ppm
        sim.boron_ppm = (sim.boron_ppm + residual_pcm / 8.5).clamp(0.0, 2500.0);
        sim.recompute_reactivity_components();
        sim.push_log(
            LogSeverity::Info,
            "Приёмка смены СИУР завершена. Энергоблок ВВЭР-1200 на номинальной мощности 100%.",
        );
        sim.record_history_sample();
        sim
    }

    pub fn push_log(&mut self, severity: LogSeverity, msg: impl Into<String>) {
        if self.event_log.len() >= 140 {
            self.event_log.pop_front();
        }
        self.event_log.push_back(EventLogEntry {
            sim_time_s: self.sim_time_s,
            severity,
            message: msg.into(),
        });
        if matches!(severity, LogSeverity::Alarm | LogSeverity::Critical) {
            self.alarm_horn_silenced = false;
        }
    }

    /// Температура насыщения воды по давлению P (МПа), точная аппроксимация таблиц ИФС-97 для 0.1 .. 25 МПа
    pub fn saturation_temp_c(pressure_mpa: f64) -> f64 {
        let p = pressure_mpa.clamp(0.05, 25.0);
        // Классическая инженерная формула ЦКТИ: T_sat(°C) ≈ 179.88 * P^0.2375
        179.88 * p.powf(0.2375)
    }

    /// Обратная формула давления насыщения P_sat (МПа) от температуры (°C)
    pub fn saturation_pressure_mpa(temp_c: f64) -> f64 {
        if temp_c <= 99.6 {
            0.1013 * (temp_c / 100.0).max(0.2)
        } else {
            (temp_c / 179.88).powf(1.0 / 0.2375)
        }
    }

    /// Интегральная характеристика эффективности группы стержней СУЗ (S-образная кривая)
    /// z = 0.0 (полностью вверху) -> 1.0 (доступный запас реактивности извлечен)
    /// z = 1.0 (полностью внизу) -> 0.0
    pub fn rod_integral_fraction(insertion: f64) -> f64 {
        let z = insertion.clamp(0.0, 1.0);
        // Интеграл от sin^2(pi * x): x - sin(2*pi*x)/(2*pi)
        let inserted_frac = z - (2.0 * std::f64::consts::PI * z).sin() / (2.0 * std::f64::consts::PI);
        (1.0 - inserted_frac).clamp(0.0, 1.0)
    }

    /// Полный расчет всех компонент баланса реактивности в pcm (10^-5 dk/k)
    pub fn recompute_reactivity_components(&mut self) {
        // 1. Запас избыточной реактивности свежей/рабочей активной зоны (в холодном бесксеноновом состоянии без бора):
        // +11400 pcm. Стержни СУЗ имеют суммарный вес 9900 pcm (группы 1-3 по 2800 pcm, рабочая гр.4 = 1500 pcm).
        let group_worths_pcm = [2800.0, 2800.0, 2800.0, 1500.0];
        let core_excess_pcm = 11_400.0 - (self.fuel_burnup_efpd - 142.5) * 4.2;

        let mut inserted_neg_worth = 0.0;
        for g in 0..ROD_GROUPS {
            let inserted_shape = 1.0 - Self::rod_integral_fraction(self.rod_insertion[g]);
            inserted_neg_worth += group_worths_pcm[g] * inserted_shape;
        }
        // Эффективный вклад запаса зоны за вычетом введенных поглотителей СУЗ
        self.rho_rods_pcm = core_excess_pcm - inserted_neg_worth;

        // 2. Эффект Доплера на резонансном поглощении U-238: отрицательный!
        // Опорная температура топлива 20 °C (293.15 K)
        let t_fuel_k = (self.t_fuel_avg + 273.15).max(290.0);
        let t_ref_k = 293.15_f64;
        // Коэффициент Доплера ~ -135 pcm / (sqrt(K) - sqrt(K_0)) -> около -2150 pcm на номинале 745 °C
        self.rho_doppler_pcm = -145.0 * (t_fuel_k.sqrt() - t_ref_k.sqrt());

        // 3. Температурный эффект замедлителя (воды 1-го контура): в ВВЭР с рабочей концентрацией бора отрицательный!
        let alpha_mod = -11.5 + (self.boron_ppm - 1400.0).max(0.0) * 0.004;
        self.rho_moderator_pcm = alpha_mod * (self.t_coolant_avg - 20.0) * 0.38;

        // 4. Паровой (пустотный) эффект реактивности ВВЭР: сильно отрицательный (вода — замедлитель!),
        // при вскипании замедление падает, но теплообмен резко ухудшается!
        self.rho_void_pcm = -9500.0 * self.core_void_fraction;

        // 5. Борная кислота H3BO3 в теплоносителе: -8.5 pcm на 1 ppm
        self.rho_boron_pcm = -8.5 * self.boron_ppm;

        // 6. Отравление Ксеноном-135 (на номинальном стационаре xenon_135 = 1.0 -> -2850 pcm; в пике йодной ямы до -5200 pcm!)
        self.rho_xenon_pcm = -2850.0 * self.xenon_135;

        self.rho_total_pcm = self.rho_rods_pcm
            + self.rho_doppler_pcm
            + self.rho_moderator_pcm
            + self.rho_void_pcm
            + self.rho_boron_pcm
            + self.rho_xenon_pcm;
    }

    /// Вызвать аварийную защиту АЗ-5 (SCRAM) вручную или от автоматики безопасности
    pub fn trigger_scram(&mut self, reason: &str) {
        if !self.scram_latched {
            self.scram_latched = true;
            self.auto_rod_pilot = false;
            for g in 0..ROD_GROUPS {
                if !self.rod_jammed[g] {
                    self.rod_target[g] = 1.0;
                }
            }
            if !matches!(self.state, ReactorState::CoreMeltdown | ReactorState::ContainmentBreach) {
                self.state = ReactorState::ScramEmergency;
            }
            self.push_log(
                LogSeverity::Critical,
                format!("СРАБОТАЛА АЗ-5 (SCRAM): {}! Сброс всех незаклинивших групп СУЗ.", reason),
            );
        }
    }

    /// Сброс фиксации АЗ-5 (разрешается оператором после устранения первопричины для повторного пуска)
    pub fn reset_scram(&mut self) {
        if self.scram_latched {
            self.scram_latched = false;
            self.push_log(
                LogSeverity::Info,
                "Цепи АЗ-5 деблокированы оператором. Приводы ШЭМ готовы к подъёму групп СУЗ.",
            );
        }
    }

    /// Попытка замыкания Главного Выключателя Генератора (ГВГ 500 кВ) на сеть по синхроноскопу!
    pub fn attempt_close_grid_breaker(&mut self) {
        if self.grid_breaker_closed {
            self.grid_breaker_closed = false;
            self.electric_power_mw = 0.0;
            self.push_log(
                LogSeverity::Warning,
                "Главный выключатель генератора 500 кВ ОТКЛЮЧЕН оператором. Сброс электрической нагрузки!",
            );
            return;
        }

        if !self.external_grid_available {
            self.push_log(
                LogSeverity::Alarm,
                "Невозможно включить ГВГ: внешняя сеть 500 кВ обесточена (обрыв ЛЭП)!",
            );
            return;
        }
        if !self.generator_excitation || self.turbine_tripped {
            self.push_log(
                LogSeverity::Warning,
                "Отказ включения ГВГ: нет возбуждения генератора или закрыт стоп-клапан турбины!",
            );
            return;
        }

        let gen_freq = self.turbine_rpm / 60.0;
        let df = (gen_freq - self.grid_freq_hz).abs();
        let dphase = self.sync_phase_deg.abs();

        if df <= 0.22 && dphase <= 18.0 {
            self.grid_breaker_closed = true;
            self.sync_phase_deg = 0.0;
            self.turbine_rpm = self.grid_freq_hz * 60.0;
            self.operator_score += 75.0;
            self.push_log(
                LogSeverity::Info,
                format!(
                    "ТОЧНАЯ СИНХРОНИЗАЦИЯ С СЕТЬЮ 500 кВ! Δf = {:.2} Гц, Δφ = {:.1}°. Генератор в сети!",
                    df, dphase
                ),
            );
        } else {
            // Несинхронное включение! Электродинамический удар по валу и дуга на ОРУ!
            self.grid_arc_flash_timer = 2.4;
            self.turbine_vibration_mms = (self.turbine_vibration_mms + 9.5).min(25.0);
            self.turbine_health = (self.turbine_health - 0.24).max(0.0);
            self.operator_score -= 120.0;
            self.push_log(
                LogSeverity::Critical,
                format!(
                    "НЕСИНХРОННОЕ ВКЛЮЧЕНИЕ ГВГ (Δf={:.2} Гц, Δφ={:.0}°)! Электродинамический удар, дуга на ОРУ, сработала защита генератора!",
                    df, dphase
                ),
            );
            if self.turbine_health < 0.45 {
                self.turbine_tripped = true;
            }
        }
    }

    /// Отправить ремонтную бригаду на выбранный узел (ГЦН, турбина, заклинивший ИПУ КД, привод СУЗ, дизель)
    pub fn dispatch_repair_all_damaged(&mut self) -> bool {
        let repair_cost = 35.0;
        if self.budget_kcredits < repair_cost {
            self.push_log(
                LogSeverity::Warning,
                "Недостаточно средств ремонтного фонда (требуется 35 тыс. кр.)!",
            );
            return false;
        }

        let mut any_repaired = false;
        for pump in &mut self.pumps {
            if pump.health < 0.96 || pump.tripped {
                pump.under_repair = true;
                pump.tripped = false;
                any_repaired = true;
            }
        }
        if self.porv_stuck_open {
            self.porv_stuck_open = false;
            any_repaired = true;
            self.push_log(
                LogSeverity::Info,
                "Аварийная бригада перекрыла блочный отсечной клапан перед заклинившим ИПУ КД!",
            );
        }
        for g in 0..ROD_GROUPS {
            if self.rod_jammed[g] {
                self.rod_jammed[g] = false;
                any_repaired = true;
                self.push_log(
                    LogSeverity::Info,
                    format!("Электромеханики расклинили штангу привода ШЭМ группы СУЗ №{}!", g + 1),
                );
            }
        }
        if self.turbine_health < 0.98 || self.turbine_tripped {
            self.turbine_health = (self.turbine_health + 0.35).min(1.0);
            self.turbine_tripped = false;
            any_repaired = true;
        }
        for d in 0..2 {
            if self.diesel_health[d] < 0.98 {
                self.diesel_health[d] = 1.0;
                any_repaired = true;
            }
        }
        if self.loca_break_size > 0.0 && self.loca_break_size <= 0.25 {
            self.loca_break_size = (self.loca_break_size - 0.12).max(0.0);
            any_repaired = true;
            self.push_log(
                LogSeverity::Info,
                "Гидроизоляционный хомут установлен на малую течь патрубка 1-го контура.",
            );
        }
        if self.sg_tube_leak > 0.0 {
            self.sg_tube_leak = 0.0;
            any_repaired = true;
            self.push_log(
                LogSeverity::Info,
                "Дефектные теплообменные трубки ПГ заглушены дистанционным манипулятором.",
            );
        }

        if any_repaired {
            self.budget_kcredits -= repair_cost;
            self.sensor_drift = 0.0;
            self.push_log(
                LogSeverity::Info,
                "Ремонтные бригады приступили к восстановлению узлов и калибровке датчиков (-35 тыс. кр.).",
            );
        }
        any_repaired
    }

    /// Главный шаг интегрирования всех взаимосвязанных физических систем на dt_total секунд
    pub fn step(&mut self, dt_total: f64) {
        if dt_total <= 0.0 {
            return;
        }
        let clamped_dt = dt_total.min(1.0);
        // Разбиваем на мелкие подшаги по 5 мс для безусловной устойчивости ОДУ жесткой нейтронной кинетики
        let substeps = ((clamped_dt / 0.005).ceil() as usize).max(1);
        let dt = clamped_dt / (substeps as f64);

        for _ in 0..substeps {
            self.step_sub(dt);
        }

        self.update_alarms_and_protections(clamped_dt);
        self.inject_stochastic_wear_and_faults(clamped_dt);

        self.sample_accum_s += clamped_dt;
        if self.sample_accum_s >= 1.0 {
            self.sample_accum_s = 0.0;
            self.record_history_sample();
        }
    }

    fn step_sub(&mut self, dt: f64) {
        self.sim_time_s += dt;
        if self.grid_arc_flash_timer > 0.0 {
            self.grid_arc_flash_timer = (self.grid_arc_flash_timer - dt).max(0.0);
        }

        // =====================================================================
        // 1. ЭЛЕКТРОСНАБЖЕНИЕ СОБСТВЕННЫХ НУЖД (СН 6 кВ), АВР И ДИЗЕЛЬ-ГЕНЕРАТОРЫ
        // =====================================================================
        let grid_powers_house = self.external_grid_available;
        let gen_powers_house = self.generator_excitation && self.turbine_rpm > 2820.0 && !self.turbine_tripped;

        // Автоматический ввод резерва (АВР) запускает РДГ при потере питания шин СН
        if self.auto_diesel_avr && !grid_powers_house && !gen_powers_house {
            self.diesel_enabled[0] = true;
            self.diesel_enabled[1] = true;
        }

        let mut diesel_capacity_mw = 0.0;
        for d in 0..2 {
            if self.diesel_enabled[d] && self.diesel_fuel_pct > 0.01 && self.diesel_health[d] > 0.25 {
                // Время разворачивания дизеля РДГ ~ 7.5 секунд
                self.diesel_start_progress[d] = (self.diesel_start_progress[d] + dt / 7.5).min(1.0);
                if self.diesel_start_progress[d] >= 1.0 {
                    self.diesel_running[d] = true;
                    diesel_capacity_mw += 6.5 * self.diesel_health[d];
                    self.diesel_fuel_pct = (self.diesel_fuel_pct - dt * 0.0045).max(0.0);
                }
            } else {
                self.diesel_running[d] = false;
                self.diesel_start_progress[d] = (self.diesel_start_progress[d] - dt * 0.35).max(0.0);
            }
        }

        self.ac_bus_powered = grid_powers_house || gen_powers_house || diesel_capacity_mw >= 4.5;
        let full_power_bus = grid_powers_house || gen_powers_house;

        if self.ac_bus_powered {
            self.battery_charge_pct = (self.battery_charge_pct + dt * 0.15).min(100.0);
        } else {
            // Разряд аккумуляторных батарей 220 В в режиме полного обесточивания (Station Blackout)
            self.battery_charge_pct = (self.battery_charge_pct - dt * 0.055).max(0.0);
        }

        // =====================================================================
        // 2. ПРИВОДЫ СТЕРЖНЕЙ СУЗ, АРМ И БОРНОЕ РЕГУЛИРОВАНИЕ
        // =====================================================================
        if self.auto_rod_pilot && !self.scram_latched && self.battery_charge_pct > 2.0 {
            // ПИ-регулятор рабочей группы №4 (индекс 3) по отклонению мощности и скорости разгона
            let power_err_frac = (self.auto_power_setpoint_mw - self.thermal_power_mw) / NOMINAL_THERMAL_MW;
            let rate_damp = self.power_rate_pct_s * 0.025;
            let delta_target = (-power_err_frac * 0.16 + rate_damp) * dt;
            self.rod_target[3] = (self.rod_target[3] + delta_target).clamp(0.03, 0.95);
        }

        for g in 0..ROD_GROUPS {
            if self.rod_jammed[g] {
                continue;
            }
            if self.scram_latched {
                // Гравитационное падение поглотителей при обесточивании электромагнитов АЗ-5 (~2.8 с до низа!)
                let drop_speed = 0.38;
                self.rod_insertion[g] = (self.rod_insertion[g] + drop_speed * dt).min(1.0);
            } else if self.ac_bus_powered || self.battery_charge_pct > 5.0 {
                // Штатная скорость шагового электромагнитного привода ШЭМ-3 (~2 см/с -> ~0.018 доли/с)
                let diff = self.rod_target[g].clamp(0.0, 1.0) - self.rod_insertion[g];
                let max_step = 0.028 * dt;
                self.rod_insertion[g] += diff.clamp(-max_step, max_step);
            }
        }

        // Борный узел подпитки-продувки (работает при наличии питания СН)
        if self.ac_bus_powered {
            let b_in = self.boron_inject_valve.clamp(0.0, 1.0) * 6.5 * dt;
            let b_dil = self.water_dilute_valve.clamp(0.0, 1.0) * 4.8 * (self.boron_ppm / 800.0).max(0.15) * dt;
            self.boron_ppm = (self.boron_ppm + b_in - b_dil).clamp(0.0, 2600.0);
        }

        // =====================================================================
        // 3. ТОЧЕЧНАЯ КИНЕТИКА РЕАКТОРА (6 ГРУПП ЗАПАЗДЫВАЮЩИХ НЕЙТРОНОВ)
        // =====================================================================
        self.recompute_reactivity_components();
        let rho = self.rho_total_pcm * 1.0e-5; // перевод pcm -> dk/k

        // Сумма распадов предшественников sum(lambda_i * c_i)
        let mut delayed_source = 0.0;
        for i in 0..DELAYED_GROUPS {
            delayed_source += LAMBDA_I[i] * self.precursors[i];
        }
        // Пусковой бериллий-сурьмяный источник нейтронов S_0 (позволяет поднимать мощность с 10^-7 при пуске!)
        let ext_source = 1.8e-4;

        // Полунеявная схема для жесткого уравнения мгновенных нейтронов:
        // (n_new - n_old)/dt = ((rho - beta)/Lambda) * n_new + delayed_source + ext_source
        // При скачке выше мгновенной критичности ограничиваем эффективный инкремент физическим тепловым развалом
        let alpha_prompt = (rho - BETA_TOTAL) / PROMPT_LIFETIME;
        let denom = (1.0 - dt * alpha_prompt).max(0.08);
        let n_old = self.neutron_flux;
        let n_new = ((n_old + dt * (delayed_source + ext_source)) / denom).clamp(1.0e-8, 12.0);
        self.neutron_flux = n_new;

        // Обновление 6 групп предшественников по аналитико-экспоненциальному / полунеявному шагу
        for i in 0..DELAYED_GROUPS {
            let prod = (BETA_I[i] / PROMPT_LIFETIME) * self.neutron_flux;
            self.precursors[i] = ((self.precursors[i] + dt * prod) / (1.0 + dt * LAMBDA_I[i])).max(0.0);
        }

        // Скорость разгона реактора (% от номинала в секунду)
        let raw_rate = ((n_new - self.prev_flux) / dt.max(1e-6)) * 100.0;
        self.power_rate_pct_s = self.power_rate_pct_s * 0.90 + raw_rate * 0.10;
        self.prev_flux = n_new;

        // Динамика остаточного тепловыделения продуктов деления (3 экспоненциальные группы с постоянными 8с, 90с, 1400с)
        let decay_targets = [0.025 * n_new, 0.022 * n_new, 0.018 * n_new];
        let decay_taus = [8.0, 95.0, 1400.0];
        for k in 0..3 {
            self.decay_heat_fraction[k] += (decay_targets[k] - self.decay_heat_fraction[k]) * (dt / decay_taus[k]);
        }
        let total_decay_frac: f64 = self.decay_heat_fraction.iter().sum();

        // Выгорание топлива и динамика Йода-135 / Ксенона-135
        // В симуляторе ускоряем масштаб ксеноновых процессов в 18 раз относительно астрономических суток,
        // чтобы оператор реально ощущал йодную яму и выгорание ксенона в рамках игровой смены!
        let xe_time_accel = 18.0;
        let lambda_i = 2.87e-5 * xe_time_accel; // T_1/2(I-135) = 6.57 ч
        let lambda_x = 2.09e-5 * xe_time_accel; // T_1/2(Xe-135) = 9.14 ч
        let sigma_phi_nom = 3.15e-5 * xe_time_accel; // сечение выгорания Xe-135 потоком нейтронов на номинале

        // При n=1, I=1: dI/dt = lambda_i*(n - I)
        let di = lambda_i * (self.neutron_flux - self.iodine_135);
        self.iodine_135 = (self.iodine_135 + di * dt).clamp(0.0, 4.0);

        // На стационаре n=1, I=1, X=1: рождение = (lambda_x + sigma_phi_nom) * (0.05*n + 0.95*I)
        let xe_prod = (lambda_x + sigma_phi_nom) * (0.05 * self.neutron_flux + 0.95 * self.iodine_135);
        let xe_loss = (lambda_x + sigma_phi_nom * self.neutron_flux) * self.xenon_135;
        self.xenon_135 = (self.xenon_135 + (xe_prod - xe_loss) * dt).clamp(0.0, 3.2);

        self.fuel_burnup_efpd += (self.neutron_flux * dt) / 86_400.0;

        // =====================================================================
        // 4. ГЛАВНЫЕ ЦИРКУЛЯЦИОННЫЕ НАСОСЫ (ГЦН-1..4) И КАВИТАЦИЯ
        // =====================================================================
        let t_sat_primary = Self::saturation_temp_c(self.primary_pressure_mpa);
        self.subcooling_margin_c = t_sat_primary - self.t_core_out;

        let mut total_pump_flow = 0.0;
        let mut pump_elec_mw = 0.0;
        for pump in &mut self.pumps {
            if pump.under_repair {
                pump.health = (pump.health + dt * 0.035).min(1.0);
                if pump.health >= 0.995 {
                    pump.under_repair = false;
                }
            }
            // ГЦН питаются от мощной шины 6 кВ (на одном слабом дизеле 4 ГЦН по 6 МВт не тянут, идет только естественная циркуляция + маломощный расхолаживающий проток!)
            let target_spd = if pump.enabled && !pump.tripped && full_power_bus && pump.health > 0.15 {
                pump.speed_setpoint.clamp(0.0, 1.0) * pump.health.sqrt()
            } else {
                0.0
            };
            // Выбег тяжелого маховика ГЦН ВВЭР-1200 (~18 секунд постоянная инерции!)
            let tau_inertia = if target_spd > pump.speed_actual { 5.5 } else { 14.0 };
            pump.speed_actual += (target_spd - pump.speed_actual) * (dt / tau_inertia);

            // Проверка кавитации: если запас до кипения мал или мала масса воды, насос хватает пар!
            let low_npsh = (8.0 - self.subcooling_margin_c).max(0.0) / 14.0
                + (0.82 - self.primary_inventory).max(0.0) * 1.8;
            pump.cavitation = (low_npsh * pump.speed_actual).clamp(0.0, 1.0);

            // Кавитация бьет по рабочему колесу, вызывает вибрацию и разрушает подшипники
            let target_vib = 0.8 + pump.speed_actual * 1.4 + pump.cavitation * 13.5 + (1.0 - pump.health) * 6.5;
            pump.vibration_mms += (target_vib - pump.vibration_mms) * (dt * 1.8).min(1.0);
            let target_btemp = 38.0 + pump.speed_actual * 22.0 + pump.cavitation * 48.0 + (1.0 - pump.health) * 35.0;
            pump.bearing_temp += (target_btemp - pump.bearing_temp) * (dt * 0.25).min(1.0);

            if pump.cavitation > 0.35 {
                pump.health = (pump.health - pump.cavitation * 0.008 * dt).max(0.0);
            }
            if pump.vibration_mms > 14.5 || pump.bearing_temp > 118.0 || pump.health <= 0.12 {
                pump.tripped = true;
            }

            let effective_flow = pump.speed_actual * (1.0 - 0.65 * pump.cavitation);
            total_pump_flow += effective_flow * 25.0; // 4 насоса по 25% = 100%
            pump_elec_mw += pump.speed_actual.powi(3) * 6.2;
        }

        // Естественная термосифонная циркуляция (ЕЦ) за счет перепада плотностей между активной зоной и ПГ (~4.5 .. 7.5%)
        let nat_circ_pct = ((self.t_core_out - self.t_core_in).max(1.0) * 0.16 * self.primary_inventory).clamp(1.2, 8.5);
        self.coolant_flow_pct = (total_pump_flow + nat_circ_pct * (1.0 - total_pump_flow / 100.0).max(0.0))
            * self.primary_inventory.clamp(0.08, 1.05);

        // =====================================================================
        // 5. ТЕПЛОФИЗИКА АКТИВНОЙ ЗОНЫ (37 ТВС), ПАРОЦИРКОНИЕВАЯ РЕАКЦИЯ И ВОДОРОД
        // =====================================================================
        let fission_mw = NOMINAL_THERMAL_MW * self.neutron_flux * 0.935;
        let decay_mw = NOMINAL_THERMAL_MW * total_decay_frac;
        let base_nuclear_mw = fission_mw + decay_mw;

        // Кризис теплообмена и коэффициент теплоотдачи от оболочки твэлов к воде
        let flow_factor = (self.coolant_flow_pct / 100.0).clamp(0.03, 1.25);
        let uncovered_core = (0.68 - self.primary_inventory).max(0.0) / 0.45;
        let dryout_penalty = (1.0 - 0.78 * self.core_void_fraction - 0.85 * uncovered_core.min(1.0)).clamp(0.04, 1.0);

        let mut sum_tf = 0.0;
        let mut max_tf = 0.0_f64;
        let mut max_tc = 0.0_f64;
        let mut exotherm_zr_mw = 0.0;
        let mut h2_gen_rate_pct_s = 0.0;
        let mut max_damage = 0.0_f64;

        for asm in &mut self.assemblies {
            // Локальная депрессия потока, если в данную ТВС погружен поглотитель СУЗ
            let local_rod_mod = if let Some(g) = asm.rod_group {
                1.0 - 0.34 * self.rod_insertion[g]
            } else {
                1.04
            };
            asm.local_flux = self.neutron_flux * asm.radial_peaking * local_rod_mod;

            let asm_power_mw = (base_nuclear_mw / (NUM_ASSEMBLIES as f64)) * asm.radial_peaking * local_rod_mod;

            // Теплопередача таблетка UO2 -> оболочка Zr -> теплоноситель
            // На номинале (asm_power ~ 86.5 МВт): T_cool ~ 312, T_clad ~ 346, T_fuel ~ 745
            let ua_fuel_clad = 0.215; // МВт / °C на одну ТВС
            let ua_clad_cool = 2.65 * flow_factor.powf(0.8) * dryout_penalty; // МВт / °C

            let q_fuel_to_clad = ua_fuel_clad * (asm.t_fuel - asm.t_clad);
            let q_clad_to_cool = ua_clad_cool * (asm.t_clad - self.t_coolant_avg);

            // Пароциркониевая экзотермическая реакция Бейкера-Юста при T_clad > 900 °C:
            // Zr + 2 H2O -> ZrO2 + 2 H2 + 6.45 МДж/кг_Zr!
            let mut local_zr_mw = 0.0;
            if asm.t_clad > 900.0 && asm.zr_oxidation < 1.0 {
                let rate = 0.00045 * ((asm.t_clad - 900.0) / 220.0).powi(2);
                let d_ox = (rate * dt).min(1.0 - asm.zr_oxidation);
                asm.zr_oxidation += d_ox;
                local_zr_mw = (d_ox / dt.max(1e-6)) * 420.0;
                exotherm_zr_mw += local_zr_mw;
                h2_gen_rate_pct_s += (d_ox / dt.max(1e-6)) * 0.14;
            }

            // Теплоемкость топлива одной ТВС ~ 0.85 МДж/°C, оболочки ~ 0.16 МДж/°C
            asm.t_fuel += ((asm_power_mw - q_fuel_to_clad) / 0.85) * dt;
            asm.t_clad += ((q_fuel_to_clad + local_zr_mw - q_clad_to_cool) / 0.18) * dt;

            asm.t_fuel = asm.t_fuel.clamp(20.0, 3400.0);
            asm.t_clad = asm.t_clad.clamp(20.0, 3100.0);

            // Разгерметизация твэлов (>1200 °C — проектный предел безопасности ВВЭР!) и плавление зоны (>2200 °C)
            if asm.t_clad > 1200.0 {
                let dmg_rate = ((asm.t_clad - 1200.0) / 950.0) * 0.035;
                asm.damage = (asm.damage + dmg_rate * dt).min(1.0);
            }
            max_damage = max_damage.max(asm.damage);
            sum_tf += asm.t_fuel;
            max_tf = max_tf.max(asm.t_fuel);
            max_tc = max_tc.max(asm.t_clad);
        }

        self.t_fuel_avg = sum_tf / (NUM_ASSEMBLIES as f64);
        self.t_fuel_max = max_tf;
        self.t_clad_max = max_tc;
        self.thermal_power_mw = base_nuclear_mw + exotherm_zr_mw;

        // =====================================================================
        // 6. ТЕРМОГИДРАВЛИКА ПЕРВОГО КОНТУРА, КОМПЕНСАТОР ДАВЛЕНИЯ, ТЕЧИ И САОЗ
        // =====================================================================
        // Автомат САОЗ
        if self.eccs_auto && (self.primary_pressure_mpa < 11.2 || self.primary_inventory < 0.78) {
            if !self.eccs_pumps_on && self.ac_bus_powered {
                self.eccs_pumps_on = true;
                self.push_log(
                    LogSeverity::Alarm,
                    "АВТОМАТИКА БЕЗОПАСНОСТИ: Включены насосы САОЗ высокого давления (падение P1 / уровня)!",
                );
            }
        }

        // Расход САОЗ (активные насосы + пассивные гидроемкости при P1 < 5.9 МПа)
        let mut eccs_kgs = 0.0;
        if self.eccs_pumps_on && self.ac_bus_powered {
            let head_factor = ((17.5 - self.primary_pressure_mpa) / 10.0).clamp(0.0, 1.4);
            eccs_kgs += 180.0 * head_factor;
        }
        if self.primary_pressure_mpa < 5.9 && self.eccs_accumulator_water > 0.01 {
            let accum_push = (5.9 - self.primary_pressure_mpa) * 145.0;
            eccs_kgs += accum_push;
            self.eccs_accumulator_water = (self.eccs_accumulator_water - accum_push * 0.00008 * dt).max(0.0);
        }
        self.eccs_flow_kgs = eccs_kgs;
        if eccs_kgs > 1.0 {
            // Вода САОЗ содержит 16 г/кг борной кислоты (~2800 ppm B) для гарантированной подкритичности!
            self.boron_ppm += (2600.0 - self.boron_ppm).max(0.0) * (eccs_kgs / 280_000.0) * dt * 2.5;
        }

        // Клапан ИПУ КД (PORV) + предохранительные клапаны КД (срабатывают при P1 > 18.4 МПа)
        let safety_valve_lift = ((self.primary_pressure_mpa - 18.4) / 1.2).clamp(0.0, 1.0);
        let porv_open = if self.porv_stuck_open || self.porv_command_open {
            1.0
        } else {
            0.0
        };
        self.porv_actual_open = (porv_open * 0.45 + safety_valve_lift).clamp(0.0, 1.0);

        // Потери теплоносителя через ИПУ КД, течь LOCA и течь трубок ПГ
        let p_drive = (self.primary_pressure_mpa - self.containment_pressure_kpa / 1000.0).max(0.05).sqrt();
        let leak_kgs = (self.porv_actual_open * 95.0 + self.loca_break_size * 520.0) * (p_drive / 4.0);
        let sg_leak_kgs = self.sg_tube_leak * 45.0 * ((self.primary_pressure_mpa - self.steam_pressure_mpa).max(0.0).sqrt());

        // Баланс массы воды в 1-м контуре (номинальная масса 280 000 кг)
        let d_mass_kg = (eccs_kgs - leak_kgs - sg_leak_kgs) * dt;
        self.primary_inventory = (self.primary_inventory + d_mass_kg / 280_000.0).clamp(0.06, 1.18);

        // Теплопередача в 4 парогенераторах (ПГ-1..4) зависит от ΔT между 1-м и 2-м контуром, расхода ГЦН и уровня воды в ПГ
        let t_sat_sg = Self::saturation_temp_c(self.steam_pressure_mpa);
        self.steam_temp_c = t_sat_sg;
        let sg_wetted_area = (self.sg_level_pct / 50.0).clamp(0.03, 1.15);
        // На номинале: T_cool_avg = 312.0 °C, T_sat_sg(6.9 МПа) = 284.8 °C -> ΔT = 27.2 °C -> Q_sg = 3200 МВт (UA = 117.6 МВт/°C)
        let ua_sg = 117.6 * (0.22 + 0.78 * flow_factor) * sg_wetted_area;
        self.sg_heat_transfer_mw = (ua_sg * (self.t_coolant_avg - t_sat_sg)).max(-120.0);

        // Охлаждение от впрыска холодной воды САОЗ (T_eccs = 35 °C) и унос энтальпии с течью
        let q_eccs_cool_mw = eccs_kgs * 0.0042 * (self.t_coolant_avg - 35.0);
        let q_leak_cool_mw = leak_kgs * 0.0028 * (self.t_coolant_avg - 100.0).max(0.0);

        // Уравнение энергии теплоносителя 1-го контура (эффективная теплоемкость воды + металла корпуса ~ 980 МДж/°C)
        let c_primary = 980.0 * self.primary_inventory.max(0.20);
        let q_from_core_mw = self.thermal_power_mw * 0.985; // ~всё выделяемое тепло в квазистационаре уходит в воду/пар
        let dt_cool = (q_from_core_mw - self.sg_heat_transfer_mw - q_eccs_cool_mw - q_leak_cool_mw
            + self.pressurizer_heaters * 2.4 * (self.ac_bus_powered as i32 as f64))
            / c_primary;
        self.t_coolant_avg = (self.t_coolant_avg + dt_cool * dt).clamp(22.0, 620.0);

        // Подогрев теплоносителя в зоне ΔT = Q / (G * Cp); на номинале 32 °C (296 -> 328 °C)
        let core_dt = ((self.thermal_power_mw / NOMINAL_THERMAL_MW) / flow_factor.max(0.08) * 32.0).clamp(0.0, 95.0);
        self.t_core_in = self.t_coolant_avg - 0.5 * core_dt;
        self.t_core_out = self.t_coolant_avg + 0.5 * core_dt;

        // Паросодержание (вскипание зоны при превышении температуры насыщения!)
        let superheat = self.t_core_out - Self::saturation_temp_c(self.primary_pressure_mpa);
        let target_void = if superheat > 0.0 {
            (superheat / 28.0).clamp(0.0, 0.92)
        } else {
            0.0
        };
        self.core_void_fraction += (target_void - self.core_void_fraction) * (dt * 1.5).min(1.0);

        // Авторегулятор Компенсатора Давления (КД): ТЭНы и Впрыск поддерживают 16.2 МПа
        if self.auto_pressurizer && self.ac_bus_powered {
            let p_err = 16.2 - self.primary_pressure_mpa;
            self.pressurizer_heaters = (0.32 + p_err * 1.15).clamp(0.0, 1.0);
            self.pressurizer_spray = ((-p_err - 0.18) * 1.35).clamp(0.0, 1.0);
        } else if !self.ac_bus_powered {
            self.pressurizer_heaters = 0.0;
            self.pressurizer_spray = 0.0;
        }

        // Уровень воды в КД: растет при тепловом расширении воды 1-го контура и при вскипании под заклинившим ИПУ КД (эффект TMI-2!)
        let thermal_swell = (self.t_coolant_avg - 312.0) * 0.42;
        let tmi_bubble_swell = if self.porv_actual_open > 0.1 {
            self.core_void_fraction * 52.0
        } else {
            self.core_void_fraction * 14.0
        };
        let target_prz_lvl = ((self.primary_inventory - 1.0) * 145.0 + 60.0 + thermal_swell + tmi_bubble_swell)
            .clamp(0.0, 100.0);
        self.pressurizer_level_pct += (target_prz_lvl - self.pressurizer_level_pct) * (dt * 0.9).min(1.0);

        // Динамика температуры паровой подушки КД и давления 1-го контура P1
        let heater_power = if self.ac_bus_powered { self.pressurizer_heaters * 1.85 } else { 0.0 };
        let spray_cool = self.pressurizer_spray * (flow_factor.min(1.0)) * 3.1;
        let insurge_compress = ((target_prz_lvl - self.pressurizer_level_pct) * 0.25).clamp(-1.5, 2.5);
        let porv_depress = self.porv_actual_open * 3.8 + self.loca_break_size * 14.0;
        self.pressurizer_temp_c = (self.pressurizer_temp_c
            + (heater_power - spray_cool + insurge_compress - porv_depress * 0.65 - 0.58) * dt)
            .clamp(self.t_coolant_avg.min(105.0), 392.0);

        let p_prz = Self::saturation_pressure_mpa(self.pressurizer_temp_c);
        let p_boil_floor = Self::saturation_pressure_mpa(self.t_core_out - 2.0);
        // При полном заполнении КД («жесткий контур» lvl > 96%) давление резко подскакивает от теплового расширения!
        let solid_spike = ((self.pressurizer_level_pct - 95.0).max(0.0)) * 0.65;
        let target_p1 = (p_prz.max(p_boil_floor * 0.96) * self.primary_inventory.powf(0.45) + solid_spike
            - self.loca_break_size * 4.5)
            .clamp(0.12, 26.5);
        self.primary_pressure_mpa += (target_p1 - self.primary_pressure_mpa) * (dt * 1.4).min(1.0);

        // =====================================================================
        // 7. ВТОРОЙ КОНТУР (ПГ, ПИТАТЕЛЬНАЯ ВОДА, БРУ-К / БРУ-А) И ТУРБОАГРЕГАТ
        // =====================================================================
        // Питательные насосы: ПЭН-1/2 требуют полной шины 6 кВ, АПЭН может работать от дизелей РДГ!
        let mut fw_capacity = 0.0;
        if full_power_bus {
            if self.feedwater_pumps[0] {
                fw_capacity += 0.62;
            }
            if self.feedwater_pumps[1] {
                fw_capacity += 0.62;
            }
        }
        if self.aux_feedwater_pump && self.ac_bus_powered {
            fw_capacity += 0.18; // АПЭН рассчитан на отвод остаточного энерговыделения!
        }

        // Расход пара из ПГ: в турбину + БРУ-К + БРУ-А + предохранительные клапаны ПГ (> 8.2 МПа)
        let p2_ratio = (self.steam_pressure_mpa / 6.90).max(0.02);
        if self.auto_steam_dump {
            self.bru_k_valve = ((self.steam_pressure_mpa - 7.22) * 2.2).clamp(0.0, 1.0);
        }
        let sg_sv_open = ((self.steam_pressure_mpa - 8.35) * 1.8).clamp(0.0, 1.0);
        let turbine_eff_valve = if self.turbine_tripped { 0.0 } else { self.turbine_valve.clamp(0.0, 1.0) };
        let condenser_available = (self.condenser_pumps[0] || self.condenser_pumps[1]) && self.condenser_vacuum_kpa < 25.0;
        let bru_k_eff = if condenser_available { self.bru_k_valve } else { 0.0 };

        // Суммарный отбор тепловой мощности паром из 4 ПГ (на номинале при turbine_valve = 0.78 и P2 = 6.9 МПа -> 3200 МВт!)
        let steam_to_turbine_mw = (turbine_eff_valve / 0.78) * p2_ratio * NOMINAL_THERMAL_MW;
        let steam_dump_mw = (bru_k_eff * 0.55 + self.bru_a_valve * 0.45 + sg_sv_open * 0.75) * p2_ratio * NOMINAL_THERMAL_MW;
        let total_steam_out_mw = steam_to_turbine_mw + steam_dump_mw;

        // Авторегулятор уровня в ПГ (3-импульсный регулятор: по уровню + баланс расхода пар/вода)
        if self.auto_sg_level && self.ac_bus_powered {
            let lvl_err = 50.0 - self.sg_level_pct;
            let steam_frac = (total_steam_out_mw / NOMINAL_THERMAL_MW).clamp(0.0, 1.25);
            // При 2 ПЭН (fw_capacity = 1.24) для 100% пара нужно открытие клапана ~ 0.68..0.81
            let ff_valve = if fw_capacity > 0.05 { (steam_frac / fw_capacity) * 0.84 } else { 0.5 };
            self.feedwater_valve = (ff_valve + lvl_err * 0.028).clamp(0.0, 1.0);
        }

        let feedwater_in_mw_equiv = (fw_capacity * self.feedwater_valve / 0.84) * NOMINAL_THERMAL_MW
            * ((9.2 - self.steam_pressure_mpa) / 2.3).clamp(0.0, 1.25);

        // Изменение уровня котловой воды в ПГ и давления пара P2
        let d_sg_lvl = ((feedwater_in_mw_equiv - total_steam_out_mw) / NOMINAL_THERMAL_MW) * 1.45
            + sg_leak_kgs * 0.015;
        self.sg_level_pct = (self.sg_level_pct + d_sg_lvl * dt).clamp(0.0, 100.0);

        let d_p2 = (self.sg_heat_transfer_mw - total_steam_out_mw - (feedwater_in_mw_equiv - total_steam_out_mw) * 0.12)
            / 1350.0;
        self.steam_pressure_mpa = (self.steam_pressure_mpa + d_p2 * dt).clamp(0.1013, 10.5);

        // =====================================================================
        // 8. КОНДЕНСАТОР, ГРАДИРНИ, РОТОР ТУРБИНЫ, СИНХРОНОСКОП И ЭНЕРГОСЕТЬ
        // =====================================================================
        let mut circ_pumps_active: f64 = 0.0;
        if full_power_bus {
            if self.condenser_pumps[0] {
                circ_pumps_active += 0.5;
            }
            if self.condenser_pumps[1] {
                circ_pumps_active += 0.5;
            }
        }
        let rejected_heat_mw = (steam_to_turbine_mw * 0.625 + bru_k_eff * p2_ratio * NOMINAL_THERMAL_MW * 0.55).max(0.0);
        let target_tower_t = 19.0 + (rejected_heat_mw / 2000.0) * (12.5 - circ_pumps_active * 4.0).max(4.0);
        self.cooling_tower_temp_c += (target_tower_t - self.cooling_tower_temp_c) * (dt * 0.15).min(1.0);

        let target_vacuum = if circ_pumps_active > 0.1 {
            3.6 + (rejected_heat_mw / 2000.0) * (1.2 / circ_pumps_active)
        } else {
            // Без циркнасосов градирен вакуум быстро срывается!
            4.8 + (rejected_heat_mw / 450.0) * 28.0
        };
        self.condenser_vacuum_kpa += (target_vacuum.clamp(3.2, 65.0) - self.condenser_vacuum_kpa) * (dt * 0.4).min(1.0);
        self.cooling_plume_intensity = ((rejected_heat_mw / 2100.0) * (0.25 + 0.75 * circ_pumps_active)).clamp(0.02, 1.25);

        // КПД цикла Ренкина падает при ухудшении вакуума в конденсаторе!
        let vacuum_eff_factor = (1.0 - (self.condenser_vacuum_kpa - 4.8).max(0.0) * 0.018).clamp(0.35, 1.03);
        let mech_turbine_mw = steam_to_turbine_mw * 0.375 * vacuum_eff_factor * self.turbine_health.max(0.2);

        // Авторегулятор турбины (ЭГСР):
        // - Если ГВГ разомкнут: плавно выводит ротор на синхронные 3000 об/мин!
        // - Если ГВГ замкнут в сеть: регулирует клапан турбины для поддержания давления пара 6.9 МПа / нагрузки!
        if self.auto_turbine_governor && !self.turbine_tripped && self.battery_charge_pct > 2.0 {
            if !self.grid_breaker_closed {
                let rpm_err = 3000.0 - self.turbine_rpm;
                // Автоматический проход зоны критического резонанса 1400..1620 об/мин без задержки
                let target_v = (0.045 + rpm_err * 0.00022).clamp(0.0, 0.22);
                self.turbine_valve += (target_v - self.turbine_valve) * (dt * 1.4).min(1.0);
            } else {
                // В сети поддерживаем давление в ПГ ~ 6.90 МПа с учетом диспетчерского задания
                let p_err = self.steam_pressure_mpa - 6.90;
                let demand_frac = (self.grid_demand_mw / NOMINAL_ELECTRIC_MW).clamp(0.10, 1.05);
                let desired_v = (demand_frac * 0.78 + p_err * 0.24).clamp(0.04, 1.0);
                self.turbine_valve += (desired_v - self.turbine_valve) * (dt * 0.85).min(1.0);
            }
        }

        if self.grid_breaker_closed && self.external_grid_available && !self.turbine_tripped {
            // Синхронная работа параллельно с мощной энергосистемой 500 кВ
            let freq_ripple = (self.sim_time_s * 0.21).sin() * 0.015;
            self.grid_freq_hz = 50.0 + freq_ripple;
            self.turbine_rpm = self.grid_freq_hz * 60.0;
            self.sync_phase_deg = ((mech_turbine_mw / NOMINAL_ELECTRIC_MW) * 8.5).clamp(-25.0, 35.0);
            let friction_loss_mw = 18.0;
            self.electric_power_mw = (mech_turbine_mw - friction_loss_mw).max(0.0);
        } else {
            if self.grid_breaker_closed && (!self.external_grid_available || self.turbine_tripped) {
                self.grid_breaker_closed = false;
                self.push_log(
                    LogSeverity::Alarm,
                    "ГВГ 500 кВ автоматически отключен (потеря внешней сети или трип турбины)!",
                );
            }
            self.electric_power_mw = 0.0;
            // Свободная динамика ротора турбогенератора: J * dω/dt = M_steam - M_friction - M_house
            let house_draw = if gen_powers_house && !grid_powers_house { self.house_load_mw } else { 0.0 };
            let windage_mw = 52.0 * (self.turbine_rpm / 3000.0).powi(2) + 2.5 * (self.turbine_rpm / 3000.0);
            let net_accel_mw = mech_turbine_mw - windage_mw - house_draw;
            // Инерция тяжелого валопровода тихоходной/быстроходной атомной турбины
            self.turbine_rpm = (self.turbine_rpm + net_accel_mw * 4.8 * dt).clamp(0.0, 3900.0);

            // Вращение стрелки Синхроноскопа: dφ/dt = 360 * (f_gen - f_grid) град/с!
            let f_gen = self.turbine_rpm / 60.0;
            self.sync_phase_deg += (f_gen - self.grid_freq_hz) * 360.0 * dt;
            while self.sync_phase_deg > 180.0 {
                self.sync_phase_deg -= 360.0;
            }
            while self.sync_phase_deg < -180.0 {
                self.sync_phase_deg += 360.0;
            }
        }

        // Критический резонанс ротора турбины в окне 1380 .. 1620 об/мин и при разносе > 3180 об/мин!
        let in_critical_rpm = if self.turbine_rpm > 1360.0 && self.turbine_rpm < 1640.0 {
            1.0 - ((self.turbine_rpm - 1500.0).abs() / 140.0)
        } else {
            0.0
        };
        let overspeed_vib = ((self.turbine_rpm - 3120.0).max(0.0)) * 0.045;
        // Влажный пар при переполнении ПГ (> 84%) бьет каплями воды по лопаткам турбины (гидроудар)!
        let wet_steam_slug = ((self.sg_level_pct - 83.0).max(0.0)) * 0.85;

        let target_turb_vib = 0.6
            + (self.turbine_rpm / 3000.0) * 1.25
            + in_critical_rpm * 8.8
            + overspeed_vib
            + wet_steam_slug
            + (1.0 - self.turbine_health) * 9.0;
        self.turbine_vibration_mms += (target_turb_vib - self.turbine_vibration_mms) * (dt * 1.5).min(1.0);

        if self.turbine_vibration_mms > 7.5 {
            self.turbine_health = (self.turbine_health - (self.turbine_vibration_mms - 7.5) * 0.0022 * dt).max(0.0);
        }
        // Автомат безопасности от разгона (> 3330 об/мин = +11%) или разрушительной вибрации (> 14.0 мм/с)
        if !self.turbine_tripped && (self.turbine_rpm > 3330.0 || self.turbine_vibration_mms > 14.5) {
            self.turbine_tripped = true;
            self.turbine_valve = 0.0;
            self.push_log(
                LogSeverity::Alarm,
                format!(
                    "АВТОМАТ БЕЗОПАСНОСТИ ТУРБИНЫ: Закрыты стопорные клапаны (RPM={:.0}, Вибрация={:.1} мм/с)!",
                    self.turbine_rpm, self.turbine_vibration_mms
                ),
            );
        }

        // Расчет собственных нужд энергоблока
        let fw_mw = (self.feedwater_pumps[0] as i32 + self.feedwater_pumps[1] as i32) as f64 * 11.5;
        let circ_mw = circ_pumps_active * 9.0;
        let eccs_mw = if self.eccs_pumps_on { 5.2 } else { 0.0 };
        self.house_load_mw = 12.0 + pump_elec_mw + fw_mw + circ_mw + eccs_mw;

        // =====================================================================
        // 9. ГЕРМООБОЛОЧКА (КОНТАЙНМЕНТ), ВОДОРОД И РАДИАЦИОННАЯ ОБСТАНОВКА
        // =====================================================================
        let steam_into_containment_kgs = leak_kgs;
        let sprinkler_active = self.containment_sprinklers_on && self.ac_bus_powered;
        let p_cont_add = steam_into_containment_kgs * 0.19;
        let p_cont_cool = if sprinkler_active {
            (self.containment_pressure_kpa - 101.3).max(0.0) * 0.16 + 4.5
        } else {
            (self.containment_pressure_kpa - 101.3).max(0.0) * 0.012
        };
        self.containment_pressure_kpa =
            (self.containment_pressure_kpa + (p_cont_add - p_cont_cool) * dt).clamp(99.5, 1100.0);

        let target_cont_t = 31.0 + (self.containment_pressure_kpa - 101.3).max(0.0) * 0.34
            - if sprinkler_active { 12.0 } else { 0.0 };
        self.containment_temp_c += (target_cont_t.max(24.0) - self.containment_temp_c) * (dt * 0.4).min(1.0);

        // Накопление и каталитическая рекомбинация водорода H2 в гермооболочке
        let recomb_rate = if self.h2_recombiners_on { 0.022 } else { 0.001 };
        self.containment_h2_pct =
            (self.containment_h2_pct + (h2_gen_rate_pct_s - recomb_rate * self.containment_h2_pct) * dt).clamp(0.01, 22.0);

        // Проверка детонации водорода (> 8.5% H2) или разрыва корпуса/гермооболочки
        if self.containment_h2_pct > 8.5 && self.containment_integrity > 0.3 {
            self.containment_pressure_kpa += 420.0;
            self.containment_h2_pct = 0.6;
            self.containment_integrity = (self.containment_integrity - 0.65).max(0.0);
            self.state = ReactorState::ContainmentBreach;
            self.push_log(
                LogSeverity::Critical,
                "ДЕТОНАЦИЯ ВОДОРОДА В ГЕРМООБОЛОЧКЕ! Нарушена герметичность защитного купола!",
            );
        }
        if self.primary_pressure_mpa > 24.5 && self.loca_break_size < 0.7 {
            self.loca_break_size = 0.85;
            self.containment_pressure_kpa += 260.0;
            self.push_log(
                LogSeverity::Critical,
                "КАТАСТРОФА: Хрупко-пластический разрыв патрубка корпуса ВВЭР от сверхдавления (>24.5 МПа)!",
            );
        }
        if self.containment_pressure_kpa > 820.0 && self.containment_integrity > 0.2 {
            self.containment_integrity = (self.containment_integrity - 0.55 * dt).max(0.0);
            if self.containment_integrity <= 0.25 {
                self.state = ReactorState::ContainmentBreach;
            }
        }

        // Радиационный фон (мкЗв/ч): зависит от потока нейтронов, утечки 1-го контура, повреждения оболочек твэлов и целостности купола
        let base_dose = 0.12 + self.neutron_flux * 0.07;
        let fission_product_release = max_damage * 45_000.0 * (0.05 + leak_kgs * 0.02);
        let breach_mult = 1.0 + (1.0 - self.containment_integrity) * 80.0;
        let target_dose = (base_dose + leak_kgs * 1.4 + sg_leak_kgs * 6.5 + fission_product_release) * breach_mult;
        self.dose_rate_usvh += (target_dose - self.dose_rate_usvh) * (dt * 0.8).min(1.0);

        // Обновление режима реактора и игровой экономики
        if self.state != ReactorState::ContainmentBreach {
            if max_damage > 0.45 || self.t_fuel_max > 2550.0 {
                if self.state != ReactorState::CoreMeltdown {
                    self.state = ReactorState::CoreMeltdown;
                    self.push_log(
                        LogSeverity::Critical,
                        "ТЯЖЁЛАЯ ЗАПРОЕКТНАЯ АВАРИЯ: Плавление активной зоны (образование кориума)!",
                    );
                }
            } else if self.scram_latched {
                self.state = ReactorState::ScramEmergency;
            } else if self.thermal_power_mw > 90.0 {
                self.state = ReactorState::PowerOperation;
            } else if self.neutron_flux > 0.0015 {
                self.state = ReactorState::CriticalLowPower;
            } else if self.t_coolant_avg > 95.0 || self.rod_insertion.iter().any(|&r| r < 0.95) {
                self.state = ReactorState::SubcriticalStartup;
            } else {
                self.state = ReactorState::ColdShutdown;
            }
        }

        // Суточный диспетчерский график энергосистемы и начисление выработки МВт·ч
        if self.dynamic_grid_schedule {
            let phase = self.sim_time_s * 0.008;
            self.grid_demand_mw = (1050.0 + 150.0 * phase.cos()).clamp(700.0, 1200.0);
        }
        let d_mwh = (self.electric_power_mw * dt) / 3600.0;
        self.total_energy_mwh += d_mwh;
        // Доход за отпущенную электроэнергию минус штраф за невыполнение графика при включенном ГВГ
        self.budget_kcredits += d_mwh * 4.8;
        if self.grid_breaker_closed {
            let track_err = (self.electric_power_mw - self.grid_demand_mw).abs();
            if track_err < 65.0 {
                self.operator_score += 0.35 * dt;
            }
        }
    }

    fn update_alarms_and_protections(&mut self, _dt: f64) {
        // Автоматические уставки аварийной защиты АЗ-5 реактора ВВЭР-1200:
        if !self.scram_latched {
            if self.thermal_power_mw > NOMINAL_THERMAL_MW * 1.12 {
                self.trigger_scram("Превышение тепловой мощности > 112% N_ном");
            } else if self.primary_pressure_mpa > 18.2 {
                self.trigger_scram("Высокое давление 1-го контура > 18.2 МПа");
            } else if self.primary_pressure_mpa < 12.2 && self.thermal_power_mw > 350.0 {
                self.trigger_scram("Падение давления 1-го контура < 12.2 МПа на мощности");
            } else if self.t_clad_max > 720.0 && self.thermal_power_mw > 250.0 {
                self.trigger_scram("Высокая температура оболочек твэлов > 720 °C");
            } else if self.coolant_flow_pct < 42.0 && self.thermal_power_mw > 640.0 {
                self.trigger_scram("Отключение ГЦН / снижение расхода теплоносителя < 42%");
            }
        }

        self.alarms = AlarmFlags {
            scram_active: self.scram_latched,
            high_neutron_rate: self.power_rate_pct_s > 2.2,
            primary_overpressure: self.primary_pressure_mpa > 17.4 || self.primary_pressure_mpa < 13.5,
            primary_subcooling_low: self.subcooling_margin_c < 10.0 || self.core_void_fraction > 0.01,
            pump_cavitation_or_trip: self.pumps.iter().any(|p| p.tripped || p.cavitation > 0.25),
            core_clad_overheat: self.t_clad_max > 450.0,
            porv_open_or_loca: self.porv_actual_open > 0.05 || self.loca_break_size > 0.005 || self.sg_tube_leak > 0.005,
            sg_level_deviation: !(32.0..=68.0).contains(&self.sg_level_pct),
            steam_pressure_high: self.steam_pressure_mpa > 7.55,
            turbine_vibration_high: self.turbine_vibration_mms > 5.0 || self.turbine_tripped,
            grid_disconnected: !self.grid_breaker_closed || !self.external_grid_available,
            station_blackout: !self.ac_bus_powered,
            diesel_running: self.diesel_running[0] || self.diesel_running[1],
            xenon_poisoning_high: self.xenon_135 > 1.35,
            containment_pressure_or_h2: self.containment_pressure_kpa > 125.0 || self.containment_h2_pct > 1.5,
            radiation_high: self.dose_rate_usvh > 15.0,
        };
    }

    fn inject_stochastic_wear_and_faults(&mut self, dt: f64) {
        let mult = self.difficulty.hazard_multiplier();
        if mult <= 0.0 {
            return;
        }
        let mut rng = rand::thread_rng();
        // Плавный естественный дрейф датчиков и микроскопический износ подшипников
        self.sensor_drift = (self.sensor_drift + rng.gen_range(-0.002..0.003) * dt * mult).clamp(0.0, 0.08);
        for p in &mut self.pumps {
            if p.speed_actual > 0.2 {
                p.health = (p.health - 0.00004 * dt * mult).max(0.1);
            }
        }

        // Редкие внезапные эксплуатационные инциденты (особенно в режиме Хардкор)
        let event_prob = 0.00085 * dt * mult;
        if rng.gen::<f64>() < event_prob {
            match rng.gen_range(0..5) {
                0 => {
                    let idx = rng.gen_range(0..4);
                    if !self.pumps[idx].tripped {
                        self.pumps[idx].tripped = true;
                        self.push_log(
                            LogSeverity::Alarm,
                            format!("ВНЕЗАПНЫЙ ОТКАЗ: Сработала токовая защита двигателя ГЦН-{}!", idx + 1),
                        );
                    }
                }
                1 => {
                    if !self.porv_stuck_open && self.difficulty == FailureDifficulty::Hardcore {
                        self.porv_stuck_open = true;
                        self.push_log(
                            LogSeverity::Alarm,
                            "ИНЦИДЕНТ КД: Ложное открытие и залипание импульсного клапана ИПУ КД!",
                        );
                    }
                }
                2 => {
                    let g = rng.gen_range(0..3);
                    if !self.rod_jammed[g] {
                        self.rod_jammed[g] = true;
                        self.push_log(
                            LogSeverity::Warning,
                            format!("ДЕФЕКТ ШЭМ: Механическое заедание привода группы СУЗ №{}!", g + 1),
                        );
                    }
                }
                3 => {
                    if self.sg_tube_leak < 0.02 {
                        self.sg_tube_leak = 0.06;
                        self.push_log(
                            LogSeverity::Alarm,
                            "ТЕЧЬ ПГ: Обнаружена межконтурная протечка теплообменной трубки парогенератора!",
                        );
                    }
                }
                _ => {
                    self.grid_demand_mw = rng.gen_range(780.0..1200.0);
                    self.push_log(
                        LogSeverity::Info,
                        format!(
                            "ДИСПЕТЧЕР ОДУ: Новая команда системного оператора — нагрузка {:.0} МВт.",
                            self.grid_demand_mw
                        ),
                    );
                }
            }
        }
    }

    pub fn record_history_sample(&mut self) {
        if self.history.len() >= HISTORY_LEN {
            self.history.pop_front();
        }
        self.history.push_back(TelemetrySample {
            time_s: self.sim_time_s,
            thermal_mw: self.thermal_power_mw,
            electric_mw: self.electric_power_mw,
            reactivity_pcm: self.rho_total_pcm,
            primary_pressure_mpa: self.primary_pressure_mpa,
            t_core_out: self.t_core_out,
            t_fuel_max: self.t_fuel_max,
            sg_level_pct: self.sg_level_pct,
            xenon_worth_pcm: self.rho_xenon_pcm,
            containment_h2_pct: self.containment_h2_pct,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nominal_steady_state_is_stable() {
        let mut sim = PlantSimulation::new_nominal_100pct();
        assert_eq!(sim.assemblies.len(), NUM_ASSEMBLIES);
        for _ in 0..120 {
            sim.step(0.5);
        }
        assert!(!sim.scram_latched, "Nominal steady state should not SCRAM");
        assert!(
            (sim.thermal_power_mw - NOMINAL_THERMAL_MW).abs() < 120.0,
            "Thermal power stayed near 3200 MW, got {}",
            sim.thermal_power_mw
        );
        assert!(
            (sim.primary_pressure_mpa - 16.2).abs() < 0.8,
            "Primary pressure stayed near 16.2 MPa, got {}",
            sim.primary_pressure_mpa
        );
    }

    #[test]
    fn scram_shuts_down_fission_leaving_decay_heat() {
        let mut sim = PlantSimulation::new_nominal_100pct();
        sim.trigger_scram("Unit test AZ-5");
        for _ in 0..40 {
            sim.step(0.5);
        }
        // Через 20 с после АЗ-5 цепная реакция подавлена, остается остаточное тепловыделение ~ 5-7% (~160-240 МВт)
        assert!(sim.thermal_power_mw < 350.0 && sim.thermal_power_mw > 90.0);
    }
}
