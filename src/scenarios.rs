use crate::physics::{
    FailureDifficulty, LogSeverity, PlantSimulation, ReactorState, BETA_I, DELAYED_GROUPS, LAMBDA_I,
    PROMPT_LIFETIME,
};

#[derive(Clone, Debug)]
pub struct ScenarioInfo {
    pub id: &'static str,
    pub title: &'static str,
    pub badge: &'static str,
    pub difficulty_label: &'static str,
    pub summary: &'static str,
    pub physics_focus: &'static str,
}

#[derive(Clone, Debug)]
pub struct MissionObjective {
    pub text: String,
    pub completed: bool,
}

pub const SCENARIOS: &[ScenarioInfo] = &[
    ScenarioInfo {
        id: "nominal_shift",
        title: "1. Штатная смена: Энергоблок 1200 МВт",
        badge: "БАЗОВЫЙ / ПЕСОЧНИЦА",
        difficulty_label: "Средняя",
        summary: "Реактор ВВЭР-1200 работает на 100% мощности в параллели с энергосистемой 500 кВ. Следуйте диспетчерскому графику, управляйте борным регулированием и контурами, изучайте отклик приборов и 3D-систем.",
        physics_focus: "Стационарный тепловой баланс 1-го и 2-го контуров, обратная связь Доплера, диспетчерское регулирование.",
    },
    ScenarioInfo {
        id: "cold_startup",
        title: "2. Физический и энергетический пуск с нуля",
        badge: "ОБУЧЕНИЕ / ИНЖЕНЕРИЯ",
        difficulty_label: "Инженерная",
        summary: "Реактор в холодном подкритическом состоянии (75 °C), все стержни СУЗ внизу, турбина остановлена (0 об/мин), генератор отключен от сети. Выведите реактор в МКУ, прогрейте контуры, разгоните турбину до 3000 об/мин и синхронизируйте генератор по синхроноскопу!",
        physics_focus: "Подкритическое умножение, выход в критичность, разогрев КД, проход резонанса 1500 об/мин, точная фазовая синхронизация ГВГ.",
    },
    ScenarioInfo {
        id: "tmi_stuck_porv",
        title: "3. Синдром Три-Майл-Айленда (Залипание ИПУ КД)",
        badge: "АВАРИЯ 1-ГО КОНТУРА",
        difficulty_label: "Высокая",
        summary: "После ложного броска давления импульсный клапан компенсатора давления (ИПУ КД) заклинил в открытом положении! Из-за вскипания в зоне уровень в КД обманчиво растет, хотя теплоноситель стремительно уходит в гермооболочку.",
        physics_focus: "Малая течь LOCA, двухфазное набухание уровня КД, кавитация ГЦН, предотвращение пароциркониевой реакции.",
    },
    ScenarioInfo {
        id: "fukushima_sbo",
        title: "4. Полное обесточивание — «Шторм Фукусимы» (SBO)",
        badge: "ТЯЖЁЛАЯ АВАРИЯ",
        difficulty_label: "Экстремальная",
        summary: "Ураган оборвал внешние линии 500 кВ! Турбина сбросила нагрузку, ГЦН идут на выбег, РДГ-2 поврежден и требует ремонта, а остаточное тепловыделение продуктов деления продолжает кипятить зону!",
        physics_focus: "Остаточное энерговыделение Вей-Вигнера (~6.5%), естественная циркуляция, запуск РДГ, отвод тепла через АПЭН и БРУ-А.",
    },
    ScenarioInfo {
        id: "xenon_pit",
        title: "5. Выход из «Йодной ямы» (Отравление Xe-135)",
        badge: "НЕЙТРОННАЯ ФИЗИКА",
        difficulty_label: "Высокая",
        summary: "После длительной разгрузки со 100% до 18% в активной зоне накопился пиковый Ксенон-135 (-4450 pcm!). Стержни почти у верхних концевиков, а энергосистема требует поднять блок выше 850 МВт без срыва в ксеноновые качели!",
        physics_focus: "Цепочка распада I-135 -> Xe-135, выгорание ксенона нейтронным потоком, разбавление борной кислоты.",
    },
    ScenarioInfo {
        id: "atws_jammed_rods",
        title: "6. Сброс нагрузки с заклиниванием СУЗ (ATWS)",
        badge: "КРИТИЧЕСКИЙ ИНЦИДЕНТ",
        difficulty_label: "Экстремальная",
        summary: "Аварийное отключение генератора от сети при одновременном механическом заклинивании 3 групп стержней СУЗ! Клапаны турбины закрыты, давление в 1-м и 2-м контурах стремительно растет!",
        physics_focus: "Авария без срабатывания АЗ (ATWS), экстренный ввод борного концентрата, сброс пара БРУ-К/БРУ-А и расклинивание приводов.",
    },
    ScenarioInfo {
        id: "cascade_storm",
        title: "7. Хардкор: «Каскадный Шторм» (Выживание)",
        badge: "МИНИ-ИГРА / ВЫЗОВ",
        difficulty_label: "Хардкор",
        summary: "Экстремальная смена с высокой частотой износа, межконтурной течью ПГ, кавитацией и жесткими командами диспетчера. Заработайте максимум очков СИУР и удержите энергоблок от аварии!",
        physics_focus: "Комплексная диагностика отказов, управление ремонтным бюджетом и многоконтурная стабилизация.",
    },
];

pub fn build_scenario(id: &str) -> PlantSimulation {
    match id {
        "cold_startup" => {
            let mut sim = PlantSimulation::new_nominal_100pct();
            sim.scenario_id = "cold_startup".to_string();
            sim.scenario_title = "Физический и энергетический пуск ВВЭР-1200 с нуля".to_string();
            sim.state = ReactorState::ColdShutdown;
            sim.difficulty = FailureDifficulty::Training;

            sim.neutron_flux = 1.0e-5;
            for i in 0..DELAYED_GROUPS {
                sim.precursors[i] = (BETA_I[i] / (PROMPT_LIFETIME * LAMBDA_I[i])) * sim.neutron_flux;
            }
            sim.prev_flux = sim.neutron_flux;
            sim.decay_heat_fraction = [0.0, 0.0, 0.0];
            sim.thermal_power_mw = 0.05;

            sim.rod_insertion = [1.0, 1.0, 1.0, 1.0];
            sim.rod_target = [1.0, 1.0, 1.0, 1.0];
            sim.auto_rod_pilot = false;
            sim.auto_power_setpoint_mw = 600.0;

            sim.boron_ppm = 820.0;
            sim.iodine_135 = 0.02;
            sim.xenon_135 = 0.02;

            sim.t_coolant_avg = 78.0;
            sim.t_core_in = 77.5;
            sim.t_core_out = 78.5;
            sim.t_fuel_avg = 79.0;
            sim.t_fuel_max = 80.0;
            sim.t_clad_max = 78.8;
            sim.assemblies = PlantSimulation::build_hex_assemblies(78.0, 79.0, 1.0e-5);

            sim.primary_pressure_mpa = 3.2;
            sim.pressurizer_temp_c = 238.0;
            sim.pressurizer_level_pct = 42.0;
            sim.pressurizer_heaters = 0.85;
            sim.auto_pressurizer = true;

            sim.pumps[0].enabled = true;
            sim.pumps[0].speed_actual = 1.0;
            sim.pumps[1].enabled = true;
            sim.pumps[1].speed_actual = 1.0;
            sim.pumps[2].enabled = false;
            sim.pumps[2].speed_actual = 0.0;
            sim.pumps[3].enabled = false;
            sim.pumps[3].speed_actual = 0.0;

            sim.steam_pressure_mpa = 0.35;
            sim.steam_temp_c = 138.0;
            sim.sg_level_pct = 50.0;
            sim.feedwater_pumps = [true, false];
            sim.turbine_valve = 0.0;
            sim.auto_turbine_governor = false;
            sim.turbine_rpm = 0.0;
            sim.generator_excitation = false;
            sim.grid_breaker_closed = false;
            sim.sync_phase_deg = 95.0;
            sim.electric_power_mw = 0.0;
            sim.grid_demand_mw = 600.0;
            sim.dynamic_grid_schedule = false;

            sim.recompute_reactivity_components();
            sim.event_log.clear();
            sim.history.clear();
            sim.push_log(
                LogSeverity::Info,
                "ПУСК С НУЛЯ: Извлекайте группы СУЗ 1->2->3 до 0%, затем группой 4 и разбавлением бора выходите на мощность!",
            );
            sim.record_history_sample();
            sim
        }

        "tmi_stuck_porv" => {
            let mut sim = PlantSimulation::new_nominal_100pct();
            sim.scenario_id = "tmi_stuck_porv".to_string();
            sim.scenario_title = "Авария TMI-2: Залипание клапана ИПУ КД и скрытая течь".to_string();
            sim.porv_stuck_open = true;
            sim.primary_pressure_mpa = 13.8;
            sim.primary_inventory = 0.87;
            sim.pressurizer_level_pct = 86.0; // Ложно высокий уровень из-за паровой шапки под клапаном!
            sim.eccs_auto = false; // Автоматика САОЗ отключена — оператор должен сам распознать течь!
            sim.event_log.clear();
            sim.history.clear();
            sim.push_log(
                LogSeverity::Critical,
                "ТРЕВОГА: Падение давления 1-го контура при растущем уровне КД! Проверьте клапан ИПУ КД, САОЗ и ремонтную службу!",
            );
            sim.record_history_sample();
            sim
        }

        "fukushima_sbo" => {
            let mut sim = PlantSimulation::new_nominal_100pct();
            sim.scenario_id = "fukushima_sbo".to_string();
            sim.scenario_title = "Полное обесточивание станции (Station Blackout)".to_string();
            sim.external_grid_available = false;
            sim.grid_breaker_closed = false;
            sim.turbine_tripped = true;
            sim.turbine_valve = 0.0;
            sim.electric_power_mw = 0.0;
            sim.auto_diesel_avr = false;
            sim.diesel_enabled = [false, false];
            sim.diesel_health = [0.95, 0.15]; // РДГ-2 затоплен/поврежден!
            sim.battery_charge_pct = 74.0;
            sim.trigger_scram("Потеря внешней сети 500 кВ (Station Blackout)");
            sim.push_log(
                LogSeverity::Critical,
                "ПОЛНОЕ ОБЕСТОЧИВАНИЕ (SBO)! Срочно запустите исправный РДГ-1, включите АПЭН и отводите остаточное тепло через БРУ-А!",
            );
            sim.record_history_sample();
            sim
        }

        "xenon_pit" => {
            let mut sim = PlantSimulation::new_nominal_100pct();
            sim.scenario_id = "xenon_pit".to_string();
            sim.scenario_title = "Выход из «Йодной ямы» (пик отравления Xe-135)".to_string();
            sim.neutron_flux = 0.18;
            for i in 0..DELAYED_GROUPS {
                sim.precursors[i] = (BETA_I[i] / (PROMPT_LIFETIME * LAMBDA_I[i])) * sim.neutron_flux;
            }
            sim.prev_flux = 0.18;
            sim.decay_heat_fraction = [0.005, 0.005, 0.006];
            sim.thermal_power_mw = 580.0;
            sim.auto_power_setpoint_mw = 580.0;
            sim.rod_insertion = [0.0, 0.0, 0.0, 0.12];
            sim.rod_target = [0.0, 0.0, 0.0, 0.12];
            sim.iodine_135 = 0.42;
            sim.xenon_135 = 1.56; // Мощное ксеноновое отравление (~ -4450 pcm)!
            sim.t_coolant_avg = 294.0;
            sim.t_core_in = 289.0;
            sim.t_core_out = 299.0;
            sim.t_fuel_avg = 395.0;
            sim.assemblies = PlantSimulation::build_hex_assemblies(294.0, 395.0, 0.18);
            sim.turbine_valve = 0.15;
            sim.electric_power_mw = 195.0;
            sim.grid_demand_mw = 880.0;
            sim.dynamic_grid_schedule = false;

            // Сбалансируем бор в текущем отравленном состоянии
            sim.recompute_reactivity_components();
            sim.boron_ppm = (sim.boron_ppm + sim.rho_total_pcm / 8.5).clamp(50.0, 2200.0);
            sim.recompute_reactivity_components();

            sim.event_log.clear();
            sim.history.clear();
            sim.push_log(
                LogSeverity::Warning,
                "ЙОДНАЯ ЯМА: Концентрация Xe-135 = 156% ном.! Плавно разбавляйте бор дистиллятом и поднимайте уставку мощности до 850+ МВт_эл!",
            );
            sim.record_history_sample();
            sim
        }

        "atws_jammed_rods" => {
            let mut sim = PlantSimulation::new_nominal_100pct();
            sim.scenario_id = "atws_jammed_rods".to_string();
            sim.scenario_title = "ATWS: Заклинивание 3 групп СУЗ при трипе турбины!".to_string();
            sim.rod_jammed = [true, true, true, false];
            sim.turbine_tripped = true;
            sim.turbine_valve = 0.0;
            sim.grid_breaker_closed = false;
            sim.electric_power_mw = 0.0;
            sim.auto_rod_pilot = false;
            sim.event_log.clear();
            sim.history.clear();
            sim.push_log(
                LogSeverity::Critical,
                "АВАРИЯ ATWS: Турбина отключена, группы СУЗ №1-3 ЗАКЛИНИЛИ! Экстренно вводите бор на 100%, опускайте Гр.4, откройте БРУ-К/БРУ-А и вызовите ремонт!",
            );
            sim.record_history_sample();
            sim
        }

        "cascade_storm" => {
            let mut sim = PlantSimulation::new_nominal_100pct();
            sim.scenario_id = "cascade_storm".to_string();
            sim.scenario_title = "Хардкор: «Каскадный Шторм» (испытание СИУР)".to_string();
            sim.difficulty = FailureDifficulty::Hardcore;
            sim.sg_tube_leak = 0.05;
            sim.pumps[2].health = 0.62;
            sim.sensor_drift = 0.03;
            sim.event_log.clear();
            sim.history.clear();
            sim.push_log(
                LogSeverity::Alarm,
                "ШТОРМОВОЕ ПРЕДУПРЕЖДЕНИЕ: Повышенный износ агрегатов, протечка трубок ПГ и жесткий график нагрузки!",
            );
            sim.record_history_sample();
            sim
        }

        _ => PlantSimulation::new_nominal_100pct(),
    }
}

/// Вычисляет текущие интерактивные цели смены / сценария в реальном времени
pub fn evaluate_objectives(sim: &PlantSimulation) -> Vec<MissionObjective> {
    match sim.scenario_id.as_str() {
        "cold_startup" => vec![
            MissionObjective {
                text: "1. Поднять группы СУЗ №1–3 и вывести реактор на тепловую мощность > 300 МВт".to_string(),
                completed: sim.thermal_power_mw > 300.0,
            },
            MissionObjective {
                text: "2. Прогреть 1-й контур (> 275 °C) и поднять давление пара ПГ > 5.5 МПа".to_string(),
                completed: sim.t_coolant_avg > 275.0 && sim.steam_pressure_mpa > 5.5,
            },
            MissionObjective {
                text: "3. Включить все 4 ГЦН и разогнать паровую турбину до 3000 ± 12 об/мин".to_string(),
                completed: sim.coolant_flow_pct > 90.0 && (sim.turbine_rpm - 3000.0).abs() < 15.0,
            },
            MissionObjective {
                text: "4. Включить возбуждение и синхронизировать ГВГ 500 кВ по синхроноскопу (|Δφ| < 18°)".to_string(),
                completed: sim.grid_breaker_closed,
            },
            MissionObjective {
                text: "5. Набрать электрическую мощность > 550 МВт без аварийного сброса АЗ-5".to_string(),
                completed: sim.electric_power_mw > 550.0 && !sim.scram_latched,
            },
        ],
        "tmi_stuck_porv" => vec![
            MissionObjective {
                text: "1. Не допустить оголения зоны и включить насосы САОЗ высокого давления".to_string(),
                completed: sim.eccs_pumps_on || sim.primary_inventory > 0.94,
            },
            MissionObjective {
                text: "2. Ликвидировать залипание ИПУ КД вызовом аварийно-ремонтной бригады".to_string(),
                completed: !sim.porv_stuck_open,
            },
            MissionObjective {
                text: "3. Восстановить запас воды в 1-м контуре (> 95%) и давление (15.0–16.8 МПа)".to_string(),
                completed: sim.primary_inventory > 0.95 && (15.0..=16.8).contains(&sim.primary_pressure_mpa),
            },
            MissionObjective {
                text: "4. Удержать оболочки твэлов ниже порога пароциркониевой реакции (< 900 °C)".to_string(),
                completed: sim.t_clad_max < 900.0 && sim.state != ReactorState::CoreMeltdown,
            },
        ],
        "fukushima_sbo" => vec![
            MissionObjective {
                text: "1. Запустить резервный дизель-генератор РДГ-1 и подать питание 6 кВ на шины СН".to_string(),
                completed: sim.diesel_running[0] && sim.ac_bus_powered,
            },
            MissionObjective {
                text: "2. Включить аварийный питательный насос АПЭН для подпитки парогенераторов".to_string(),
                completed: sim.aux_feedwater_pump && sim.sg_level_pct > 35.0,
            },
            MissionObjective {
                text: "3. Отремонтировать РДГ-2 и стабилизировать отвод остаточного тепла (T_твэл < 400 °C)".to_string(),
                completed: sim.diesel_health[1] > 0.9 && sim.t_clad_max < 400.0,
            },
        ],
        "xenon_pit" => vec![
            MissionObjective {
                text: "1. Разбавить борную кислоту дистиллятом для компенсации пика Ксенона-135".to_string(),
                completed: sim.boron_ppm < 360.0 || sim.thermal_power_mw > 1800.0,
            },
            MissionObjective {
                text: "2. Плавно поднять электрическую мощность в сеть выше 850 МВт".to_string(),
                completed: sim.electric_power_mw > 850.0 && sim.grid_breaker_closed,
            },
            MissionObjective {
                text: "3. Сжечь избыточный Xe-135 нейтронным потоком и избежать срабатывания АЗ-5".to_string(),
                completed: sim.xenon_135 < 1.32 && !sim.scram_latched,
            },
        ],
        "atws_jammed_rods" => vec![
            MissionObjective {
                text: "1. Открыть экстренный ввод борной кислоты и опустить незаклинившую группу СУЗ №4".to_string(),
                completed: sim.boron_ppm > 720.0 || sim.rod_insertion[3] > 0.85,
            },
            MissionObjective {
                text: "2. Стравить избыточное давление пара через БРУ-К / БРУ-А (удержать P1 < 18.5 МПа)".to_string(),
                completed: sim.primary_pressure_mpa < 18.0 && sim.thermal_power_mw < 1200.0,
            },
            MissionObjective {
                text: "3. Вызвать ремонтников и расклинить приводы ШЭМ всех 4 групп СУЗ".to_string(),
                completed: sim.rod_jammed.iter().all(|&j| !j),
            },
        ],
        _ => vec![
            MissionObjective {
                text: format!(
                    "1. Удерживать мощность вблизи диспетчерского задания ({:.0} ± 65 МВт)",
                    sim.grid_demand_mw
                ),
                completed: sim.grid_breaker_closed && (sim.electric_power_mw - sim.grid_demand_mw).abs() < 65.0,
            },
            MissionObjective {
                text: "2. Выработать в энергосистему не менее 15.0 МВт·ч электроэнергии".to_string(),
                completed: sim.total_energy_mwh >= 15.0,
            },
            MissionObjective {
                text: "3. Сохранить 100% целостность твэлов и гермооболочки без аварий".to_string(),
                completed: sim.containment_integrity > 0.99 && sim.t_clad_max < 420.0,
            },
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_scenarios_initialize_and_step_cleanly() {
        for sc in SCENARIOS {
            let mut sim = build_scenario(sc.id);
            for _ in 0..20 {
                sim.step(0.25);
            }
            assert!(sim.thermal_power_mw.is_finite());
            assert!(sim.primary_pressure_mpa.is_finite());
            assert!(!evaluate_objectives(&sim).is_empty());
        }
    }
}
