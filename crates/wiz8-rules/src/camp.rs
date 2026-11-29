//! Milestone 17: Classic Wizardry 8 Camp & Rest System.
//!
//! Allows the party to make camp (`R` key or `[Rst]` Action Dock button) to
//! advance Time-of-Day, recover HP/SP/Stamina, tick down timed traveling buffs,
//! and face wandering-monster ambush risk in unsafe wilderness or dungeon zones.

use crate::combat::CombatRng;
use crate::party::Party;
use crate::spells_cast::ActiveBuffs;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ZoneSafety {
    SafeHaven,
    Wilderness,
    HostileDungeon,
}

impl ZoneSafety {
    pub fn for_level(level_key: &str) -> Self {
        let u = level_key.to_ascii_uppercase();
        if (u.contains("ARNIKA") && !u.contains("ROAD") && !u.contains("STARTER") && !u.contains("TRYNTON"))
            || u.contains("TRYNNIE")
            || u.contains("CAMP")
        {
            Self::SafeHaven
        } else if u.contains("MONASTERY1")
            || u.contains("CONNECTIVE")
            || u.contains("SWAMP")
            || u.contains("BAYJIN")
            || u.contains("MOUNTAINPASS")
            || u.contains("ARNIKA_ROAD")
        {
            Self::Wilderness
        } else {
            Self::HostileDungeon
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::SafeHaven => "SAFE HAVEN (0% Ambush)",
            Self::Wilderness => "WILDERNESS (Moderate Risk)",
            Self::HostileDungeon => "HOSTILE ZONE (High Risk)",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CampDuration {
    ShortRest,
    FullRest,
    WaitUntilDawn,
}

impl CampDuration {
    pub const ALL: [Self; 3] = [Self::ShortRest, Self::FullRest, Self::WaitUntilDawn];

    pub fn label(self) -> &'static str {
        match self {
            Self::ShortRest => "Short Rest (2 hrs) — +40% HP/SP/Stam, Low Risk",
            Self::FullRest => "Full Camp Rest (8 hrs) — 100% Recovery, Buffs Expire",
            Self::WaitUntilDawn => "Camp Until Dawn (07:00) — Full Recovery & Morning Sky",
        }
    }
}

#[derive(Debug, Clone)]
pub struct CampResult {
    pub hours_passed: f32,
    pub ambushed: bool,
    pub ambush_chance_pct: u32,
    pub message: String,
}

/// Computes the percentage chance (`0..=65`) of a wandering-monster ambush while camping.
pub fn compute_ambush_chance_pct(
    safety: ZoneSafety,
    duration: CampDuration,
    nearest_enemy_dist: Option<f32>,
) -> u32 {
    if safety == ZoneSafety::SafeHaven {
        return 0;
    }
    let base: u32 = match (safety, duration) {
        (ZoneSafety::SafeHaven, _) => 0,
        (ZoneSafety::Wilderness, CampDuration::ShortRest) => 12,
        (ZoneSafety::Wilderness, CampDuration::FullRest) => 24,
        (ZoneSafety::Wilderness, CampDuration::WaitUntilDawn) => 26,
        (ZoneSafety::HostileDungeon, CampDuration::ShortRest) => 22,
        (ZoneSafety::HostileDungeon, CampDuration::FullRest) => 38,
        (ZoneSafety::HostileDungeon, CampDuration::WaitUntilDawn) => 40,
    };
    let prox_bonus: u32 = match nearest_enemy_dist {
        Some(d) if d < 1800.0 => 22,
        Some(d) if d < 3600.0 => 10,
        _ => 0,
    };
    (base + prox_bonus).min(65)
}

/// Executes a Camp & Rest session: ticks down traveling buffs, advances time of day,
/// restores HP/SP/Stamina, and checks for wandering-monster ambushes.
pub fn execute_camp_rest(
    party: &mut Party,
    buffs: &mut ActiveBuffs,
    current_hour: f32,
    duration: CampDuration,
    safety: ZoneSafety,
    nearest_enemy_dist: Option<f32>,
    seed: u64,
) -> CampResult {
    let hours_passed = match duration {
        CampDuration::ShortRest => 2.0,
        CampDuration::FullRest => 8.0,
        CampDuration::WaitUntilDawn => {
            let h = current_hour.rem_euclid(24.0);
            let mut diff = (7.0 - h).rem_euclid(24.0);
            if diff < 1.0 {
                diff = 24.0;
            }
            diff
        }
    };

    let ambush_chance_pct = compute_ambush_chance_pct(safety, duration, nearest_enemy_dist);
    let mut rng = CombatRng::new(seed.wrapping_mul(31).wrapping_add(17));
    let roll = (rng.next_u32() % 100) + 1;
    let ambushed = ambush_chance_pct > 0 && roll <= ambush_chance_pct;

    // Tick down timed traveling buffs (1 in-game hour = 60s of buff duration)
    buffs.tick(hours_passed * 60.0);

    let recovery_frac = if ambushed {
        0.35
    } else if duration == CampDuration::ShortRest {
        0.40
    } else {
        1.0
    };

    for h in &mut party.members {
        if h.hp <= 0 {
            if recovery_frac >= 0.99 {
                h.hp = (h.max_hp / 4).max(1);
            }
        } else {
            let hp_add = ((h.max_hp as f32) * recovery_frac).ceil() as i32;
            h.hp = (h.hp + hp_add).min(h.max_hp);
        }
        let sp_add = ((h.max_sp as f32) * recovery_frac).ceil() as i32;
        h.sp = (h.sp + sp_add).min(h.max_sp);
        let stam_add = ((h.max_stamina as f32) * recovery_frac).ceil() as i32;
        h.stamina = (h.stamina + stam_add).min(h.max_stamina);
    }

    let message = if ambushed {
        format!(
            "AMBUSH! Wandering foes interrupt your camp after {:.0}h! (Partial recovery)",
            (hours_passed * 0.5).max(1.0)
        )
    } else if duration == CampDuration::ShortRest {
        "Short rest (2h) complete — party recovered +40% HP, SP & Stamina.".to_string()
    } else if duration == CampDuration::WaitUntilDawn {
        format!(
            "Camped {hours_passed:.0}h until Dawn — HP, SP & Stamina fully restored!"
        )
    } else {
        "Full 8-hour camp complete — HP, SP & Stamina fully restored!".to_string()
    };

    CampResult {
        hours_passed: if ambushed {
            (hours_passed * 0.5).max(1.0)
        } else {
            hours_passed
        },
        ambushed,
        ambush_chance_pct,
        message,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn safe_haven_never_ambushes_and_full_rest_heals_party() {
        let mut party = Party::default_starter();
        party.members[0].hp = 5;
        party.members[0].sp = 0;
        let mut buffs = ActiveBuffs {
            light_secs: 300.0,
            ..Default::default()
        };
        let res = execute_camp_rest(
            &mut party,
            &mut buffs,
            22.0,
            CampDuration::FullRest,
            ZoneSafety::SafeHaven,
            Some(500.0),
            42,
        );
        assert!(!res.ambushed);
        assert_eq!(res.ambush_chance_pct, 0);
        assert_eq!(party.members[0].hp, party.members[0].max_hp);
        assert_eq!(buffs.light_secs, 0.0);
    }

    #[test]
    fn wait_until_dawn_advances_to_morning() {
        let mut party = Party::default_starter();
        let mut buffs = ActiveBuffs::default();
        let res = execute_camp_rest(
            &mut party,
            &mut buffs,
            23.0,
            CampDuration::WaitUntilDawn,
            ZoneSafety::SafeHaven,
            None,
            7,
        );
        assert!((res.hours_passed - 8.0).abs() < 0.01);
    }
}
