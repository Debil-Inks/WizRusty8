//! Classic Wizardry 8 Locks & Traps Tumbler Mini-Game.

use crate::combat::CombatRng;
use crate::party::Party;
use crate::professions::Profession;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrapKind {
    None,
    PoisonNeedle,
    FireDart,
    AcidSplash,
    BlindingFlash,
    AlarmBell,
}

impl TrapKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::None => "None detected",
            Self::PoisonNeedle => "Poison Needle",
            Self::FireDart => "Fire Dart",
            Self::AcidSplash => "Acid Splash",
            Self::BlindingFlash => "Blinding Flash",
            Self::AlarmBell => "Alarm Bell",
        }
    }

    pub fn danger_hint(self) -> &'static str {
        match self {
            Self::None => "Safe to open",
            Self::PoisonNeedle => "Venomous dart aimed at picker",
            Self::FireDart => "High-damage flame jet",
            Self::AcidSplash => "Corrosive spray hits entire party",
            Self::BlindingFlash => "Stuns & drains picker Stamina",
            Self::AlarmBell => "Summons nearby monsters into ambush!",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LockpickOutcome {
    InProgress,
    Unlocked,
    TrapTriggered,
    Broken,
}

#[derive(Debug, Clone)]
pub struct LockpickState {
    pub target_id: String,
    pub target_name: String,
    pub is_door: bool,
    pub picker_idx: usize,
    pub picker_skill: i32,
    pub difficulty: i32,
    pub pins_set: Vec<bool>,
    pub trap: TrapKind,
    pub trap_inspected: bool,
    pub trap_disarmed: bool,
    pub alarm_triggered: bool,
    pub attempts_left: u8,
    pub status_msg: String,
    pub outcome: LockpickOutcome,
    rng: CombatRng,
}

impl LockpickState {
    pub fn start(
        target_id: impl Into<String>,
        target_name: impl Into<String>,
        is_door: bool,
        party: &Party,
        seed: u64,
    ) -> Self {
        let (picker_idx, picker_skill) = best_lockpicker(party);
        let mut rng = CombatRng::new(seed);
        let pin_count = if is_door { 4 } else { 3 + (rng.next_u32() % 2) as usize };
        let difficulty = 38 + (rng.next_u32() % 24) as i32;
        let trap = match rng.next_u32() % 6 {
            0 => TrapKind::PoisonNeedle,
            1 => TrapKind::FireDart,
            2 => TrapKind::AcidSplash,
            3 => TrapKind::BlindingFlash,
            4 => TrapKind::AlarmBell,
            _ => TrapKind::None,
        };
        let trap_disarmed = trap == TrapKind::None;
        let picker_name = party
            .members
            .get(picker_idx)
            .map(|h| h.name.as_str())
            .unwrap_or("Hero");
        let name = target_name.into();
        Self {
            target_id: target_id.into(),
            target_name: name.clone(),
            is_door,
            picker_idx,
            picker_skill,
            difficulty,
            pins_set: vec![false; pin_count],
            trap,
            trap_inspected: false,
            trap_disarmed,
            alarm_triggered: false,
            attempts_left: 6,
            status_msg: format!(
                "{picker_name} (Lock Skill {picker_skill}) examines {name}. Press I to Inspect Trap or 1-{pin_count} to pick!"
            ),
            outcome: LockpickOutcome::InProgress,
            rng,
        }
    }

    /// Classic Wizardry 8 Trap Inspection: reveals the exact trap mechanism and grants +8 Disarm bonus!
    pub fn inspect_trap(&mut self, party: &Party) -> bool {
        if self.outcome != LockpickOutcome::InProgress {
            return false;
        }
        if self.trap_inspected {
            self.status_msg = format!(
                "Already inspected: {} ({})",
                self.trap.label(),
                self.trap.danger_hint()
            );
            return true;
        }
        let senses = party
            .members
            .get(self.picker_idx)
            .map(|h| h.attributes.senses as i32)
            .unwrap_or(45);
        let roll = self.rng.range(1, 45) + self.picker_skill + senses / 5;
        if roll >= self.difficulty - 6 {
            self.trap_inspected = true;
            if self.trap == TrapKind::None {
                self.status_msg = "Inspection complete: No trap detected — safe to pick!".to_string();
            } else {
                self.status_msg = format!(
                    "TRAP SPOTTED: {}! ({}) — Press D to Disarm (+8 bonus)!",
                    self.trap.label(),
                    self.trap.danger_hint()
                );
            }
            true
        } else {
            self.status_msg = "Inspection inconclusive — try inspecting again or proceed carefully!".to_string();
            false
        }
    }

    /// Attempt to set tumbler pin `pin_idx` (`0..pins_set.len()`). Returns `true` if a pin clicked into place.
    pub fn pick_pin(&mut self, pin_idx: usize, party: &mut Party) -> bool {
        if self.outcome != LockpickOutcome::InProgress || pin_idx >= self.pins_set.len() {
            return false;
        }
        if self.pins_set[pin_idx] {
            self.status_msg = format!("Tumbler #{} is already set!", pin_idx + 1);
            return false;
        }
        let roll = self.rng.range(1, 50) + self.picker_skill;
        if roll >= self.difficulty {
            self.pins_set[pin_idx] = true;
            if self.pins_set.iter().all(|&p| p) {
                if !self.trap_disarmed && self.trap != TrapKind::None {
                    self.trigger_trap(party);
                }
                self.outcome = LockpickOutcome::Unlocked;
                self.status_msg = format!("CLICK! {} unlocked!", self.target_name);
            } else {
                let left = self.pins_set.iter().filter(|&&p| !p).count();
                self.status_msg = format!("Tumbler #{} set! ({left} remaining)", pin_idx + 1);
            }
            true
        } else {
            self.attempts_left = self.attempts_left.saturating_sub(1);
            // Slip resets one random previously set pin
            if let Some(prev) = self.pins_set.iter().position(|&p| p) {
                self.pins_set[prev] = false;
            }
            if self.attempts_left == 0 {
                self.outcome = LockpickOutcome::Broken;
                self.status_msg = "Lockpick jammed! Try forcing [X] or step back [Esc].".to_string();
            } else {
                self.status_msg = format!(
                    "Tumbler #{} slipped! ({} attempts left)",
                    pin_idx + 1,
                    self.attempts_left
                );
            }
            false
        }
    }

    pub fn disarm_trap(&mut self, party: &mut Party) -> bool {
        if self.outcome != LockpickOutcome::InProgress {
            return false;
        }
        if self.trap_disarmed || self.trap == TrapKind::None {
            self.trap_inspected = true;
            self.status_msg = "No active trap to disarm.".to_string();
            return true;
        }
        let inspect_bonus = if self.trap_inspected { 8 } else { 0 };
        let roll = self.rng.range(1, 55) + self.picker_skill + inspect_bonus;
        if roll >= self.difficulty + 4 {
            self.trap_inspected = true;
            self.trap_disarmed = true;
            if let Some(h) = party.members.get_mut(self.picker_idx) {
                h.xp += 25;
                h.skills.locks_and_traps = (h.skills.locks_and_traps + 1).min(100);
            }
            self.status_msg = format!(
                "Disarmed {} trap cleanly! (+25 XP, +1 Locks & Traps)",
                self.trap.label()
            );
            true
        } else {
            self.trigger_trap(party);
            false
        }
    }

    pub fn force_lock(&mut self, party: &mut Party) -> bool {
        if self.outcome != LockpickOutcome::InProgress && self.outcome != LockpickOutcome::Broken {
            return false;
        }
        let best_str = party
            .members
            .iter()
            .filter(|m| m.hp > 0)
            .map(|m| m.attributes.strength as i32)
            .max()
            .unwrap_or(45);
        let roll = self.rng.range(1, 45) + best_str;
        if roll >= self.difficulty + 25 {
            if !self.trap_disarmed && self.trap != TrapKind::None {
                self.trigger_trap(party);
            }
            for p in &mut self.pins_set {
                *p = true;
            }
            self.outcome = LockpickOutcome::Unlocked;
            self.status_msg = format!("SMASH! {} forced open!", self.target_name);
            true
        } else {
            self.status_msg = "The lock holds firm against your shoulder!".to_string();
            false
        }
    }

    fn trigger_trap(&mut self, party: &mut Party) {
        self.trap_inspected = true;
        self.trap_disarmed = true;
        match self.trap {
            TrapKind::None => {}
            TrapKind::PoisonNeedle => {
                let dmg = self.rng.range(5, 11);
                if let Some(h) = party.members.get_mut(self.picker_idx) {
                    h.hp = (h.hp - dmg).max(1);
                    self.status_msg = format!("TRAP! Poison Needle stabs {} for {dmg} dmg!", h.name);
                }
            }
            TrapKind::FireDart => {
                let dmg = self.rng.range(6, 13);
                if let Some(h) = party.members.get_mut(self.picker_idx) {
                    h.hp = (h.hp - dmg).max(1);
                    self.status_msg = format!("TRAP! Fire Dart scorches {} for {dmg} dmg!", h.name);
                }
            }
            TrapKind::AcidSplash => {
                let dmg = self.rng.range(3, 7);
                for h in &mut party.members {
                    if h.hp > 0 {
                        h.hp = (h.hp - dmg).max(1);
                        h.stamina = (h.stamina - 6).max(0);
                    }
                }
                self.status_msg = format!("TRAP! Acid Splash burns the entire party for {dmg} dmg!");
            }
            TrapKind::BlindingFlash => {
                let dmg = self.rng.range(2, 5);
                let stam = self.rng.range(18, 30);
                if let Some(h) = party.members.get_mut(self.picker_idx) {
                    h.hp = (h.hp - dmg).max(1);
                    h.stamina = (h.stamina - stam).max(0);
                    self.status_msg = format!(
                        "TRAP! Blinding Flash stuns {} (-{dmg} HP, -{stam} Stamina)!",
                        h.name
                    );
                }
            }
            TrapKind::AlarmBell => {
                self.alarm_triggered = true;
                self.status_msg =
                    "TRAP! Alarm Bell clangs loudly — nearby monsters rush to ambush!".to_string();
            }
        }
    }
}

pub fn best_lockpicker(party: &Party) -> (usize, i32) {
    let mut best_i = 0usize;
    let mut best_score = 0i32;
    for (i, h) in party.members.iter().enumerate() {
        if h.hp <= 0 {
            continue;
        }
        let class_bonus = match h.profession {
            Profession::Rogue | Profession::Gadgeteer => 14,
            Profession::Bard | Profession::Ninja | Profession::Ranger => 8,
            _ => 2,
        };
        let score = (h.attributes.dexterity as i32 + h.attributes.senses as i32) / 4
            + h.skills.locks_and_traps as i32
            + class_bonus
            + (h.level as i32 * 3);
        if score > best_score {
            best_score = score;
            best_i = i;
        }
    }
    (best_i, best_score)
}
