//! All 15 Wizardry 8 professions with eligibility rules, stat minimums, and magic schools.

use crate::party::Attributes;
use crate::races::Gender;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SpellSchool {
    None,
    Mage,
    Priest,
    Alchemist,
    Psionic,
    AllFour,
}

impl SpellSchool {
    pub fn label(self) -> &'static str {
        match self {
            Self::None => "Martial",
            Self::Mage => "Wizardry",
            Self::Priest => "Divinity",
            Self::Alchemist => "Alchemy",
            Self::Psionic => "Psionics",
            Self::AllFour => "All 4 Schools",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Profession {
    Fighter,
    Rogue,
    Ranger,
    Bard,
    Alchemist,
    Mage,
    Priest,
    Psionic,
    Gadgeteer,
    Bishop,
    Valkyrie,
    Lord,
    Ninja,
    Monk,
    Samurai,
}

impl Profession {
    pub const ALL: [Profession; 15] = [
        Profession::Fighter,
        Profession::Rogue,
        Profession::Ranger,
        Profession::Bard,
        Profession::Alchemist,
        Profession::Mage,
        Profession::Priest,
        Profession::Psionic,
        Profession::Gadgeteer,
        Profession::Bishop,
        Profession::Valkyrie,
        Profession::Lord,
        Profession::Ninja,
        Profession::Monk,
        Profession::Samurai,
    ];

    pub fn index(self) -> usize {
        Self::ALL.iter().position(|&p| p == self).unwrap_or(0)
    }

    pub fn next(self) -> Self {
        Self::ALL[(self.index() + 1) % Self::ALL.len()]
    }

    pub fn prev(self) -> Self {
        Self::ALL[(self.index() + Self::ALL.len() - 1) % Self::ALL.len()]
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Fighter => "Fighter",
            Self::Rogue => "Rogue",
            Self::Ranger => "Ranger",
            Self::Bard => "Bard",
            Self::Alchemist => "Alchemist",
            Self::Mage => "Mage",
            Self::Priest => "Priest",
            Self::Psionic => "Psionic",
            Self::Gadgeteer => "Gadgeteer",
            Self::Bishop => "Bishop",
            Self::Valkyrie => "Valkyrie",
            Self::Lord => "Lord",
            Self::Ninja => "Ninja",
            Self::Monk => "Monk",
            Self::Samurai => "Samurai",
        }
    }

    pub fn spell_school(self) -> SpellSchool {
        match self {
            Self::Fighter | Self::Rogue | Self::Bard | Self::Gadgeteer => SpellSchool::None,
            Self::Mage | Self::Samurai => SpellSchool::Mage,
            Self::Priest | Self::Valkyrie | Self::Lord => SpellSchool::Priest,
            Self::Alchemist | Self::Ranger | Self::Ninja => SpellSchool::Alchemist,
            Self::Psionic | Self::Monk => SpellSchool::Psionic,
            Self::Bishop => SpellSchool::AllFour,
        }
    }

    /// Minimum attributes (`STR, INT, PIE, VIT, DEX, SPD, SEN`) required to qualify.
    pub fn min_attributes(self) -> Attributes {
        match self {
            Self::Fighter => Attributes::new(55, 0, 0, 50, 0, 0, 0),
            Self::Rogue => Attributes::new(0, 0, 0, 0, 55, 50, 50),
            Self::Ranger => Attributes::new(45, 45, 0, 45, 50, 45, 55),
            Self::Bard => Attributes::new(0, 45, 0, 0, 50, 45, 50),
            Self::Alchemist => Attributes::new(0, 55, 0, 0, 50, 0, 0),
            Self::Mage => Attributes::new(0, 55, 0, 0, 0, 0, 45),
            Self::Priest => Attributes::new(0, 0, 55, 45, 0, 0, 0),
            Self::Psionic => Attributes::new(0, 55, 0, 45, 0, 0, 50),
            Self::Gadgeteer => Attributes::new(0, 50, 0, 0, 55, 0, 45),
            Self::Bishop => Attributes::new(0, 55, 55, 0, 0, 0, 45),
            Self::Valkyrie => Attributes::new(50, 0, 50, 50, 45, 45, 0),
            Self::Lord => Attributes::new(50, 0, 50, 50, 45, 45, 0),
            Self::Ninja => Attributes::new(45, 45, 0, 45, 55, 55, 50),
            Self::Monk => Attributes::new(50, 45, 45, 45, 50, 55, 45),
            Self::Samurai => Attributes::new(50, 50, 0, 45, 50, 50, 45),
        }
    }

    pub fn gender_allowed(self, gender: Gender) -> bool {
        match self {
            Self::Valkyrie => gender == Gender::Female,
            _ => true,
        }
    }

    pub fn is_eligible(self, attrs: Attributes, gender: Gender) -> bool {
        if !self.gender_allowed(gender) {
            return false;
        }
        let min = self.min_attributes();
        attrs.strength >= min.strength
            && attrs.intelligence >= min.intelligence
            && attrs.piety >= min.piety
            && attrs.vitality >= min.vitality
            && attrs.dexterity >= min.dexterity
            && attrs.speed >= min.speed
            && attrs.senses >= min.senses
    }

    /// Base hit-die per level for clean-room HP calculation.
    pub fn hp_base(self) -> i32 {
        match self {
            Self::Fighter | Self::Lord | Self::Valkyrie => 14,
            Self::Ranger | Self::Samurai | Self::Monk | Self::Ninja => 11,
            Self::Rogue | Self::Bard | Self::Gadgeteer | Self::Priest => 9,
            Self::Mage | Self::Alchemist | Self::Psionic | Self::Bishop => 7,
        }
    }

    /// Base spell-point multiplier at Level 1 (0 for pure martial classes).
    pub fn sp_base(self) -> i32 {
        match self {
            Self::Mage | Self::Priest | Self::Alchemist | Self::Psionic | Self::Bishop => 12,
            Self::Valkyrie | Self::Lord | Self::Ranger | Self::Samurai | Self::Monk | Self::Ninja => 4,
            _ => 0,
        }
    }

    /// Short signature starting gear description shown on the character sheet.
    pub fn starting_kit_hint(self) -> &'static str {
        match self {
            Self::Fighter => "Longsword, Heater Shield, Studded Cuirass",
            Self::Rogue => "Dagger, Short Bow, Leather Armor",
            Self::Ranger => "Short Bow, Short Sword, Leather Cuirass",
            Self::Bard => "Poet's Lute, Rapier, Leather Armor",
            Self::Alchemist => "Dagger, Stink Bomb, Leather Robe",
            Self::Mage => "Quarterstaff, Mage Robe, Energy Blast",
            Self::Priest => "Mace, Chain Hauberk, Heal Wounds",
            Self::Psionic => "Quarterstaff, Robe, Mental Arrow",
            Self::Gadgeteer => "Omnigun, Wrench, Leather Cuirass",
            Self::Bishop => "Quarterstaff, Robe, Bless + Energy Blast",
            Self::Valkyrie => "Spear, Round Shield, Chain Armor",
            Self::Lord => "Longsword, Shield, Chain Hauberk",
            Self::Ninja => "Sai, Shuriken, Black Garb",
            Self::Monk => "Quarterstaff, Martial Arts, Robe",
            Self::Samurai => "Katana, Wakizashi, Do-Maru Armor",
        }
    }
}
