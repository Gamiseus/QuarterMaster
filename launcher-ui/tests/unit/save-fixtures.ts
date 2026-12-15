import type { SaveSummary, SoldierSummary } from "../../src/lib/bindings";

/** Builders for save tests; every field filled, override what a test needs. */
export function soldier(name: string, overrides: Partial<SoldierSummary> = {}): SoldierSummary {
  return {
    id: 1, name, age: 20, rank: 2, rank_title: "Corporal", level: 3, xp: 10, kills: 4, hth_kills: 0, shots: 0, hits: 0,
    spots: 0, revive: 0, mediced: 0, skill: 0, health: 10, max_health: 10, morale: 10, max_morale: 10, speed: 0,
    detect_range: 0, mine_detect_range: 0, worth: 0, state: "", specialization: "Rifleman", weapon_tag: "", weapon_action: "",
    weapon_ammo: 0, weapon_max_ammo: 0, weapon_damage: 0, weapon_range: 0, weapon_rof: 0, weapon_recoil: 0, weapon_jam: 0,
    equipment: [], award_icons: [],
    awards_count: 0, perks_count: 0, combat_time: 0, ...overrides,
  };
}

export function summary(overrides: Partial<SaveSummary> = {}): SaveSummary {
  return {
    file_name: "saveMNB3.lua", area_of_operations: "Normandy", german_commander: "", day: 0, rank: 0, experience: 0,
    tactical_points: 0, total_tp_spent: 0, command_points: 0, campaign_kills: 0, campaign_casualties: 0, win_streak: 0,
    missions_completed: 0, campaign_rank: 0, campaign_experience: 0, classic_rank: 0, classic_experience: 0,
    classic_total_kills: 0, classic_total_casualties: 0, rank_title: "", campaign_rank_title: "", trench_rank_title: "",
    classic_max_wave: 0, classic_current_wave: 0, trench_rank: 0, trench_xp: 0, trench_axis_kills: 0,
    trench_total_casualties: 0, trench_escalation: 0, free_planes: 0, trench_sectors: [], reinforcement_cards: [],
    deployed_squad: [], reserve_soldiers: [], fallen_soldiers_count: 0, ribbons: [],
    ribbons_count: 0, unlocked_classes: [],
    class_unlock_trees: {}, active_battle_conditions: [], map_buildings_count: 0, map_placeables_count: 0, map_depth_px: 0,
    fight_intensity_record: 0, mod_options: {}, qm_meta: null, unknown_mod_keys: [], ...overrides,
  };
}
