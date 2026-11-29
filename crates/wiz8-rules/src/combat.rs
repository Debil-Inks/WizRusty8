//! Phase-based Wizardry 8 combat engine (Planning Phase -> Initiative-Ordered Resolution Phase).

use crate::inventory::InventoryItem;
use crate::party::Party;
use crate::professions::SpellSchool;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CombatSpell {
    EnergyBlast,
    Frost,
    Fireball,
    HealWounds,
    Bless,
}

impl CombatSpell {
    pub fn name(self) -> &'static str {
        match self {
            Self::EnergyBlast => "Energy Blast",
            Self::Frost => "Frost",
            Self::Fireball => "Fireball",
            Self::HealWounds => "Heal Wounds",
            Self::Bless => "Bless",
        }
    }

    pub fn sp_cost(self) -> i32 {
        match self {
            Self::EnergyBlast => 2,
            Self::Frost => 2,
            Self::Fireball => 6,
            Self::HealWounds => 3,
            Self::Bless => 4,
        }
    }

    pub fn is_offensive(self) -> bool {
        matches!(self, Self::EnergyBlast | Self::Frost | Self::Fireball)
    }

    pub fn is_aoe(self) -> bool {
        matches!(self, Self::Fireball)
    }

    pub fn default_offensive_for(school: SpellSchool) -> Option<Self> {
        match school {
            SpellSchool::Mage | SpellSchool::AllFour => Some(Self::EnergyBlast),
            SpellSchool::Alchemist => Some(Self::Frost),
            SpellSchool::Psionic => Some(Self::EnergyBlast),
            SpellSchool::Priest => Some(Self::EnergyBlast),
            SpellSchool::None => None,
        }
    }

    pub fn default_support_for(school: SpellSchool) -> Option<Self> {
        match school {
            SpellSchool::Priest | SpellSchool::AllFour | SpellSchool::Alchemist => {
                Some(Self::HealWounds)
            }
            SpellSchool::Mage | SpellSchool::Psionic => Some(Self::Bless),
            SpellSchool::None => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlannedAction {
    Attack { target: usize },
    CastSpell { spell: CombatSpell, target: usize },
    Defend,
    UsePotion,
    Flee,
}

impl PlannedAction {
    pub fn short_label(self) -> String {
        match self {
            Self::Attack { target } => format!("Attack #{}", target + 1),
            Self::CastSpell { spell, .. } => format!("Cast {}", spell.name()),
            Self::Defend => "Defend (+AC)".to_string(),
            Self::UsePotion => "Use Potion".to_string(),
            Self::Flee => "Flee".to_string(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct CombatEnemy {
    pub name: String,
    pub scene_actor_idx: Option<usize>,
    pub hp: i32,
    pub max_hp: i32,
    pub armor_class: i32,
    pub min_dmg: i32,
    pub max_dmg: i32,
    pub speed: i32,
    pub xp_reward: u32,
    pub gold_reward: u32,
}

impl CombatEnemy {
    pub fn is_alive(&self) -> bool {
        self.hp > 0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CombatOutcome {
    Ongoing,
    Victory { xp_each: u32, gold_found: u32, leveled_up: bool },
    Fled,
    Defeat,
}

/// Deterministic xorshift64 PRNG so combat rolls are fast, zero-dep, and unit-testable.
#[derive(Debug, Clone)]
pub struct CombatRng(u64);

impl CombatRng {
    pub fn new(seed: u64) -> Self {
        Self(if seed == 0 { 0x9E37_79B9_7F4A_7C15 } else { seed })
    }

    pub fn next_u32(&mut self) -> u32 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        (x >> 32) as u32
    }

    pub fn range(&mut self, lo: i32, hi: i32) -> i32 {
        if hi <= lo {
            return lo;
        }
        let span = (hi - lo + 1) as u32;
        lo + (self.next_u32() % span) as i32
    }
}

#[derive(Debug, Clone)]
pub struct CombatState {
    pub round: u32,
    pub enemies: Vec<CombatEnemy>,
    pub planned: Vec<PlannedAction>,
    pub active_hero: usize,
    pub selected_target: usize,
    pub blessed_rounds: u8,
    pub log: Vec<String>,
    pub outcome: CombatOutcome,
    pub loot_drop: Option<InventoryItem>,
    pub rng: CombatRng,
}

impl CombatState {
    pub fn start(
        party: &Party,
        enemies: Vec<CombatEnemy>,
        loot_drop: Option<InventoryItem>,
        seed: u64,
    ) -> Self {
        let n = party.members.len();
        let mut planned = Vec::with_capacity(n);
        for _ in 0..n {
            planned.push(PlannedAction::Attack { target: 0 });
        }
        let first_alive = party
            .members
            .iter()
            .position(|m| m.hp > 0)
            .unwrap_or(0);
        let mut log = Vec::new();
        if let Some(first) = enemies.first() {
            log.push(format!(
                "Encounter! {} hostile(s) led by {}!",
                enemies.len(),
                first.name
            ));
        }
        Self {
            round: 1,
            enemies,
            planned,
            active_hero: first_alive,
            selected_target: 0,
            blessed_rounds: 0,
            log,
            outcome: CombatOutcome::Ongoing,
            loot_drop,
            rng: CombatRng::new(seed),
        }
    }

    pub fn push_log(&mut self, msg: String) {
        self.log.push(msg);
        if self.log.len() > 40 {
            let excess = self.log.len() - 40;
            self.log.drain(0..excess);
        }
    }

    pub fn first_living_enemy(&self) -> Option<usize> {
        self.enemies.iter().position(|e| e.is_alive())
    }

    pub fn cycle_target(&mut self) {
        let total = self.enemies.len();
        if total == 0 {
            return;
        }
        for step in 1..=total {
            let cand = (self.selected_target + step) % total;
            if self.enemies[cand].is_alive() {
                self.selected_target = cand;
                break;
            }
        }
    }

    pub fn set_hero_action(&mut self, party: &Party, action: PlannedAction) {
        if self.outcome != CombatOutcome::Ongoing {
            return;
        }
        if self.active_hero < self.planned.len() {
            self.planned[self.active_hero] = action;
        }
        // Advance selection to next living hero for snappy party planning
        let n = party.members.len();
        for step in 1..=n {
            let next = (self.active_hero + step) % n;
            if party.members[next].hp > 0 {
                self.active_hero = next;
                break;
            }
        }
    }

    /// Executes one full Wizardry 8 initiative-ordered combat round.
    /// Returns `(played_weapon_sfx, played_magic_sfx, leveled_up)`.
    pub fn execute_round(&mut self, party: &mut Party) -> (bool, bool, bool) {
        if self.outcome != CombatOutcome::Ongoing {
            return (false, false, false);
        }

        let mut weapon_sfx = false;
        let mut magic_sfx = false;
        let mut defending = vec![false; party.members.len()];

        self.push_log(format!("--- Round {} ---", self.round));

        // Build initiative queue: `(initiative, is_hero, index)`
        let mut queue: Vec<(i32, bool, usize)> = Vec::new();
        for (i, hero) in party.members.iter().enumerate() {
            if hero.hp > 0 {
                let init = hero.attributes.speed as i32
                    + hero.attributes.dexterity as i32 / 2
                    + self.rng.range(1, 20);
                queue.push((init, true, i));
            }
        }
        for (i, enemy) in self.enemies.iter().enumerate() {
            if enemy.is_alive() {
                let init = enemy.speed + self.rng.range(1, 20);
                queue.push((init, false, i));
            }
        }
        queue.sort_by(|a, b| b.0.cmp(&a.0));

        for &(_, is_hero, idx) in &queue {
            if self.outcome != CombatOutcome::Ongoing {
                break;
            }

            if is_hero {
                if party.members[idx].hp <= 0 {
                    continue;
                }
                let action = self.planned[idx];
                match action {
                    PlannedAction::Defend => {
                        defending[idx] = true;
                        let name = party.members[idx].name.clone();
                        self.push_log(format!("{name} takes a defensive stance (+6 AC)."));
                    }
                    PlannedAction::Flee => {
                        let roll = self.rng.range(1, 100);
                        if roll <= 65 {
                            self.push_log("The party breaks contact and retreats!".to_string());
                            self.outcome = CombatOutcome::Fled;
                            return (weapon_sfx, magic_sfx, false);
                        } else {
                            let name = party.members[idx].name.clone();
                            self.push_log(format!("{name} tried to flee, but enemies blocked the exit!"));
                        }
                    }
                    PlannedAction::UsePotion => {
                        if let Some(p_idx) = party.backpack.iter().position(|it| it.is_consumable_heal()) {
                            let item = party.backpack.remove(p_idx);
                            let h = &mut party.members[idx];
                            let heal = 25.min(h.max_hp - h.hp);
                            h.hp += heal;
                            let name = h.name.clone();
                            self.push_log(format!("{name} drinks {} (+{heal} HP).", item.name));
                            magic_sfx = true;
                        } else {
                            let name = party.members[idx].name.clone();
                            self.push_log(format!("{name} reaches for a potion, but the pack has none!"));
                        }
                    }
                    PlannedAction::CastSpell { spell, target } => {
                        let cost = spell.sp_cost();
                        if party.members[idx].sp < cost {
                            let name = party.members[idx].name.clone();
                            self.push_log(format!("{name} lacks SP for {}!", spell.name()));
                            continue;
                        }
                        party.members[idx].sp -= cost;
                        magic_sfx = true;
                        let caster_name = party.members[idx].name.clone();
                        let int_pie = (party.members[idx].attributes.intelligence as i32
                            + party.members[idx].attributes.piety as i32)
                            / 16;

                        match spell {
                            CombatSpell::HealWounds => {
                                // Heal lowest-HP living party member
                                if let Some((t_idx, _)) = party
                                    .members
                                    .iter()
                                    .enumerate()
                                    .filter(|(_, m)| m.hp > 0)
                                    .min_by_key(|(_, m)| m.hp * 100 / m.max_hp.max(1))
                                {
                                    let amount = self.rng.range(10, 18) + int_pie;
                                    let target_h = &mut party.members[t_idx];
                                    let gained = amount.min(target_h.max_hp - target_h.hp);
                                    target_h.hp += gained;
                                    let tname = target_h.name.clone();
                                    self.push_log(format!(
                                        "{caster_name} casts Heal Wounds on {tname} (+{gained} HP)!"
                                    ));
                                }
                            }
                            CombatSpell::Bless => {
                                self.blessed_rounds = 4;
                                self.push_log(format!(
                                    "{caster_name} casts Bless! Party accuracy & AC boosted!"
                                ));
                            }
                            CombatSpell::Fireball => {
                                let base = self.rng.range(14, 24) + int_pie;
                                let mut hits = 0;
                                for e in &mut self.enemies {
                                    if e.is_alive() {
                                        e.hp = (e.hp - base).max(0);
                                        hits += 1;
                                    }
                                }
                                self.push_log(format!(
                                    "{caster_name} hurls Fireball ({base} dmg to {hits} foe(s))!"
                                ));
                            }
                            CombatSpell::EnergyBlast | CombatSpell::Frost => {
                                let t_idx = if self.enemies.get(target).map(|e| e.is_alive()).unwrap_or(false) {
                                    target
                                } else if let Some(first) = self.first_living_enemy() {
                                    first
                                } else {
                                    continue;
                                };
                                let dmg = self.rng.range(8, 16) + int_pie;
                                let ename = self.enemies[t_idx].name.clone();
                                self.enemies[t_idx].hp = (self.enemies[t_idx].hp - dmg).max(0);
                                let killed = !self.enemies[t_idx].is_alive();
                                self.push_log(format!(
                                    "{caster_name} casts {} at {ename} for {dmg} dmg!{}",
                                    spell.name(),
                                    if killed { " SLAIN!" } else { "" }
                                ));
                            }
                        }
                    }
                    PlannedAction::Attack { target } => {
                        let t_idx = if self.enemies.get(target).map(|e| e.is_alive()).unwrap_or(false) {
                            target
                        } else if let Some(first) = self.first_living_enemy() {
                            first
                        } else {
                            continue;
                        };
                        weapon_sfx = true;
                        let h = &party.members[idx];
                        let bless_bonus = if self.blessed_rounds > 0 { 3 } else { 0 };
                        let atk_roll = self.rng.range(1, 20)
                            + (h.attributes.dexterity as i32 / 12)
                            + h.level as i32
                            + bless_bonus;
                        let target_ac = self.enemies[t_idx].armor_class;
                        let hname = h.name.clone();
                        let ename = self.enemies[t_idx].name.clone();

                        if atk_roll >= target_ac {
                            let (lo, hi) = h.equipment.weapon_damage();
                            let str_bonus = (h.attributes.strength as i32 - 40) / 8;
                            let crit = atk_roll >= target_ac + 12;
                            let mut dmg = (self.rng.range(lo as i32, hi as i32) + str_bonus).max(1);
                            if crit {
                                dmg *= 2;
                            }
                            self.enemies[t_idx].hp = (self.enemies[t_idx].hp - dmg).max(0);
                            let slain = !self.enemies[t_idx].is_alive();
                            self.push_log(format!(
                                "{hname} {} {ename} for {dmg} dmg!{}",
                                if crit { "CRITS" } else { "hits" },
                                if slain { " SLAIN!" } else { "" }
                            ));
                        } else {
                            self.push_log(format!("{hname} swings at {ename} and misses."));
                        }
                    }
                }
            } else {
                // Enemy turn
                if !self.enemies[idx].is_alive() {
                    continue;
                }
                let living_heroes: Vec<usize> = party
                    .members
                    .iter()
                    .enumerate()
                    .filter(|(_, m)| m.hp > 0)
                    .map(|(i, _)| i)
                    .collect();
                if living_heroes.is_empty() {
                    break;
                }
                let pick = living_heroes[(self.rng.next_u32() as usize) % living_heroes.len()];
                let enemy = &self.enemies[idx];
                let ename = enemy.name.clone();
                let roll = self.rng.range(1, 20) + 2;
                let hero_ac = party.members[pick].armor_class()
                    + if defending[pick] { 6 } else { 0 }
                    + if self.blessed_rounds > 0 { 2 } else { 0 };
                let hname = party.members[pick].name.clone();
                weapon_sfx = true;
                if roll >= hero_ac {
                    let dmg = self.rng.range(enemy.min_dmg, enemy.max_dmg).max(1);
                    party.members[pick].hp = (party.members[pick].hp - dmg).max(0);
                    let ko = party.members[pick].hp == 0;
                    self.push_log(format!(
                        "{ename} strikes {hname} for {dmg} dmg!{}",
                        if ko { " UNCONSCIOUS!" } else { "" }
                    ));
                } else {
                    self.push_log(format!("{ename} lunges at {hname}, but is deflected!"));
                }
            }
        }

        if self.blessed_rounds > 0 {
            self.blessed_rounds -= 1;
        }

        // Check Victory / Defeat
        let mut any_leveled = false;
        if self.enemies.iter().all(|e| !e.is_alive()) {
            let total_xp: u32 = self.enemies.iter().map(|e| e.xp_reward).sum();
            let total_gold: u32 = self.enemies.iter().map(|e| e.gold_reward).sum();
            let alive_count = party.members.iter().filter(|m| m.hp > 0).count().max(1) as u32;
            let xp_each = (total_xp / alive_count).max(10);
            party.gold += total_gold;

            for h in &mut party.members {
                if h.hp > 0 && h.award_xp(xp_each) {
                    any_leveled = true;
                }
            }
            if let Some(loot) = self.loot_drop.take() {
                self.push_log(format!("Loot found: {}!", loot.name));
                party.backpack.push(loot);
            }
            self.push_log(format!(
                "VICTORY! +{xp_each} XP each, +{total_gold} Gold!{}",
                if any_leveled { " LEVEL UP!" } else { "" }
            ));
            self.outcome = CombatOutcome::Victory {
                xp_each,
                gold_found: total_gold,
                leveled_up: any_leveled,
            };
        } else if party.members.iter().all(|m| m.hp <= 0) {
            self.push_log("Your party has fallen! Press Enter to rally at camp.".to_string());
            self.outcome = CombatOutcome::Defeat;
        } else {
            self.round += 1;
            if let Some(first) = self.first_living_enemy() {
                if !self.enemies[self.selected_target].is_alive() {
                    self.selected_target = first;
                }
            }
        }

        (weapon_sfx, magic_sfx, any_leveled)
    }
}
