//! Character & 6-slot Party model for clean-room Wizardry 8 gameplay.

use crate::professions::Profession;
use crate::races::{Gender, Race};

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
    pub attributes: Attributes,
    pub bonus_points: u16,
    pub portrait_variant: usize,
    pub hp: i32,
    pub max_hp: i32,
    pub stamina: i32,
    pub max_stamina: i32,
    pub sp: i32,
    pub max_sp: i32,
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
            attributes: race.base_attributes(gender),
            bonus_points: STARTING_BONUS_POINTS,
            portrait_variant,
            hp: 1,
            max_hp: 1,
            stamina: 1,
            max_stamina: 1,
            sp: 0,
            max_sp: 0,
        };
        c.auto_spend_for_profession(profession);
        c.recalculate_vitals();
        c
    }

    /// Resets bonus allocation to race+gender base and auto-assigns minimum points
    /// needed for the chosen profession (if affordable).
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

    /// Attempts to spend bonus points to meet `profession`'s minimums.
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
        self.auto_spend_for_profession(profession);
        self.recalculate_vitals();
    }

    /// Adjust an attribute by `+1` or `-1` (bounded by race base floor and 100 ceiling).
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

#[derive(Debug, Clone)]
pub struct Party {
    pub members: Vec<Character>,
    pub gold: u32,
}

impl Party {
    /// Creates an iconic, balanced 6-member Wizardry 8 starter party ready for the Monastery.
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
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_party_has_six_valid_heroes() {
        let party = Party::default_starter();
        assert_eq!(party.members.len(), MAX_PARTY_SIZE);
        for hero in &party.members {
            assert!(
                hero.is_profession_valid(),
                "{} ({:?} {:?}) should qualify for {:?}",
                hero.name,
                hero.race,
                hero.gender,
                hero.profession
            );
            assert!(hero.max_hp > 10);
            assert!(hero.max_stamina > 50);
        }
        // Mage & Priest start with spell points; Fighter does not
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
}
