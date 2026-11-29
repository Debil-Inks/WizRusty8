//! Phase-based Wizardry 8 combat engine (Milestone 8–10: 5-Zone Formation targeting,
//! weapon reach & enemy distance bands, multi-swing attacks, Power Level 1–7 spells,
//! status effects, elemental VFX cues, practice-by-doing skill gains, and post-battle loot).

use crate::formation::{EnemyRange, FormationZone, WeaponRange};
use crate::inventory::InventoryItem;
use crate::party::Party;
use crate::professions::{Profession, SpellSchool};
use crate::skills::SkillKind;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatusEffect {
    Asleep,
    Paralyzed,
    Poisoned,
    Blinded,
    Nauseated,
    Hexed,
    Insane,
}

impl StatusEffect {
    pub fn tag(self) -> &'static str {
        match self {
            Self::Asleep => "SLP",
            Self::Paralyzed => "PAR",
            Self::Poisoned => "PSN",
            Self::Blinded => "BLD",
            Self::Nauseated => "NAU",
            Self::Hexed => "HEX",
            Self::Insane => "INS",
        }
    }

    pub fn color(self) -> [f32; 4] {
        match self {
            Self::Asleep => [0.46, 0.84, 0.98, 1.0],
            Self::Paralyzed => [0.84, 0.48, 1.0, 1.0],
            Self::Poisoned => [0.38, 0.92, 0.42, 1.0],
            Self::Blinded => [0.72, 0.72, 0.78, 1.0],
            Self::Nauseated => [0.76, 0.86, 0.34, 1.0],
            Self::Hexed => [0.96, 0.42, 0.84, 1.0],
            Self::Insane => [0.98, 0.34, 0.34, 1.0],
        }
    }

    pub fn accuracy_penalty(self) -> i32 {
        match self {
            Self::Blinded => 5,
            Self::Nauseated => 4,
            Self::Hexed => 3,
            _ => 0,
        }
    }

    pub fn ac_penalty(self) -> i32 {
        match self {
            Self::Hexed => 3,
            Self::Blinded => 2,
            _ => 0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CombatSpell {
    EnergyBlast,
    Frost,
    AcidSplash,
    MagicMissiles,
    Fireball,
    NoxiousFumes,
    AcidBomb,
    Web,
    Insanity,
    Sleep,
    Paralyze,
    HealWounds,
    Bless,
    CureCondition,
}

impl CombatSpell {
    pub const OFFENSIVE: [CombatSpell; 11] = [
        CombatSpell::EnergyBlast,
        CombatSpell::Frost,
        CombatSpell::AcidSplash,
        CombatSpell::MagicMissiles,
        CombatSpell::Fireball,
        CombatSpell::NoxiousFumes,
        CombatSpell::AcidBomb,
        CombatSpell::Web,
        CombatSpell::Insanity,
        CombatSpell::Sleep,
        CombatSpell::Paralyze,
    ];

    pub const SUPPORT: [CombatSpell; 3] = [
        CombatSpell::HealWounds,
        CombatSpell::Bless,
        CombatSpell::CureCondition,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::EnergyBlast => "Energy Blast",
            Self::Frost => "Frost",
            Self::AcidSplash => "Acid Splash",
            Self::MagicMissiles => "Magic Missiles",
            Self::Fireball => "Fireball [AoE]",
            Self::NoxiousFumes => "Noxious Fumes [AoE]",
            Self::AcidBomb => "Acid Bomb [AoE]",
            Self::Web => "Web [AoE]",
            Self::Insanity => "Insanity",
            Self::Sleep => "Sleep [AoE]",
            Self::Paralyze => "Paralyze",
            Self::HealWounds => "Heal Wounds",
            Self::Bless => "Bless",
            Self::CureCondition => "Cure Ailments",
        }
    }

    pub fn is_aoe(self) -> bool {
        matches!(
            self,
            Self::Fireball | Self::NoxiousFumes | Self::AcidBomb | Self::Web | Self::Sleep
        )
    }

    pub fn base_sp_cost(self) -> i32 {
        match self {
            Self::EnergyBlast => 2,
            Self::Frost => 2,
            Self::AcidSplash => 2,
            Self::Sleep => 3,
            Self::HealWounds => 3,
            Self::CureCondition => 3,
            Self::Bless => 4,
            Self::MagicMissiles => 4,
            Self::Web => 4,
            Self::Insanity => 4,
            Self::Paralyze => 5,
            Self::NoxiousFumes => 5,
            Self::AcidBomb => 6,
            Self::Fireball => 6,
        }
    }

    pub fn sp_cost(self, power_level: u8) -> i32 {
        self.base_sp_cost() * (power_level.clamp(1, 7) as i32)
    }

    /// RGB color for 3D spell projectile orbs & combat flash VFX.
    pub fn vfx_color(self) -> [f32; 3] {
        match self {
            Self::EnergyBlast | Self::MagicMissiles => [0.52, 0.84, 1.0],
            Self::Frost => [0.38, 0.78, 1.0],
            Self::AcidSplash | Self::AcidBomb => [0.36, 0.94, 0.34],
            Self::NoxiousFumes => [0.64, 0.92, 0.24],
            Self::Fireball => [1.0, 0.45, 0.12],
            Self::Web => [0.88, 0.90, 0.94],
            Self::Sleep | Self::Paralyze | Self::Insanity => [0.82, 0.48, 1.0],
            Self::HealWounds | Self::Bless | Self::CureCondition => [1.0, 0.88, 0.38],
        }
    }

    pub fn is_offensive(self) -> bool {
        matches!(
            self,
            Self::EnergyBlast
                | Self::Frost
                | Self::AcidSplash
                | Self::MagicMissiles
                | Self::Fireball
                | Self::NoxiousFumes
                | Self::AcidBomb
                | Self::Web
                | Self::Insanity
                | Self::Sleep
                | Self::Paralyze
        )
    }

    pub fn next_offensive(cur: Option<Self>) -> Self {
        match cur.and_then(|s| Self::OFFENSIVE.iter().position(|&x| x == s)) {
            Some(i) => Self::OFFENSIVE[(i + 1) % Self::OFFENSIVE.len()],
            None => Self::EnergyBlast,
        }
    }

    pub fn next_support(cur: Option<Self>) -> Self {
        match cur.and_then(|s| Self::SUPPORT.iter().position(|&x| x == s)) {
            Some(i) => Self::SUPPORT[(i + 1) % Self::SUPPORT.len()],
            None => Self::HealWounds,
        }
    }

    pub fn default_offensive_for(school: SpellSchool) -> Option<Self> {
        match school {
            SpellSchool::Mage | SpellSchool::AllFour => Some(Self::EnergyBlast),
            SpellSchool::Alchemist => Some(Self::AcidSplash),
            SpellSchool::Psionic => Some(Self::Sleep),
            SpellSchool::Priest => Some(Self::MagicMissiles),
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
    CastSpell { spell: CombatSpell, power: u8, target: usize },
    UseSpecial { target: usize },
    Defend,
    UsePotion,
    Flee,
}

impl PlannedAction {
    pub fn short_label(self) -> String {
        match self {
            Self::Attack { target } => format!("Attack #{}", target + 1),
            Self::CastSpell { spell, power, .. } => {
                format!("{} PL{} ({}SP)", spell.name(), power, spell.sp_cost(power))
            }
            Self::UseSpecial { .. } => "Special (Song/Item)".to_string(),
            Self::Defend => "Defend (+AC)".to_string(),
            Self::UsePotion => "Use Potion".to_string(),
            Self::Flee => "Flee".to_string(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EnemyAbility {
    PoisonBite,
    AcidSpit,
    WebSnare,
    RangedBolt,
    SpellCaster,
}

impl EnemyAbility {
    pub fn infer(name: &str, model_stem: &str) -> Option<Self> {
        let s = format!("{} {}", name, model_stem).to_ascii_lowercase();
        if s.contains("shaman")
            || s.contains("mage")
            || s.contains("wizard")
            || s.contains("priest")
            || s.contains("templar")
            || s.contains("demon")
            || s.contains("nebdar")
            || s.contains("cultist")
            || s.contains("lich")
        {
            Some(Self::SpellCaster)
        } else if s.contains("slime") || s.contains("vine") || s.contains("acid") {
            Some(Self::AcidSpit)
        } else if s.contains("spider") {
            Some(Self::WebSnare)
        } else if s.contains("scorp") || s.contains("roach") || s.contains("rat") || s.contains("snake") {
            Some(Self::PoisonBite)
        } else if s.contains("savant") || s.contains("android") || s.contains("archer") || s.contains("trang") || s.contains("drone") {
            Some(Self::RangedBolt)
        } else {
            None
        }
    }

    pub fn is_ranged(self) -> bool {
        matches!(self, Self::AcidSpit | Self::RangedBolt | Self::SpellCaster)
    }

    pub fn tag(self) -> &'static str {
        match self {
            Self::PoisonBite => "VENOM",
            Self::AcidSpit => "ACID",
            Self::WebSnare => "WEB",
            Self::RangedBolt => "RANGED",
            Self::SpellCaster => "CASTER",
        }
    }
}

#[derive(Debug, Clone)]
pub struct CombatEnemy {
    pub name: String,
    pub scene_actor_idx: Option<usize>,
    pub level: u8,
    pub hp: i32,
    pub max_hp: i32,
    pub armor_class: i32,
    pub min_dmg: i32,
    pub max_dmg: i32,
    pub attack_rating: i32,
    pub swings: u8,
    pub speed: i32,
    pub xp_reward: u32,
    pub gold_reward: u32,
    pub range: EnemyRange,
    pub ability: Option<EnemyAbility>,
    pub status: Option<(StatusEffect, u8)>,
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

#[derive(Debug, Clone, Copy)]
pub struct RoundEffects {
    pub weapon_sfx: bool,
    pub magic_sfx: bool,
    pub leveled_up: bool,
    pub spell_vfx_color: Option<[f32; 3]>,
    pub spell_is_aoe: bool,
    pub enemy_spell_vfx: Option<[f32; 3]>,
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
    pub power_level: u8,
    pub blessed_rounds: u8,
    pub log: Vec<String>,
    pub outcome: CombatOutcome,
    /// Post-battle loot pool dropped by defeated enemies (claimed in Victory spoils panel).
    pub loot_pool: Vec<InventoryItem>,
    /// Set when fighting a named Wizardry 8 Boss (`Gregor`, `Steelhide`, `Nebdar`, etc.).
    pub boss_title: Option<String>,
    pub boss_fact: Option<(u32, &'static str)>,
    pub is_final_boss: bool,
    pub rng: CombatRng,
}

impl CombatState {
    pub fn start(
        party: &Party,
        enemies: Vec<CombatEnemy>,
        loot_pool: Vec<InventoryItem>,
        seed: u64,
    ) -> Self {
        let n = party.members.len();
        let mut planned = Vec::with_capacity(n);
        for h in &party.members {
            // Smart default action: Rear pure casters default to offensive spell if they have SP!
            if h.formation == FormationZone::Rear
                && h.max_sp > 0
                && h.equipment.weapon_range() == WeaponRange::Short
            {
                if let Some(sp) = CombatSpell::default_offensive_for(h.profession.spell_school()) {
                    planned.push(PlannedAction::CastSpell {
                        spell: sp,
                        power: 1,
                        target: 0,
                    });
                    continue;
                }
            }
            planned.push(PlannedAction::Attack { target: 0 });
        }
        let first_alive = party.members.iter().position(|m| m.hp > 0).unwrap_or(0);
        let mut log = Vec::new();
        if let Some(first) = enemies.first() {
            log.push(format!(
                "Encounter! {} hostile(s) led by {} (Lvl {}, {})!",
                enemies.len(),
                first.name,
                first.level,
                first.range.label()
            ));
        }
        Self {
            round: 1,
            enemies,
            planned,
            active_hero: first_alive,
            selected_target: 0,
            power_level: 1,
            blessed_rounds: 0,
            log,
            outcome: CombatOutcome::Ongoing,
            loot_pool,
            boss_title: None,
            boss_fact: None,
            is_final_boss: false,
            rng: CombatRng::new(seed),
        }
    }

    /// Claims one item from the post-battle loot pool into the party backpack.
    pub fn take_loot_item(&mut self, idx: usize, party: &mut Party) -> Option<String> {
        if idx >= self.loot_pool.len() {
            return None;
        }
        let item = self.loot_pool.remove(idx);
        let name = item.name.clone();
        party.backpack.push(item);
        Some(name)
    }

    /// Claims all remaining post-battle loot items into the party backpack.
    pub fn take_all_loot(&mut self, party: &mut Party) -> usize {
        let count = self.loot_pool.len();
        party.backpack.append(&mut self.loot_pool);
        count
    }

    /// Returns whether hero `hero_idx` can strike `target_idx` with their equipped weapon from their formation zone.
    pub fn hero_can_reach(&self, party: &Party, hero_idx: usize, target_idx: usize) -> bool {
        let Some(hero) = party.members.get(hero_idx) else {
            return false;
        };
        let Some(enemy) = self.enemies.get(target_idx) else {
            return false;
        };
        let has_frontline = party.members.iter().any(|m| {
            m.hp > 0
                && matches!(
                    m.formation,
                    FormationZone::Front | FormationZone::Left | FormationZone::Right
                )
        });
        if !has_frontline && enemy.range == EnemyRange::Close {
            return true;
        }
        enemy.range.can_hero_strike(hero.formation, hero.equipment.weapon_range())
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

    pub fn adjust_power_level(&mut self, delta: i8) {
        self.power_level = (self.power_level as i8 + delta).clamp(1, 7) as u8;
        if let Some(PlannedAction::CastSpell { spell, target, .. }) =
            self.planned.get(self.active_hero).copied()
        {
            self.planned[self.active_hero] = PlannedAction::CastSpell {
                spell,
                power: self.power_level,
                target,
            };
        }
    }

    pub fn set_hero_action(&mut self, party: &Party, action: PlannedAction) {
        if self.outcome != CombatOutcome::Ongoing {
            return;
        }
        if self.active_hero < self.planned.len() {
            self.planned[self.active_hero] = action;
        }
        let n = party.members.len();
        for step in 1..=n {
            let next = (self.active_hero + step) % n;
            if party.members[next].hp > 0 {
                self.active_hero = next;
                break;
            }
        }
    }

    /// Sets spell without immediately jumping away so players can cycle S/D and adjust PL 1–7.
    pub fn set_hero_spell_stay(&mut self, action: PlannedAction) {
        if self.outcome != CombatOutcome::Ongoing {
            return;
        }
        if self.active_hero < self.planned.len() {
            self.planned[self.active_hero] = action;
        }
    }

    /// Executes one full Wizardry 8 initiative-ordered combat round.
    pub fn execute_round(&mut self, party: &mut Party) -> RoundEffects {
        let mut fx = RoundEffects {
            weapon_sfx: false,
            magic_sfx: false,
            leveled_up: false,
            spell_vfx_color: None,
            spell_is_aoe: false,
            enemy_spell_vfx: None,
        };
        if self.outcome != CombatOutcome::Ongoing {
            return fx;
        }

        let mut defending = vec![false; party.members.len()];
        self.push_log(format!("--- Round {} ---", self.round));

        // Build initiative queue: `(initiative, is_hero, index)`
        let mut queue: Vec<(i32, bool, usize)> = Vec::new();
        for (i, hero) in party.members.iter().enumerate() {
            if hero.hp > 0 {
                let init = hero.attributes.speed as i32
                    + hero.attributes.dexterity as i32 / 2
                    + hero.equipment.weapon_initiative() * 2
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
                // Tick & enforce hero status effects (Asleep, Paralyzed, Poisoned, Nauseated, Blinded, Hexed, Insane)
                let hero_acc_pen = party.members[idx]
                    .status
                    .map(|(eff, _)| eff.accuracy_penalty())
                    .unwrap_or(0);
                if let Some((eff, turns)) = party.members[idx].status {
                    party.members[idx].status = if turns > 1 {
                        Some((eff, turns - 1))
                    } else {
                        None
                    };
                    let hn = party.members[idx].name.clone();
                    match eff {
                        StatusEffect::Asleep => {
                            self.push_log(format!("{hn} is ASLEEP and misses their turn!"));
                            continue;
                        }
                        StatusEffect::Paralyzed => {
                            self.push_log(format!("{hn} is PARALYZED and cannot move!"));
                            continue;
                        }
                        StatusEffect::Poisoned => {
                            let pdmg = 3;
                            party.members[idx].hp = (party.members[idx].hp - pdmg).max(1);
                            self.push_log(format!("{hn} suffers {pdmg} poison dmg!"));
                        }
                        StatusEffect::Nauseated => {
                            party.members[idx].stamina = (party.members[idx].stamina - 4).max(0);
                            self.push_log(format!("{hn} is NAUSEATED (-4 accuracy, -4 Stamina)!"));
                        }
                        StatusEffect::Insane => {
                            if self.rng.range(1, 100) <= 50 {
                                self.push_log(format!("{hn} babbles in INSANITY and loses their turn!"));
                                continue;
                            }
                        }
                        StatusEffect::Blinded | StatusEffect::Hexed => {}
                    }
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
                            return fx;
                        } else {
                            let name = party.members[idx].name.clone();
                            self.push_log(format!("{name} tried to flee, but foes blocked the exit!"));
                        }
                    }
                    PlannedAction::UsePotion => {
                        if let Some(p_idx) =
                            party.backpack.iter().position(|it| it.is_consumable_heal())
                        {
                            let item = party.backpack.remove(p_idx);
                            let (hp_amt, sp_amt, stm_amt) = item.potion_restore_amounts();
                            let h = &mut party.members[idx];
                            let hp_g = hp_amt.min(h.max_hp - h.hp).max(0);
                            let sp_g = sp_amt.min(h.max_sp - h.sp).max(0);
                            let stm_g = stm_amt.min(h.max_stamina - h.stamina).max(0);
                            h.hp += hp_g;
                            h.sp += sp_g;
                            h.stamina += stm_g;
                            h.status = None;
                            let name = h.name.clone();
                            let effect = if sp_g > 0 {
                                format!("+{sp_g} SP")
                            } else if stm_g > 0 {
                                format!("+{stm_g} STM")
                            } else {
                                format!("+{hp_g} HP")
                            };
                            self.push_log(format!("{name} drinks {} ({effect}).", item.name));
                            fx.magic_sfx = true;
                        } else {
                            let name = party.members[idx].name.clone();
                            self.push_log(format!("{name} has no potions left!"));
                        }
                    }
                    PlannedAction::UseSpecial { target } => {
                        let hero_prof = party.members[idx].profession;
                        let hero_name = party.members[idx].name.clone();
                        let hero_lvl = party.members[idx].level as i32;

                        // 1. Bard reusable Musical Instrument (`cat=13`) using Stamina!
                        if hero_prof == Profession::Bard {
                            if let Some(inst) = party.backpack.iter().find(|i| i.is_instrument()).cloned() {
                                if party.members[idx].stamina >= 12 {
                                    party.members[idx].stamina -= 12;
                                    party.members[idx].skills.practice(SkillKind::Wizardry, 1);
                                    fx.magic_sfx = true;
                                    let low = inst.name.to_ascii_lowercase();
                                    if low.contains("lute") {
                                        fx.spell_vfx_color = Some([0.82, 0.48, 1.0]);
                                        let mut slept = 0;
                                        for e in &mut self.enemies {
                                            if e.is_alive() && self.rng.range(1, 100) <= 68 + hero_lvl * 3 {
                                                e.status = Some((StatusEffect::Asleep, 2));
                                                slept += 1;
                                            }
                                        }
                                        self.push_log(format!(
                                            "{hero_name} plays {}: Lullaby puts {slept} foe(s) to SLEEP!",
                                            inst.name
                                        ));
                                    } else if low.contains("lyre") || low.contains("angel") || low.contains("dulcimer") {
                                        fx.spell_vfx_color = Some([1.0, 0.88, 0.38]);
                                        self.blessed_rounds = 4;
                                        for m in &mut party.members {
                                            if m.hp > 0 {
                                                m.hp = (m.hp + 12 + hero_lvl * 2).min(m.max_hp);
                                            }
                                        }
                                        self.push_log(format!(
                                            "{hero_name} plays {}: Party BLESSED & healed!",
                                            inst.name
                                        ));
                                    } else {
                                        fx.spell_vfx_color = Some([0.46, 0.84, 1.0]);
                                        let dmg = self.rng.range(10, 18) + hero_lvl * 2;
                                        let mut hits = 0;
                                        for e in &mut self.enemies {
                                            if e.is_alive() {
                                                e.hp = (e.hp - dmg).max(0);
                                                hits += 1;
                                            }
                                        }
                                        self.push_log(format!(
                                            "{hero_name} plays {}: Sonic blast ({dmg} dmg to {hits} foes)!",
                                            inst.name
                                        ));
                                    }
                                    continue;
                                }
                            }
                        }

                        // 2. Gadgeteer reusable Gadget (`cat=14`) using Stamina!
                        if hero_prof == Profession::Gadgeteer {
                            if let Some(gad) = party.backpack.iter().find(|i| i.is_gadget()).cloned() {
                                if party.members[idx].stamina >= 14 {
                                    party.members[idx].stamina -= 14;
                                    party.members[idx].skills.practice(SkillKind::LocksAndTraps, 1);
                                    fx.magic_sfx = true;
                                    fx.spell_vfx_color = Some([0.45, 0.90, 1.0]);
                                    let dmg = self.rng.range(12, 22) + hero_lvl * 2;
                                    let mut hits = 0;
                                    for e in &mut self.enemies {
                                        if e.is_alive() {
                                            e.hp = (e.hp - dmg).max(0);
                                            if e.is_alive() && self.rng.range(1, 100) <= 35 {
                                                e.status = Some((StatusEffect::Paralyzed, 1));
                                            }
                                            hits += 1;
                                        }
                                    }
                                    self.push_log(format!(
                                        "{hero_name} fires {}: Shockwave deals {dmg} dmg to {hits} foe(s)!",
                                        gad.name
                                    ));
                                    continue;
                                }
                            }
                        }

                        // 3. Any Hero: Usable Bomb/Stix (`cat=15`), Scroll (`cat=20`), or Powder (`cat=18`)!
                        if let Some(sp_idx) = party
                            .backpack
                            .iter()
                            .position(|i| i.is_bomb_or_stix() || i.is_scroll() || i.is_powder())
                        {
                            let item = party.backpack.remove(sp_idx);
                            let low = item.name.to_ascii_lowercase();
                            fx.magic_sfx = true;
                            if low.contains("resurrect") {
                                fx.spell_vfx_color = Some([1.0, 0.92, 0.45]);
                                if let Some(ko) = party.members.iter_mut().find(|m| m.hp <= 0) {
                                    ko.hp = (ko.max_hp / 2).max(10);
                                    let kn = ko.name.clone();
                                    self.push_log(format!("{hero_name} uses {}: {kn} is REVIVED!", item.name));
                                } else {
                                    self.push_log(format!("{hero_name} uses {} — all heroes stand!", item.name));
                                }
                            } else if low.contains("heal") {
                                fx.spell_vfx_color = Some([1.0, 0.88, 0.38]);
                                for m in &mut party.members {
                                    if m.hp > 0 {
                                        m.hp = (m.hp + 30).min(m.max_hp);
                                    }
                                }
                                self.push_log(format!("{hero_name} reads {}: Entire party healed +30 HP!", item.name));
                            } else if low.contains("faerie") || low.contains("flash") || low.contains("terror") || low.contains("slow") {
                                fx.spell_vfx_color = Some([0.82, 0.48, 1.0]);
                                let mut cnt = 0;
                                for e in &mut self.enemies {
                                    if e.is_alive() && self.rng.range(1, 100) <= 70 {
                                        e.status = Some((StatusEffect::Asleep, 2));
                                        cnt += 1;
                                    }
                                }
                                self.push_log(format!("{hero_name} uses {}: {cnt} foe(s) incapacitated!", item.name));
                            } else if low.contains("icicle") || low.contains("freeze") {
                                fx.spell_vfx_color = Some([0.38, 0.78, 1.0]);
                                let dmg = self.rng.range(14, 24);
                                let mut hits = 0;
                                for e in &mut self.enemies {
                                    if e.is_alive() {
                                        e.hp = (e.hp - dmg).max(0);
                                        if e.is_alive() && self.rng.range(1, 100) <= 40 {
                                            e.status = Some((StatusEffect::Paralyzed, 1));
                                        }
                                        hits += 1;
                                    }
                                }
                                self.push_log(format!("{hero_name} unleashes {}: {dmg} frost dmg to {hits} foe(s)!", item.name));
                            } else if low.contains("fire") || low.contains("rocket") || low.contains("whipping") {
                                fx.spell_vfx_color = Some([1.0, 0.45, 0.12]);
                                let dmg = self.rng.range(16, 28);
                                let mut hits = 0;
                                for e in &mut self.enemies {
                                    if e.is_alive() {
                                        e.hp = (e.hp - dmg).max(0);
                                        hits += 1;
                                    }
                                }
                                self.push_log(format!("{hero_name} unleashes {}: {dmg} fire dmg to {hits} foe(s)!", item.name));
                            } else if let Some(ti) = self.resolve_enemy_target(target) {
                                fx.spell_vfx_color = Some([0.52, 0.84, 1.0]);
                                let dmg = self.rng.range(14, 24);
                                let ename = self.enemies[ti].name.clone();
                                self.enemies[ti].hp = (self.enemies[ti].hp - dmg).max(0);
                                self.push_log(format!("{hero_name} uses {} on {ename} for {dmg} dmg!", item.name));
                            }
                        } else {
                            self.push_log(format!(
                                "{hero_name} has no instrument/gadget/bomb/scroll ready!"
                            ));
                        }
                    }
                    PlannedAction::CastSpell {
                        spell,
                        power,
                        target,
                    } => {
                        let pl = power.clamp(1, 7);
                        let cost = spell.sp_cost(pl);
                        if party.members[idx].sp < cost {
                            let name = party.members[idx].name.clone();
                            self.push_log(format!(
                                "{name} lacks SP for {} PL{pl} ({cost} SP)!",
                                spell.name()
                            ));
                            continue;
                        }
                        party.members[idx].sp -= cost;
                        fx.magic_sfx = true;
                        fx.spell_vfx_color = Some(spell.vfx_color());
                        if spell.is_aoe() {
                            fx.spell_is_aoe = true;
                        }

                        // Practice-by-doing magic skill gain!
                        let magic_skill_kind = match spell {
                            CombatSpell::HealWounds
                            | CombatSpell::Bless
                            | CombatSpell::CureCondition => SkillKind::Divinity,
                            _ => SkillKind::Wizardry,
                        };
                        party.members[idx].skills.practice(magic_skill_kind, 1);

                        let caster_name = party.members[idx].name.clone();
                        let skill_bonus =
                            party.members[idx].skills.get(magic_skill_kind) as i32 / 6;
                        let stat_bonus = (party.members[idx].attributes.intelligence as i32
                            + party.members[idx].attributes.piety as i32)
                            / 16
                            + skill_bonus;
                        let pl_scale = pl as i32;

                        match spell {
                            CombatSpell::HealWounds => {
                                if let Some((t_idx, _)) = party
                                    .members
                                    .iter()
                                    .enumerate()
                                    .filter(|(_, m)| m.hp > 0)
                                    .min_by_key(|(_, m)| m.hp * 100 / m.max_hp.max(1))
                                {
                                    let amount =
                                        (self.rng.range(8, 15) * pl_scale) + stat_bonus;
                                    let target_h = &mut party.members[t_idx];
                                    let gained = amount.min(target_h.max_hp - target_h.hp);
                                    target_h.hp += gained;
                                    let tname = target_h.name.clone();
                                    self.push_log(format!(
                                        "{caster_name} casts Heal Wounds PL{pl} on {tname} (+{gained} HP)!"
                                    ));
                                }
                            }
                            CombatSpell::Bless => {
                                self.blessed_rounds = (2 + pl * 2).min(12);
                                self.push_log(format!(
                                    "{caster_name} casts Bless PL{pl}! Party accuracy & AC boosted!"
                                ));
                            }
                            CombatSpell::CureCondition => {
                                for m in &mut party.members {
                                    m.status = None;
                                }
                                self.push_log(format!(
                                    "{caster_name} casts Cure Poison! Party ailments cleansed!"
                                ));
                            }
                            CombatSpell::Fireball => {
                                let base = (self.rng.range(10, 18) * pl_scale) + stat_bonus;
                                let mut hits = 0;
                                for e in &mut self.enemies {
                                    if e.is_alive() {
                                        e.hp = (e.hp - base).max(0);
                                        hits += 1;
                                    }
                                }
                                self.push_log(format!(
                                    "{caster_name} hurls Fireball PL{pl} ({base} dmg to {hits} foe(s))!"
                                ));
                            }
                            CombatSpell::NoxiousFumes => {
                                let base = (self.rng.range(5, 11) * pl_scale) + stat_bonus / 2;
                                let mut hits = 0;
                                let mut sick = 0;
                                for e in &mut self.enemies {
                                    if e.is_alive() {
                                        e.hp = (e.hp - base).max(0);
                                        hits += 1;
                                        if e.is_alive() && self.rng.range(1, 100) <= 60 + pl_scale * 5 {
                                            e.status = Some((StatusEffect::Nauseated, 2 + pl));
                                            sick += 1;
                                        }
                                    }
                                }
                                self.push_log(format!(
                                    "{caster_name} conjures Noxious Fumes PL{pl}: {base} dmg to {hits} foe(s), {sick} NAUSEATED!"
                                ));
                            }
                            CombatSpell::AcidBomb => {
                                let base = (self.rng.range(8, 15) * pl_scale) + stat_bonus;
                                let mut hits = 0;
                                for e in &mut self.enemies {
                                    if e.is_alive() {
                                        e.hp = (e.hp - base).max(0);
                                        e.armor_class = (e.armor_class - 1).max(4);
                                        if e.is_alive() && self.rng.range(1, 100) <= 55 + pl_scale * 5 {
                                            e.status = Some((StatusEffect::Poisoned, 2 + pl));
                                        }
                                        hits += 1;
                                    }
                                }
                                self.push_log(format!(
                                    "{caster_name} hurls Acid Bomb PL{pl}: {base} corrosive dmg & -AC to {hits} foe(s)!"
                                ));
                            }
                            CombatSpell::Web => {
                                let mut snared = 0;
                                for e in &mut self.enemies {
                                    if e.is_alive() && self.rng.range(1, 100) <= 50 + pl_scale * 6 {
                                        e.status = Some((StatusEffect::Paralyzed, 1 + (pl / 2).max(1)));
                                        snared += 1;
                                    }
                                }
                                self.push_log(format!(
                                    "{caster_name} casts Web PL{pl}: {snared} foe(s) entangled & PARALYZED!"
                                ));
                            }
                            CombatSpell::Insanity => {
                                if let Some(ti) = self.resolve_enemy_target(target) {
                                    let ename = self.enemies[ti].name.clone();
                                    let eff = if self.rng.range(1, 100) <= 65 {
                                        StatusEffect::Insane
                                    } else {
                                        StatusEffect::Hexed
                                    };
                                    self.enemies[ti].status = Some((eff, 2 + pl));
                                    self.push_log(format!(
                                        "{caster_name} casts Insanity PL{pl}: {ename} is [{}]!",
                                        eff.tag()
                                    ));
                                }
                            }
                            CombatSpell::Sleep => {
                                let mut affected = 0;
                                for e in &mut self.enemies {
                                    if e.is_alive() && self.rng.range(1, 100) <= 55 + pl_scale * 6 {
                                        e.status = Some((StatusEffect::Asleep, 1 + pl));
                                        affected += 1;
                                    }
                                }
                                self.push_log(format!(
                                    "{caster_name} casts Sleep PL{pl}: {affected} foe(s) fall asleep!"
                                ));
                            }
                            CombatSpell::Paralyze => {
                                let t_idx = self.resolve_enemy_target(target);
                                if let Some(ti) = t_idx {
                                    let ename = self.enemies[ti].name.clone();
                                    self.enemies[ti].status =
                                        Some((StatusEffect::Paralyzed, 1 + pl));
                                    self.push_log(format!(
                                        "{caster_name} casts Paralyze PL{pl}: {ename} is PARALYZED!"
                                    ));
                                }
                            }
                            CombatSpell::EnergyBlast
                            | CombatSpell::Frost
                            | CombatSpell::AcidSplash
                            | CombatSpell::MagicMissiles => {
                                if let Some(ti) = self.resolve_enemy_target(target) {
                                    let dmg = (self.rng.range(7, 14) * pl_scale) + stat_bonus;
                                    let ename = self.enemies[ti].name.clone();
                                    self.enemies[ti].hp = (self.enemies[ti].hp - dmg).max(0);
                                    if spell == CombatSpell::AcidSplash && self.enemies[ti].is_alive() {
                                        self.enemies[ti].status =
                                            Some((StatusEffect::Poisoned, 2 + pl));
                                    } else if spell == CombatSpell::Frost
                                        && self.enemies[ti].is_alive()
                                        && self.rng.range(1, 100) <= 30 + pl_scale * 5
                                    {
                                        self.enemies[ti].status =
                                            Some((StatusEffect::Paralyzed, 1));
                                    }
                                    let killed = !self.enemies[ti].is_alive();
                                    self.push_log(format!(
                                        "{caster_name} casts {} PL{pl} at {ename} for {dmg} dmg!{}",
                                        spell.name(),
                                        if killed { " SLAIN!" } else { "" }
                                    ));
                                }
                            }
                        }
                    }
                    PlannedAction::Attack { target } => {
                        let Some(t_idx) = self.resolve_enemy_target(target) else {
                            continue;
                        };
                        let in_reach = self.hero_can_reach(party, idx, t_idx);
                        if !in_reach {
                            let hname = party.members[idx].name.clone();
                            let ename = self.enemies[t_idx].name.clone();
                            let w_rng = party.members[idx].equipment.weapon_range().label();
                            let e_rng = self.enemies[t_idx].range.label();
                            self.push_log(format!(
                                "{hname} ({}, {w_rng}) cannot reach {ename} ({e_rng})!",
                                party.members[idx].formation.badge()
                            ));
                            continue;
                        }
                        fx.weapon_sfx = true;
                        let h = &mut party.members[idx];
                        let w_range = h.equipment.weapon_range();
                        let is_ranged = matches!(w_range, WeaponRange::Thrown | WeaponRange::Long);
                        let atk_skill_kind = if is_ranged {
                            SkillKind::Ranged
                        } else {
                            SkillKind::CloseCombat
                        };
                        let skill_bonus = h.skills.get(atk_skill_kind) as i32 / 8;
                        let weapon_to_hit = h.equipment.weapon_to_hit();
                        let bless_bonus = if self.blessed_rounds > 0 { 3 } else { 0 };
                        let sleeping_bonus = if matches!(
                            self.enemies[t_idx].status,
                            Some((StatusEffect::Asleep | StatusEffect::Paralyzed, _))
                        ) {
                            6
                        } else {
                            0
                        };
                        let swings = if h.attributes.speed >= 65 || h.skills.weaponry >= 30 || h.level >= 4 {
                            2
                        } else {
                            1
                        };
                        let target_ac = (self.enemies[t_idx].armor_class
                            - self.enemies[t_idx]
                                .status
                                .map(|(e, _)| e.ac_penalty())
                                .unwrap_or(0))
                        .max(2);
                        let hname = h.name.clone();
                        let ename = self.enemies[t_idx].name.clone();
                        let (lo, hi) = h.equipment.weapon_damage();
                        let str_bonus = if is_ranged {
                            (h.attributes.dexterity as i32 - 40) / 8
                                + (h.skills.ranged as i32 / 12)
                        } else {
                            (h.attributes.strength as i32 - 40) / 8
                                + (h.skills.weaponry as i32 / 12)
                        };

                        let mut total_dmg = 0i32;
                        let mut hits = 0u8;
                        let mut crits = 0u8;
                        for _ in 0..swings {
                            if !self.enemies[t_idx].is_alive() {
                                break;
                            }
                            let atk_roll = self.rng.range(1, 20)
                                + (h.attributes.dexterity as i32 / 10)
                                + h.level as i32
                                + skill_bonus
                                + weapon_to_hit
                                + bless_bonus
                                + sleeping_bonus
                                - hero_acc_pen;
                            if atk_roll >= target_ac {
                                hits += 1;
                                h.skills.practice(atk_skill_kind, 1);
                                let crit = atk_roll >= target_ac + 11;
                                let mut dmg =
                                    (self.rng.range(lo as i32, hi as i32) + str_bonus).max(1);
                                if crit {
                                    dmg *= 2;
                                    crits += 1;
                                }
                                total_dmg += dmg;
                                self.enemies[t_idx].hp = (self.enemies[t_idx].hp - dmg).max(0);
                                if matches!(
                                    self.enemies[t_idx].status,
                                    Some((StatusEffect::Asleep, _))
                                ) {
                                    self.enemies[t_idx].status = None;
                                }
                            }
                        }

                        if hits > 0 {
                            let slain = !self.enemies[t_idx].is_alive();
                            let verb = if crits > 0 {
                                "CRITS"
                            } else if is_ranged {
                                "shoots"
                            } else {
                                "hits"
                            };
                            let multi = if hits > 1 {
                                format!(" ({hits}x)")
                            } else {
                                String::new()
                            };
                            self.push_log(format!(
                                "{hname} {verb} {ename}{multi} for {total_dmg} dmg!{}",
                                if slain { " SLAIN!" } else { "" }
                            ));
                        } else {
                            self.push_log(format!(
                                "{hname} {} at {ename} and misses.",
                                if is_ranged { "fires" } else { "swings" }
                            ));
                        }
                    }
                }
            } else {
                // Enemy turn
                if !self.enemies[idx].is_alive() {
                    continue;
                }
                // Check enemy status effect
                let enemy_acc_pen = self.enemies[idx]
                    .status
                    .map(|(eff, _)| eff.accuracy_penalty())
                    .unwrap_or(0);
                if let Some((eff, turns)) = self.enemies[idx].status {
                    let next_status = if turns > 1 {
                        Some((eff, turns - 1))
                    } else {
                        None
                    };
                    self.enemies[idx].status = next_status;
                    let ename = self.enemies[idx].name.clone();
                    match eff {
                        StatusEffect::Asleep => {
                            self.push_log(format!("{ename} sleeps soundly and skips its turn."));
                            continue;
                        }
                        StatusEffect::Paralyzed => {
                            self.push_log(format!("{ename} is paralyzed and cannot act!"));
                            continue;
                        }
                        StatusEffect::Poisoned => {
                            let pdmg = 5;
                            self.enemies[idx].hp = (self.enemies[idx].hp - pdmg).max(0);
                            let dead = !self.enemies[idx].is_alive();
                            self.push_log(format!(
                                "{ename} takes {pdmg} acid/poison dmg!{}",
                                if dead { " SLAIN!" } else { "" }
                            ));
                            if dead {
                                continue;
                            }
                        }
                        StatusEffect::Insane => {
                            if self.rng.range(1, 100) <= 50 {
                                self.push_log(format!("{ename} raves in INSANITY and loses its turn!"));
                                continue;
                            }
                        }
                        StatusEffect::Blinded | StatusEffect::Nauseated | StatusEffect::Hexed => {}
                    }
                }

                // Enemy SpellCaster AI: holds Mid/Far range and casts real AoE/Debuff spells at the party!
                let enemy_range = self.enemies[idx].range;
                let enemy_ability = self.enemies[idx].ability;
                if enemy_ability == Some(EnemyAbility::SpellCaster) && self.rng.range(1, 100) <= 60 {
                    let ename = self.enemies[idx].name.clone();
                    let elvl = self.enemies[idx].level as i32;
                    fx.magic_sfx = true;
                    let spell_pick = self.rng.range(0, 3);
                    match spell_pick {
                        0 => {
                            // Enemy Fireball (hits up to 3 living heroes!)
                            fx.enemy_spell_vfx = Some([1.0, 0.42, 0.12]);
                            let dmg = self.rng.range(5, 10) + elvl;
                            let mut hits = 0;
                            for m in &mut party.members {
                                if m.hp > 0 && hits < 3 {
                                    m.hp = (m.hp - dmg).max(0);
                                    hits += 1;
                                }
                            }
                            self.push_log(format!(
                                "{ename} casts FIREBALL! {dmg} fire dmg to {hits} heroes!"
                            ));
                        }
                        1 => {
                            // Enemy Noxious Cloud (damage + Nauseated/Poisoned)
                            fx.enemy_spell_vfx = Some([0.48, 0.92, 0.28]);
                            let dmg = self.rng.range(3, 6) + (elvl / 2);
                            let mut sick = 0;
                            for m in &mut party.members {
                                if m.hp > 0 {
                                    m.hp = (m.hp - dmg).max(1);
                                    if self.rng.range(1, 100) <= 32 {
                                        m.status = Some((StatusEffect::Nauseated, 2));
                                        sick += 1;
                                    }
                                }
                            }
                            self.push_log(format!(
                                "{ename} casts NOXIOUS CLOUD ({dmg} dmg, {sick} NAUSEATED)!"
                            ));
                        }
                        2 => {
                            // Enemy Hex / Blinding Curse on a random living hero
                            fx.enemy_spell_vfx = Some([0.86, 0.42, 1.0]);
                            if let Some(pick) = self.pick_formation_target(party, true) {
                                let eff = if self.rng.range(0, 1) == 0 {
                                    StatusEffect::Hexed
                                } else {
                                    StatusEffect::Blinded
                                };
                                party.members[pick].status = Some((eff, 3));
                                let hname = party.members[pick].name.clone();
                                self.push_log(format!(
                                    "{ename} curses {hname} with [{}]!",
                                    eff.tag()
                                ));
                            }
                        }
                        _ => {
                            // Enemy Frost Bolt (single target + paralyze chance)
                            fx.enemy_spell_vfx = Some([0.38, 0.80, 1.0]);
                            if let Some(pick) = self.pick_formation_target(party, true) {
                                let dmg = self.rng.range(6, 12) + elvl;
                                party.members[pick].hp = (party.members[pick].hp - dmg).max(0);
                                let mut extra = "";
                                if party.members[pick].hp > 0 && self.rng.range(1, 100) <= 25 {
                                    party.members[pick].status = Some((StatusEffect::Paralyzed, 1));
                                    extra = " [PARALYZED!]";
                                }
                                let hname = party.members[pick].name.clone();
                                self.push_log(format!(
                                    "{ename} fires FROST BOLT at {hname} for {dmg} dmg!{extra}"
                                ));
                            }
                        }
                    }
                    continue;
                }

                // If enemy is at Far/Mid range and lacks a ranged ability, it advances closer!
                let ranged_attack = enemy_range != EnemyRange::Close
                    && enemy_ability.map(|a| a.is_ranged()).unwrap_or(false);
                if enemy_range != EnemyRange::Close && !ranged_attack {
                    let next_r = enemy_range.advance();
                    self.enemies[idx].range = next_r;
                    let ename = self.enemies[idx].name.clone();
                    self.push_log(format!(
                        "{ename} charges forward to {} range!",
                        next_r.label()
                    ));
                    continue;
                }

                // Weighted hero targeting by 5-Zone Formation!
                let Some(pick) = self.pick_formation_target(party, ranged_attack) else {
                    break;
                };

                let ename = self.enemies[idx].name.clone();
                let swings = self.enemies[idx].swings.clamp(1, 3);
                let atk_bonus = (self.enemies[idx].attack_rating / 6).clamp(1, 8) - enemy_acc_pen;
                let d_lo = self.enemies[idx].min_dmg;
                let d_hi = self.enemies[idx].max_dmg;
                let hero_status_ac_pen = party.members[pick]
                    .status
                    .map(|(eff, _)| eff.ac_penalty())
                    .unwrap_or(0);
                let hero_ac = (party.members[pick].armor_class()
                    + party.members[pick].formation.cover_ac_bonus()
                    + if defending[pick] { 6 } else { 0 }
                    + if self.blessed_rounds > 0 { 2 } else { 0 }
                    - hero_status_ac_pen)
                .max(2);
                let hname = party.members[pick].name.clone();
                let hzone = party.members[pick].formation.badge();
                fx.weapon_sfx = true;

                let mut total_dmg = 0i32;
                let mut hits = 0u8;
                for _ in 0..swings {
                    if party.members[pick].hp <= 0 {
                        break;
                    }
                    let roll = self.rng.range(1, 20) + atk_bonus;
                    if roll >= hero_ac {
                        let dmg = self.rng.range(d_lo, d_hi).max(1);
                        party.members[pick].hp = (party.members[pick].hp - dmg).max(0);
                        total_dmg += dmg;
                        hits += 1;
                    }
                }

                if hits > 0 {
                    // Check special monster ability trigger
                    let mut extra = String::new();
                    if party.members[pick].hp > 0 {
                        if let Some(ab) = enemy_ability {
                            let proc_roll = self.rng.range(1, 100);
                            match ab {
                                EnemyAbility::PoisonBite | EnemyAbility::AcidSpit if proc_roll <= 22 => {
                                    party.members[pick].status = Some((StatusEffect::Poisoned, 3));
                                    extra = " [POISONED!]".to_string();
                                }
                                EnemyAbility::WebSnare if proc_roll <= 18 => {
                                    party.members[pick].status = Some((StatusEffect::Paralyzed, 1));
                                    extra = " [WEBBED!]".to_string();
                                }
                                _ => {}
                            }
                        }
                    }
                    let ko = party.members[pick].hp == 0;
                    let multi = if hits > 1 {
                        format!(" ({hits}x)")
                    } else {
                        String::new()
                    };
                    let verb = if ranged_attack {
                        if enemy_ability == Some(EnemyAbility::AcidSpit) {
                            "spits acid at"
                        } else {
                            "fires at"
                        }
                    } else {
                        "strikes"
                    };
                    self.push_log(format!(
                        "{ename} {verb} {hname}[{hzone}]{multi} for {total_dmg} dmg!{}{extra}",
                        if ko { " UNCONSCIOUS!" } else { "" }
                    ));
                } else {
                    self.push_log(format!("{ename} attacks {hname}[{hzone}], but is deflected!"));
                }
            }
        }

        if self.blessed_rounds > 0 {
            self.blessed_rounds -= 1;
        }

        // Check Victory / Defeat
        if self.enemies.iter().all(|e| !e.is_alive()) {
            let total_xp: u32 = self.enemies.iter().map(|e| e.xp_reward).sum();
            let total_gold: u32 = self.enemies.iter().map(|e| e.gold_reward).sum();
            let alive_count = party.members.iter().filter(|m| m.hp > 0).count().max(1) as u32;
            let xp_each = (total_xp / alive_count).max(10);
            party.gold += total_gold;

            for h in &mut party.members {
                if h.hp > 0 && h.award_xp(xp_each) {
                    fx.leveled_up = true;
                }
            }
            if !self.loot_pool.is_empty() {
                self.push_log(format!(
                    "Spoils dropped: {} item(s)! Claim in Victory panel.",
                    self.loot_pool.len()
                ));
            }
            self.push_log(format!(
                "VICTORY! +{xp_each} XP each, +{total_gold} Gold!{}",
                if fx.leveled_up { " LEVEL UP! Press [Z] to spend points!" } else { "" }
            ));
            self.outcome = CombatOutcome::Victory {
                xp_each,
                gold_found: total_gold,
                leveled_up: fx.leveled_up,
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

        fx
    }

    fn pick_formation_target(&mut self, party: &Party, is_ranged: bool) -> Option<usize> {
        let mut weighted: Vec<(usize, u32)> = Vec::new();
        let has_front = party.members.iter().any(|m| {
            m.hp > 0
                && matches!(
                    m.formation,
                    FormationZone::Front | FormationZone::Left | FormationZone::Right
                )
        });
        for (i, m) in party.members.iter().enumerate() {
            if m.hp <= 0 {
                continue;
            }
            let w = if is_ranged {
                // Ranged attacks can reach any zone, though Front still draws slightly more aggro
                if m.formation == FormationZone::Front { 3 } else { 2 }
            } else if has_front && m.formation == FormationZone::Rear {
                // Standing front/flanks screen the Rear almost completely from melee
                0
            } else {
                m.formation.enemy_target_weight()
            };
            if w > 0 {
                weighted.push((i, w));
            }
        }
        if weighted.is_empty() {
            // Fallback to any living hero
            for (i, m) in party.members.iter().enumerate() {
                if m.hp > 0 {
                    weighted.push((i, 1));
                }
            }
        }
        if weighted.is_empty() {
            return None;
        }
        let total_w: u32 = weighted.iter().map(|(_, w)| *w).sum();
        let mut roll = self.rng.next_u32() % total_w;
        for (idx, w) in weighted {
            if roll < w {
                return Some(idx);
            }
            roll -= w;
        }
        None
    }

    fn resolve_enemy_target(&self, preferred: usize) -> Option<usize> {
        if self
            .enemies
            .get(preferred)
            .map(|e| e.is_alive())
            .unwrap_or(false)
        {
            Some(preferred)
        } else {
            self.first_living_enemy()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aoe_spells_and_enemy_caster_ai_work() {
        let mut party = Party::default_starter();
        party.members[5].sp = 40;
        let enemies = vec![
            CombatEnemy {
                name: "Trynnie Shaman".to_string(),
                scene_actor_idx: None,
                level: 4,
                hp: 60,
                max_hp: 60,
                armor_class: 12,
                min_dmg: 4,
                max_dmg: 8,
                attack_rating: 12,
                swings: 1,
                speed: 45,
                xp_reward: 120,
                gold_reward: 30,
                range: EnemyRange::Far,
                ability: EnemyAbility::infer("Trynnie Shaman", "SHAMAN"),
                status: None,
            },
            CombatEnemy {
                name: "Giant Crab".to_string(),
                scene_actor_idx: None,
                level: 2,
                hp: 40,
                max_hp: 40,
                armor_class: 11,
                min_dmg: 3,
                max_dmg: 7,
                attack_rating: 10,
                swings: 1,
                speed: 35,
                xp_reward: 60,
                gold_reward: 15,
                range: EnemyRange::Mid,
                ability: None,
                status: None,
            },
        ];
        assert_eq!(enemies[0].ability, Some(EnemyAbility::SpellCaster));
        let mut c = CombatState::start(&party, enemies, Vec::new(), 1234);
        c.planned[5] = PlannedAction::CastSpell {
            spell: CombatSpell::AcidBomb,
            power: 2,
            target: 0,
        };
        let fx = c.execute_round(&mut party);
        assert!(fx.magic_sfx);
        assert!(fx.spell_is_aoe);
        // Both enemies should have taken Acid Bomb damage!
        assert!(c.enemies[0].hp < 60);
        assert!(c.enemies[1].hp < 40);
        // StatusEffect penalties work as expected
        assert_eq!(StatusEffect::Blinded.accuracy_penalty(), 5);
        assert_eq!(StatusEffect::Hexed.ac_penalty(), 3);
    }
}
