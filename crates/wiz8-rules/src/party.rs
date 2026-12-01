//! Character & 6-slot Party model for clean-room Wizardry 8 gameplay.

use crate::combat::StatusEffect;
use crate::formation::FormationZone;
use crate::inventory::{Equipment, EquipmentSlot, InventoryItem};
use crate::professions::Profession;
use crate::races::{Gender, Race};
use crate::skills::{SkillKind, Skills};

pub const MAX_PARTY_SIZE: usize = 6;
pub const STARTING_BONUS_POINTS: u16 = 45;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AttributeKind {
    Strength,
    Intelligence,
    Piety,
    Vitality,
    Dexterity,
    Speed,
    Senses,
}

impl AttributeKind {
    pub const ALL: [AttributeKind; 7] = [
        AttributeKind::Strength,
        AttributeKind::Intelligence,
        AttributeKind::Piety,
        AttributeKind::Vitality,
        AttributeKind::Dexterity,
        AttributeKind::Speed,
        AttributeKind::Senses,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Strength => "Strength",
            Self::Intelligence => "Intelligence",
            Self::Piety => "Piety",
            Self::Vitality => "Vitality",
            Self::Dexterity => "Dexterity",
            Self::Speed => "Speed",
            Self::Senses => "Senses",
        }
    }

    pub fn short(self) -> &'static str {
        match self {
            Self::Strength => "STR",
            Self::Intelligence => "INT",
            Self::Piety => "PIE",
            Self::Vitality => "VIT",
            Self::Dexterity => "DEX",
            Self::Speed => "SPD",
            Self::Senses => "SEN",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Attributes {
    pub strength: u8,
    pub intelligence: u8,
    pub piety: u8,
    pub vitality: u8,
    pub dexterity: u8,
    pub speed: u8,
    pub senses: u8,
}

impl Attributes {
    pub const fn new(
        strength: u8,
        intelligence: u8,
        piety: u8,
        vitality: u8,
        dexterity: u8,
        speed: u8,
        senses: u8,
    ) -> Self {
        Self {
            strength,
            intelligence,
            piety,
            vitality,
            dexterity,
            speed,
            senses,
        }
    }

    pub fn get(self, kind: AttributeKind) -> u8 {
        match kind {
            AttributeKind::Strength => self.strength,
            AttributeKind::Intelligence => self.intelligence,
            AttributeKind::Piety => self.piety,
            AttributeKind::Vitality => self.vitality,
            AttributeKind::Dexterity => self.dexterity,
            AttributeKind::Speed => self.speed,
            AttributeKind::Senses => self.senses,
        }
    }

    pub fn get_mut(&mut self, kind: AttributeKind) -> &mut u8 {
        match kind {
            AttributeKind::Strength => &mut self.strength,
            AttributeKind::Intelligence => &mut self.intelligence,
            AttributeKind::Piety => &mut self.piety,
            AttributeKind::Vitality => &mut self.vitality,
            AttributeKind::Dexterity => &mut self.dexterity,
            AttributeKind::Speed => &mut self.speed,
            AttributeKind::Senses => &mut self.senses,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Character {
    pub name: String,
    pub race: Race,
    pub gender: Gender,
    pub profession: Profession,
    pub level: u16,
    pub xp: u32,
    pub attributes: Attributes,
    pub bonus_points: u16,
    pub skills: Skills,
    pub skill_points: u16,
    pub status: Option<(StatusEffect, u8)>,
    pub portrait_variant: usize,
    pub hp: i32,
    pub max_hp: i32,
    pub stamina: i32,
    pub max_stamina: i32,
    pub sp: i32,
    pub max_sp: i32,
    pub equipment: Equipment,
    pub formation: FormationZone,
}

impl Character {
    pub fn new(
        name: impl Into<String>,
        race: Race,
        gender: Gender,
        profession: Profession,
        portrait_variant: usize,
    ) -> Self {
        let mut c = Self {
            name: name.into(),
            race,
            gender,
            profession,
            level: 1,
            xp: 0,
            attributes: race.base_attributes(gender),
            bonus_points: STARTING_BONUS_POINTS,
            skills: Skills::for_profession(profession),
            skill_points: 6,
            status: None,
            portrait_variant,
            hp: 1,
            max_hp: 1,
            stamina: 1,
            max_stamina: 1,
            sp: 0,
            max_sp: 0,
            equipment: default_equipment_for(profession),
            formation: FormationZone::default_for_profession(profession),
        };
        c.auto_spend_for_profession(profession);
        c.recalculate_vitals();
        c
    }

    pub fn armor_class(&self) -> i32 {
        8 + (self.attributes.speed as i32 / 15) + self.equipment.armor_bonus()
    }

    pub fn next_level_xp(&self) -> u32 {
        let lvl = self.level as u32;
        lvl * lvl * 120
    }

    /// Awards XP and levels up automatically if the threshold is reached. Returns `true` on level-up.
    pub fn award_xp(&mut self, amount: u32) -> bool {
        self.xp = self.xp.saturating_add(amount);
        let mut leveled = false;
        while self.xp >= self.next_level_xp() {
            self.level += 1;
            self.bonus_points += 6;
            self.skill_points += 9;
            self.recalculate_vitals();
            leveled = true;
        }
        leveled
    }

    pub fn spend_skill_point(&mut self, kind: SkillKind) -> bool {
        if self.skill_points == 0 {
            return false;
        }
        let cur = self.skills.get(kind);
        if cur >= 100 {
            return false;
        }
        *self.skills.get_mut(kind) = cur + 1;
        self.skill_points -= 1;
        true
    }

    pub fn rest_full(&mut self) {
        self.hp = self.max_hp;
        self.stamina = self.max_stamina;
        self.sp = self.max_sp;
        self.status = None;
    }

    pub fn set_race_and_gender(&mut self, race: Race, gender: Gender) {
        self.race = race;
        self.gender = gender;
        self.attributes = race.base_attributes(gender);
        self.bonus_points = STARTING_BONUS_POINTS;
        if !self.profession.gender_allowed(gender) {
            self.profession = Profession::Fighter;
        }
        self.auto_spend_for_profession(self.profession);
        self.recalculate_vitals();
    }

    pub fn auto_spend_for_profession(&mut self, profession: Profession) {
        let min = profession.min_attributes();
        for kind in AttributeKind::ALL {
            let cur = self.attributes.get(kind);
            let req = min.get(kind);
            if cur < req {
                let need = (req - cur) as u16;
                let spend = need.min(self.bonus_points);
                *self.attributes.get_mut(kind) = cur + spend as u8;
                self.bonus_points -= spend;
            }
        }
    }

    pub fn set_profession(&mut self, profession: Profession) {
        self.profession = profession;
        if !self.profession.gender_allowed(self.gender) {
            self.gender = Gender::Female;
            self.attributes = self.race.base_attributes(self.gender);
            self.bonus_points = STARTING_BONUS_POINTS;
        }
        self.equipment = default_equipment_for(profession);
        self.skills = Skills::for_profession(profession);
        self.formation = FormationZone::default_for_profession(profession);
        self.auto_spend_for_profession(profession);
        self.recalculate_vitals();
    }

    /// Returns all professions this hero currently qualifies to multi-class into.
    pub fn eligible_class_switches(&self) -> Vec<Profession> {
        Profession::ALL
            .iter()
            .copied()
            .filter(|&p| p != self.profession && p.is_eligible(self.attributes, self.gender))
            .collect()
    }

    /// Classic Wizardry 8 Multi-Classing (Class Switching):
    /// Switches to any eligible profession while preserving earned HP, SP, XP & skills,
    /// merging in the new profession's baseline skills and unlocking its spell school!
    pub fn switch_profession(&mut self, new_prof: Profession) -> Result<String, String> {
        if new_prof == self.profession {
            return Err(format!("{} is already a {}.", self.name, new_prof.name()));
        }
        if !new_prof.is_eligible(self.attributes, self.gender) {
            return Err(format!(
                "{} does not meet attribute/gender requirements for {}.",
                self.name,
                new_prof.name()
            ));
        }
        let old_name = self.profession.name();
        let old_max_hp = self.max_hp;
        let old_max_sp = self.max_sp;
        self.profession = new_prof;
        let new_base = Skills::for_profession(new_prof);
        for &k in &SkillKind::ALL {
            let cur = self.skills.get(k);
            let floor = new_base.get(k);
            if floor > cur {
                *self.skills.get_mut(k) = floor;
            }
        }
        self.recalculate_vitals();
        // Multi-classing never lowers your hard-earned HP or SP pools!
        self.max_hp = self.max_hp.max(old_max_hp);
        self.max_sp = self.max_sp.max(old_max_sp);
        self.hp = self.hp.min(self.max_hp);
        self.sp = self.sp.min(self.max_sp);
        Ok(format!(
            "{} multi-classed: {old_name} -> {}! (Kept skills & unlocked {} school)",
            self.name,
            new_prof.name(),
            new_prof.spell_school().label()
        ))
    }

    /// Combined Artifacts/Appraisal score used to identify mysterious loot in the backpack.
    pub fn artifacts_rating(&self) -> i32 {
        let class_bonus = match self.profession {
            Profession::Bishop => 22,
            Profession::Mage | Profession::Alchemist | Profession::Psionic => 14,
            Profession::Gadgeteer | Profession::Bard | Profession::Rogue => 12,
            Profession::Priest | Profession::Ranger => 8,
            _ => 4,
        };
        let magic_skill = self.skills.wizardry.max(self.skills.divinity) as i32;
        ((self.attributes.intelligence as i32 + self.attributes.senses as i32) / 4)
            + (magic_skill / 2)
            + (self.skills.locks_and_traps as i32 / 3)
            + class_bonus
            + (self.level as i32 * 3)
    }

    pub fn adjust_attribute(&mut self, kind: AttributeKind, delta: i8) -> bool {
        let base = self.race.base_attributes(self.gender).get(kind);
        let cur = self.attributes.get(kind);
        if delta > 0 {
            let step = (delta as u16).min(self.bonus_points).min((100 - cur) as u16);
            if step == 0 {
                return false;
            }
            *self.attributes.get_mut(kind) = cur + step as u8;
            self.bonus_points -= step;
        } else if delta < 0 {
            let avail = cur.saturating_sub(base) as u16;
            let step = ((-delta) as u16).min(avail);
            if step == 0 {
                return false;
            }
            *self.attributes.get_mut(kind) = cur - step as u8;
            self.bonus_points += step;
        }
        self.recalculate_vitals();
        true
    }

    pub fn is_profession_valid(&self) -> bool {
        self.profession.is_eligible(self.attributes, self.gender)
    }

    pub fn recalculate_vitals(&mut self) {
        let vit = self.attributes.vitality as i32;
        let str_v = self.attributes.strength as i32;
        let int_v = self.attributes.intelligence as i32;
        let pie_v = self.attributes.piety as i32;
        let lvl = self.level.max(1) as i32;

        self.max_hp = (self.profession.hp_base() + vit / 3 + str_v / 12) * lvl;
        self.hp = self.max_hp;

        self.max_stamina = (vit + str_v) + 25 * lvl;
        self.stamina = self.max_stamina;

        let sp_base = self.profession.sp_base();
        self.max_sp = if sp_base > 0 {
            (sp_base + (int_v + pie_v) / 14) * lvl
        } else {
            0
        };
        self.sp = self.max_sp;
    }
}

fn default_equipment_for(profession: Profession) -> Equipment {
    let weapon = match profession {
        Profession::Fighter | Profession::Lord => InventoryItem {
            item_id: 7,
            name: "Longsword".to_string(),
            category: 0,
            range: 0,
            initiative: 0,
            to_hit: 1,
            min_damage: 3,
            max_damage: 9,
            armor_class: 0,
            price: 60,
            weight_tenths: 50,
        },
        Profession::Valkyrie => InventoryItem {
            item_id: 20,
            name: "Spear".to_string(),
            category: 1,
            range: 1,
            initiative: 0,
            to_hit: 1,
            min_damage: 3,
            max_damage: 8,
            armor_class: 0,
            price: 55,
            weight_tenths: 55,
        },
        Profession::Ranger => InventoryItem {
            item_id: 110,
            name: "Short Bow".to_string(),
            category: 3,
            range: 3,
            initiative: -1,
            to_hit: 1,
            min_damage: 3,
            max_damage: 9,
            armor_class: 0,
            price: 250,
            weight_tenths: 35,
        },
        Profession::Samurai => InventoryItem {
            item_id: 14,
            name: "Katana".to_string(),
            category: 0,
            range: 0,
            initiative: 2,
            to_hit: 1,
            min_damage: 4,
            max_damage: 10,
            armor_class: 0,
            price: 180,
            weight_tenths: 45,
        },
        Profession::Priest => InventoryItem {
            item_id: 16,
            name: "Mace".to_string(),
            category: 0,
            range: 0,
            initiative: -1,
            to_hit: 0,
            min_damage: 2,
            max_damage: 7,
            armor_class: 0,
            price: 45,
            weight_tenths: 60,
        },
        Profession::Mage | Profession::Psionic | Profession::Bishop | Profession::Monk => {
            InventoryItem {
                item_id: 24,
                name: "Quarterstaff".to_string(),
                category: 1,
                range: 1,
                initiative: 1,
                to_hit: 0,
                min_damage: 2,
                max_damage: 6,
                armor_class: 0,
                price: 25,
                weight_tenths: 40,
            }
        }
        _ => InventoryItem {
            item_id: 0,
            name: "Dagger".to_string(),
            category: 0,
            range: 0,
            initiative: 4,
            to_hit: 0,
            min_damage: 2,
            max_damage: 6,
            armor_class: 0,
            price: 15,
            weight_tenths: 10,
        },
    };

    let offhand = match profession {
        Profession::Fighter | Profession::Valkyrie | Profession::Lord => Some(InventoryItem {
            item_id: 144,
            name: "Round Shield".to_string(),
            category: 5,
            range: 0,
            initiative: 0,
            to_hit: 0,
            min_damage: 0,
            max_damage: 0,
            armor_class: 2,
            price: 75,
            weight_tenths: 60,
        }),
        _ => None,
    };

    let torso = Some(match profession {
        Profession::Fighter | Profession::Valkyrie | Profession::Lord | Profession::Priest => {
            InventoryItem {
                item_id: 120,
                name: "Chain Hauberk".to_string(),
                category: 6,
                range: 0,
                initiative: 0,
                to_hit: 0,
                min_damage: 0,
                max_damage: 0,
                armor_class: 6,
                price: 380,
                weight_tenths: 190,
            }
        }
        Profession::Mage | Profession::Psionic | Profession::Bishop | Profession::Alchemist => {
            InventoryItem {
                item_id: 112,
                name: "Traveler's Robe".to_string(),
                category: 6,
                range: 0,
                initiative: 0,
                to_hit: 0,
                min_damage: 0,
                max_damage: 0,
                armor_class: 2,
                price: 65,
                weight_tenths: 40,
            }
        }
        _ => InventoryItem {
            item_id: 115,
            name: "Leather Cuirass".to_string(),
            category: 6,
            range: 0,
            initiative: 0,
            to_hit: 0,
            min_damage: 0,
            max_damage: 0,
            armor_class: 4,
            price: 285,
            weight_tenths: 140,
        },
    });

    Equipment {
        weapon: Some(weapon),
        offhand,
        head: None,
        torso,
        legs: None,
        hands_feet: None,
        accessory: None,
    }
}

#[derive(Debug, Clone)]
pub struct Party {
    pub members: Vec<Character>,
    pub gold: u32,
    pub backpack: Vec<InventoryItem>,
    /// Persistent Arnika / Trynton Hub Bank Stash (saved in `W8RS` v6).
    pub stash: Vec<InventoryItem>,
}

impl Party {
    pub fn default_starter() -> Self {
        Self {
            members: vec![
                Character::new("Borin", Race::Dwarf, Gender::Male, Profession::Fighter, 0),
                Character::new(
                    "Freya",
                    Race::Human,
                    Gender::Female,
                    Profession::Valkyrie,
                    0,
                ),
                Character::new("Kaelen", Race::Elf, Gender::Male, Profession::Ranger, 0),
                Character::new("Sera", Race::Felpurr, Gender::Female, Profession::Bard, 0),
                Character::new("Thane", Race::Rawulf, Gender::Male, Profession::Priest, 0),
                Character::new("Lyra", Race::Faerie, Gender::Female, Profession::Mage, 0),
            ],
            gold: 250,
            stash: Vec::new(),
            backpack: vec![
                InventoryItem {
                    item_id: 335,
                    name: "Potion of Light Heal".to_string(),
                    category: 16,
                    range: 2,
                    initiative: 0,
                    to_hit: 0,
                    min_damage: 0,
                    max_damage: 0,
                    armor_class: 0,
                    price: 100,
                    weight_tenths: 5,
                },
                InventoryItem {
                    item_id: 335,
                    name: "Potion of Light Heal".to_string(),
                    category: 16,
                    range: 2,
                    initiative: 0,
                    to_hit: 0,
                    min_damage: 0,
                    max_damage: 0,
                    armor_class: 0,
                    price: 100,
                    weight_tenths: 5,
                },
                InventoryItem {
                    item_id: 210,
                    name: "Steel Helm".to_string(),
                    category: 8,
                    range: 0,
                    initiative: 0,
                    to_hit: 0,
                    min_damage: 0,
                    max_damage: 0,
                    armor_class: 4,
                    price: 350,
                    weight_tenths: 40,
                },
                InventoryItem {
                    item_id: 316,
                    name: "Forest Cape".to_string(),
                    category: 12,
                    range: 0,
                    initiative: 0,
                    to_hit: 0,
                    min_damage: 0,
                    max_damage: 0,
                    armor_class: 3,
                    price: 450,
                    weight_tenths: 20,
                },
                InventoryItem {
                    item_id: 324,
                    name: "Poet's Lute".to_string(),
                    category: 13,
                    range: 2,
                    initiative: 0,
                    to_hit: 0,
                    min_damage: 0,
                    max_damage: 0,
                    armor_class: 0,
                    price: 100,
                    weight_tenths: 30,
                },
                InventoryItem {
                    item_id: 101,
                    name: "Fire Stix".to_string(),
                    category: 15,
                    range: 2,
                    initiative: 4,
                    to_hit: 0,
                    min_damage: 14,
                    max_damage: 24,
                    armor_class: 0,
                    price: 200,
                    weight_tenths: 4,
                },
                InventoryItem {
                    item_id: 358,
                    name: "Faerie Dust".to_string(),
                    category: 18,
                    range: 2,
                    initiative: 0,
                    to_hit: 0,
                    min_damage: 0,
                    max_damage: 0,
                    armor_class: 0,
                    price: 35,
                    weight_tenths: 2,
                },
                InventoryItem {
                    item_id: 396,
                    name: "Scroll of Fireball".to_string(),
                    category: 20,
                    range: 3,
                    initiative: 0,
                    to_hit: 0,
                    min_damage: 0,
                    max_damage: 0,
                    armor_class: 0,
                    price: 1000,
                    weight_tenths: 2,
                },
            ],
        }
    }

    pub fn rest_party(&mut self) {
        for m in &mut self.members {
            m.rest_full();
        }
    }

    /// Returns `true` if the party backpack carries a matching key (e.g. `"Wheel Key"`).
    pub fn has_key(&self, key_name: &str) -> bool {
        let needle = key_name.to_ascii_lowercase();
        self.backpack.iter().any(|it| {
            it.is_key() && it.name.to_ascii_lowercase().contains(&needle)
        })
    }

    /// Equips `backpack[bp_idx]` onto `members[hero_idx]` (or drinks potion), swapping prior item back.
    pub fn use_or_equip_backpack_item(&mut self, hero_idx: usize, bp_idx: usize) -> Option<String> {
        if hero_idx >= self.members.len() || bp_idx >= self.backpack.len() {
            return None;
        }
        if !self.backpack[bp_idx].is_identified() {
            return Some(format!(
                "{} is unidentified! Press [I] to Identify or appraise in Shop [J]!",
                self.backpack[bp_idx].display_name()
            ));
        }
        // Spellbook / Scroll Study: Spellcasters permanently gain +4 Max SP, +3 Magic Skill & +35 XP!
        if self.backpack[bp_idx].is_scroll() {
            let school = self.members[hero_idx].profession.spell_school();
            if school == crate::professions::SpellSchool::None {
                return Some(format!(
                    "{} is a martial class and cannot study spell scrolls! (Select a caster 1-6)",
                    self.members[hero_idx].name
                ));
            }
            let item = self.backpack.remove(bp_idx);
            let h = &mut self.members[hero_idx];
            h.max_sp += 4;
            h.sp = (h.sp + 4).min(h.max_sp);
            let sk = if school == crate::professions::SpellSchool::Priest {
                SkillKind::Divinity
            } else {
                SkillKind::Wizardry
            };
            h.skills.practice(sk, 3);
            h.award_xp(35);
            return Some(format!(
                "{} studied {}! (+4 Max SP, +3 {}, +35 XP)",
                h.name,
                item.name,
                sk.label()
            ));
        }
        if self.backpack[bp_idx].is_consumable_heal() {
            let item = self.backpack.remove(bp_idx);
            let (hp_amt, sp_amt, stm_amt) = item.potion_restore_amounts();
            let h = &mut self.members[hero_idx];
            let hp_g = hp_amt.min(h.max_hp - h.hp).max(0);
            let sp_g = sp_amt.min(h.max_sp - h.sp).max(0);
            let stm_g = stm_amt.min(h.max_stamina - h.stamina).max(0);
            h.hp += hp_g;
            h.sp += sp_g;
            h.stamina += stm_g;
            h.status = None;
            let eff = if sp_g > 0 {
                format!("+{sp_g} SP")
            } else if stm_g > 0 {
                format!("+{stm_g} STM")
            } else {
                format!("+{hp_g} HP")
            };
            return Some(format!("{} used {} ({eff})", h.name, item.name));
        }
        let slot: EquipmentSlot = self.backpack[bp_idx].target_slot()?;
        let item = self.backpack.remove(bp_idx);
        let item_name = item.name.clone();
        let prev = self.members[hero_idx].equipment.set(slot, Some(item));
        if let Some(old) = prev {
            self.backpack.push(old);
        }
        Some(format!(
            "{} equipped {} ({})",
            self.members[hero_idx].name,
            item_name,
            slot.label()
        ))
    }

    /// Attempts to identify a mysterious backpack item using the party's best Artifacts scholar.
    pub fn identify_backpack_item(&mut self, preferred_hero: usize, bp_idx: usize) -> Result<String, String> {
        if bp_idx >= self.backpack.len() {
            return Err("No item selected.".to_string());
        }
        if self.backpack[bp_idx].is_identified() {
            return Err(format!("{} is already identified.", self.backpack[bp_idx].name));
        }
        let diff = self.backpack[bp_idx].identify_difficulty();
        // Pick preferred hero if strong enough, otherwise auto-pick best living scholar in party
        let (best_i, best_rating) = self
            .members
            .iter()
            .enumerate()
            .filter(|(_, m)| m.hp > 0)
            .max_by_key(|(i, m)| m.artifacts_rating() + if *i == preferred_hero { 2 } else { 0 })
            .map(|(i, m)| (i, m.artifacts_rating()))
            .unwrap_or((0, 0));

        if best_rating >= diff {
            self.backpack[bp_idx].identify();
            let real_name = self.backpack[bp_idx].name.clone();
            let h = &mut self.members[best_i];
            h.award_xp(20);
            h.skills.practice(SkillKind::Wizardry, 1);
            Ok(format!(
                "{} identified: {real_name}! (+20 XP)",
                h.name
            ))
        } else {
            let fee = self.backpack[bp_idx].merchant_appraisal_fee();
            Err(format!(
                "Too arcane (Skill {best_rating} < {diff}) — appraise in Shop [J] for {fee}g!"
            ))
        }
    }

    /// Pays a merchant to identify a mysterious backpack item for 15% of its value.
    pub fn merchant_appraise_item(&mut self, bp_idx: usize) -> Result<String, String> {
        if bp_idx >= self.backpack.len() {
            return Err("No item selected.".to_string());
        }
        if self.backpack[bp_idx].is_identified() {
            return Err("Item is already identified.".to_string());
        }
        let fee = self.backpack[bp_idx].merchant_appraisal_fee();
        if self.gold < fee {
            return Err(format!("Need {fee}g for merchant appraisal!"));
        }
        self.gold -= fee;
        self.backpack[bp_idx].identify();
        let name = self.backpack[bp_idx].name.clone();
        Ok(format!("Merchant appraised: {name} (-{fee}g)!"))
    }

    /// Moves a backpack item into the persistent Hub Bank Stash.
    pub fn deposit_to_stash(&mut self, bp_idx: usize) -> Option<String> {
        if bp_idx >= self.backpack.len() {
            return None;
        }
        let item = self.backpack.remove(bp_idx);
        let name = item.display_name();
        self.stash.push(item);
        Some(format!("Stored {name} in Hub Bank Stash."))
    }

    /// Withdraws an item from the persistent Hub Bank Stash into the backpack.
    pub fn withdraw_from_stash(&mut self, stash_idx: usize) -> Option<String> {
        if stash_idx >= self.stash.len() {
            return None;
        }
        let item = self.stash.remove(stash_idx);
        let name = item.display_name();
        self.backpack.push(item);
        Some(format!("Withdrew {name} to Party Backpack."))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::combat::{CombatEnemy, CombatOutcome, CombatState};
    use crate::save::SaveSnapshot;
    use std::collections::HashSet;

    #[test]
    fn default_party_has_six_valid_heroes() {
        let party = Party::default_starter();
        assert_eq!(party.members.len(), MAX_PARTY_SIZE);
        for hero in &party.members {
            assert!(hero.is_profession_valid());
            assert!(hero.max_hp > 10);
            assert!(hero.max_stamina > 50);
            assert!(hero.equipment.weapon.is_some());
        }
        assert_eq!(party.members[0].max_sp, 0);
        assert!(party.members[4].max_sp > 0);
        assert!(party.members[5].max_sp > 0);
    }

    #[test]
    fn bonus_point_allocation_respects_floor_and_pool() {
        let mut hero = Character::new("Test", Race::Human, Gender::Male, Profession::Fighter, 0);
        let initial_pool = hero.bonus_points;
        let initial_str = hero.attributes.strength;
        assert!(hero.adjust_attribute(AttributeKind::Strength, 5));
        assert_eq!(hero.attributes.strength, initial_str + 5);
        assert_eq!(hero.bonus_points, initial_pool - 5);
        assert!(hero.adjust_attribute(AttributeKind::Strength, -5));
        assert_eq!(hero.attributes.strength, initial_str);
        assert_eq!(hero.bonus_points, initial_pool);
    }

    #[test]
    fn valkyrie_is_female_only() {
        assert!(!Profession::Valkyrie.gender_allowed(Gender::Male));
        assert!(Profession::Valkyrie.gender_allowed(Gender::Female));
    }

    #[test]
    fn combat_round_resolves_to_victory_and_awards_xp() {
        use crate::formation::EnemyRange;
        let mut party = Party::default_starter();
        let foes = vec![CombatEnemy {
            name: "Swarming Roach".to_string(),
            scene_actor_idx: Some(0),
            level: 3,
            hp: 12,
            max_hp: 12,
            armor_class: 6,
            min_dmg: 1,
            max_dmg: 3,
            attack_rating: 7,
            swings: 1,
            speed: 25,
            xp_reward: 600,
            gold_reward: 45,
            range: EnemyRange::Close,
            ability: None,
            status: None,
        }];
        let loot = vec![InventoryItem {
            item_id: 210,
            name: "Steel Helm".to_string(),
            category: 8,
            range: 0,
            initiative: 0,
            to_hit: 0,
            min_damage: 0,
            max_damage: 0,
            armor_class: 4,
            price: 350,
            weight_tenths: 40,
        }];
        let mut combat = CombatState::start(&party, foes, loot, 12345);
        for _ in 0..10 {
            combat.execute_round(&mut party);
            if combat.outcome != CombatOutcome::Ongoing {
                break;
            }
        }
        assert!(matches!(combat.outcome, CombatOutcome::Victory { .. }));
        assert!(party.gold >= 295);
        assert!(party.members[0].xp > 0);
        assert_eq!(combat.loot_pool.len(), 1);
        assert_eq!(combat.take_all_loot(&mut party), 1);
        assert!(combat.loot_pool.is_empty());
    }

    #[test]
    fn formation_reach_and_seven_slot_equipment_work() {
        use crate::formation::{EnemyRange, FormationZone, WeaponRange};
        let mut party = Party::default_starter();
        // Starter formation: Borin (Front), Freya (Front), Kaelen (Left, Bow), Lyra (Rear, Staff)
        assert_eq!(party.members[0].formation, FormationZone::Front);
        assert_eq!(party.members[2].formation, FormationZone::Left);
        assert_eq!(party.members[5].formation, FormationZone::Rear);
        // Short melee in Rear cannot reach Close enemies, while Extended reaches Center and Long reaches Far!
        assert!(!EnemyRange::Close.can_hero_strike(FormationZone::Rear, WeaponRange::Short));
        assert!(EnemyRange::Close.can_hero_strike(FormationZone::Center, WeaponRange::Extended));
        assert!(EnemyRange::Far.can_hero_strike(FormationZone::Rear, WeaponRange::Long));
        // Equipping Steel Helm (cat 8) and Forest Cape (cat 12) populates Head & Accessory slots and raises AC!
        let ac_before = party.members[0].armor_class();
        let helm_idx = party.backpack.iter().position(|i| i.category == 8).unwrap();
        party.use_or_equip_backpack_item(0, helm_idx);
        let cloak_idx = party.backpack.iter().position(|i| i.category == 12).unwrap();
        party.use_or_equip_backpack_item(0, cloak_idx);
        assert!(party.members[0].equipment.head.is_some());
        assert!(party.members[0].equipment.accessory.is_some());
        assert_eq!(party.members[0].armor_class(), ac_before + 7);
    }

    #[test]
    fn keys_and_nsf_quest_rewards_work() {
        use crate::quests::find_nsf_quest_reward;
        let mut party = Party::default_starter();
        assert!(!party.has_key("Wheel Key"));
        party.backpack.push(InventoryItem {
            item_id: 588,
            name: "Wheel Key".to_string(),
            category: 23,
            range: 0,
            initiative: 0,
            to_hit: 0,
            min_damage: 0,
            max_damage: 0,
            armor_class: 0,
            price: 0,
            weight_tenths: 2,
        });
        assert!(party.has_key("Wheel Key"));
        let vi_rew = find_nsf_quest_reward("DATA/NPC SCRIPTS/NPC_VI.NSF").expect("Vi reward");
        assert_eq!(vi_rew.reward_item_id, Some(588));
        assert_eq!(vi_rew.fact_id, 193);
    }

    #[test]
    fn utility_spells_and_traveling_buffs_work() {
        use crate::spells_cast::{cast_utility_spell, ActiveBuffs, UtilitySpell};
        let mut party = Party::default_starter();
        let mut buffs = ActiveBuffs::default();
        party.members[0].hp = 10;
        let heal = cast_utility_spell(&mut party, &mut buffs, 4, UtilitySpell::HealWounds);
        assert!(heal.ok);
        assert!(party.members[0].hp > 10);
        let armor = cast_utility_spell(&mut party, &mut buffs, 5, UtilitySpell::Armorplate);
        assert!(armor.ok);
        assert_eq!(buffs.party_ac_bonus(), 4);
        let light = cast_utility_spell(&mut party, &mut buffs, 5, UtilitySpell::Light);
        assert!(light.ok);
        assert!(buffs.is_light_active());
        let knock = cast_utility_spell(&mut party, &mut buffs, 5, UtilitySpell::KnockKnock);
        assert!(knock.ok && knock.trigger_knock_knock);
        buffs.tick(301.0);
        assert_eq!(buffs.party_ac_bonus(), 0);
        assert!(!buffs.is_light_active());
    }

    #[test]
    fn alchemy_mixing_and_bard_special_work() {
        use crate::alchemy::{can_mix_recipe, mix_alchemy_recipe, AlchemyRecipe};
        use crate::combat::PlannedAction;
        use crate::formation::EnemyRange;
        let mut party = Party::default_starter();
        // Starter pack has 2x Potion of Light Heal + Faerie Dust -> can mix Mod. Heal or Magic Nectar!
        assert!(can_mix_recipe(&party, AlchemyRecipe::ModerateHeal));
        assert!(can_mix_recipe(&party, AlchemyRecipe::MagicNectar));
        let msg = mix_alchemy_recipe(&mut party, AlchemyRecipe::MagicNectar).expect("mix nectar");
        assert!(msg.contains("Magic Nectar"));
        assert!(party.backpack.iter().any(|i| i.name == "Magic Nectar"));

        // Sera (slot 3, Bard) has Poet's Lute and uses UseSpecial in combat!
        let foes = vec![CombatEnemy {
            name: "Wolf Spider".to_string(),
            scene_actor_idx: None,
            level: 3,
            hp: 40,
            max_hp: 40,
            armor_class: 10,
            min_dmg: 2,
            max_dmg: 4,
            attack_rating: 8,
            swings: 1,
            speed: 20,
            xp_reward: 200,
            gold_reward: 20,
            range: EnemyRange::Close,
            ability: None,
            status: None,
        }];
        let mut combat = CombatState::start(&party, foes, Vec::new(), 777);
        combat.planned[3] = PlannedAction::UseSpecial { target: 0 };
        let fx = combat.execute_round(&mut party);
        assert!(fx.magic_sfx);
        assert!(combat.log.iter().any(|l| l.contains("Poet's Lute")));
    }

    #[test]
    fn iconic_bosses_and_trophies_resolve_cleanly() {
        use crate::bosses::{find_boss_by_label, find_boss_for_level, ICONIC_BOSSES};
        assert_eq!(ICONIC_BOSSES.len(), 5);
        let gregor = find_boss_for_level("LEVELS/MONASTERY/MONASTERY1.PVL").expect("Gregor");
        assert_eq!(gregor.name, "Gregor");
        assert_eq!(gregor.legendary_item_ids[0], 466);
        let by_lbl = find_boss_by_label("BOSS: Gregor").expect("Gregor by label");
        assert_eq!(by_lbl.fact_id, 9101);
        let nebdar = find_boss_for_level("LEVELS/ASCENSION/ASCENSION.PVL").expect("Nebdar");
        assert!(nebdar.is_final_boss);
    }

    #[test]
    fn save_snapshot_roundtrips_cleanly() {
        let mut party = Party::default_starter();
        party.gold = 777;
        party.members[0].award_xp(250);
        let snap = SaveSnapshot {
            level_key: "LEVELS/MONASTERY/MONASTERY1.PVL".to_string(),
            camera_pos: [100.0, 825.0, -450.0],
            camera_yaw: 1.25,
            camera_pitch: -0.1,
            walk_mode: true,
            party,
            defeated_actors: HashSet::from(["MONASTERY1:0".to_string()]),
            opened_chests: HashSet::from(["MONASTERY1:chest0".to_string()]),
            active_facts: HashSet::from([195, 209]),
            faction_scores: [45, 20, 10, -5, -40],
            discovered_zones: HashSet::from(["MONASTERY1".to_string(), "ARNIKA2".to_string()]),
            sky_time_hours: 18.25,
        };
        let bytes = snap.to_bytes();
        let loaded = SaveSnapshot::from_bytes(&bytes).expect("decode snapshot");
        assert_eq!(loaded.level_key, snap.level_key);
        assert_eq!(loaded.party.gold, 777);
        assert_eq!(loaded.party.members.len(), 6);
        assert_eq!(loaded.party.members[0].level, 2);
        assert!(loaded.defeated_actors.contains("MONASTERY1:0"));
        assert!(loaded.opened_chests.contains("MONASTERY1:chest0"));
        assert!(loaded.active_facts.contains(&195));
        assert_eq!(loaded.faction_scores, [45, 20, 10, -5, -40]);
        assert!(loaded.discovered_zones.contains("ARNIKA2"));
        assert!((loaded.sky_time_hours - 18.25).abs() < 0.01);
    }

    #[test]
    fn quests_lockpicking_and_rpc_recruitment_work() {
        use crate::lockpick::{LockpickOutcome, LockpickState};
        use crate::quests::{QuestJournal, QuestStatus};
        use crate::rpc::find_rpc_for_nsf;

        let mut party = Party::default_starter();
        let mut journal = QuestJournal::new();
        let vi = find_rpc_for_nsf("DATA/NPC SCRIPTS/NPC_VI.NSF").expect("Vi Domina RPC");
        let hero = vi.instantiate();
        assert_eq!(hero.name, "Vi Domina");
        assert_eq!(hero.profession, Profession::Valkyrie);
        journal.set_fact(vi.fact_id, vi.fact_name);
        let q_vi = journal
            .quests()
            .into_iter()
            .find(|(q, _)| q.fact_id == 195)
            .unwrap();
        assert_eq!(q_vi.1, QuestStatus::Completed);

        let mut lock = LockpickState::start("door1", "prison door01", true, &party, 99);
        assert_eq!(lock.pins_set.len(), 4);
        lock.disarm_trap(&mut party);
        for _ in 0..20 {
            if lock.outcome == LockpickOutcome::Unlocked {
                break;
            }
            lock.force_lock(&mut party);
        }
        assert!(lock.outcome == LockpickOutcome::Unlocked || lock.outcome == LockpickOutcome::InProgress);
    }

    #[test]
    fn unidentified_appraisal_spell_learning_and_multiclassing_work() {
        let mut party = Party::default_starter();
        let mut blade = InventoryItem {
            item_id: 99,
            name: "Fang".to_string(),
            category: 0,
            range: 0,
            initiative: 2,
            to_hit: 3,
            min_damage: 8,
            max_damage: 16,
            armor_class: 0,
            price: 600,
            weight_tenths: 30,
        };
        blade.mark_unidentified();
        assert!(!blade.is_identified());
        assert_eq!(blade.display_name(), "? Unidentified Weapon");
        party.backpack.push(blade);
        let idx = party.backpack.len() - 1;
        // Identify via party scholar (or merchant appraisal if arcane)
        if party.identify_backpack_item(5, idx).is_err() {
            party.gold = 500;
            party.merchant_appraise_item(idx).expect("merchant appraisal");
        }
        assert!(party.backpack[idx].is_identified());
        assert_eq!(party.backpack[idx].display_name(), "Fang");

        // Spellbook / Scroll learning permanently boosts caster Max SP!
        let old_sp = party.members[5].max_sp;
        party.backpack.push(InventoryItem {
            item_id: 500,
            name: "Book of Fireball".to_string(),
            category: 20,
            range: 2,
            initiative: 0,
            to_hit: 0,
            min_damage: 0,
            max_damage: 0,
            armor_class: 0,
            price: 300,
            weight_tenths: 5,
        });
        let s_idx = party.backpack.len() - 1;
        let msg = party.use_or_equip_backpack_item(5, s_idx).expect("study scroll");
        assert!(msg.contains("+4 Max SP"));
        assert_eq!(party.members[5].max_sp, old_sp + 4);

        // Classic Wizardry 8 Multi-Classing preserves skills & HP while switching class
        let fighter = &mut party.members[0];
        fighter.attributes.intelligence = 60;
        fighter.attributes.senses = 55;
        let old_hp = fighter.max_hp;
        let old_cc = fighter.skills.close_combat;
        let res = fighter.switch_profession(Profession::Mage);
        assert!(res.is_ok());
        assert_eq!(fighter.profession, Profession::Mage);
        assert!(fighter.max_hp >= old_hp);
        assert!(fighter.max_sp > 0);
        assert_eq!(fighter.skills.close_combat, old_cc);
    }
}
