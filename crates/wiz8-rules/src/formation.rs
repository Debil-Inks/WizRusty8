//! Classic Wizardry 8 5-Zone Party Formation Wheel (`Front`, `Left`, `Right`, `Center`, `Rear`)
//! plus weapon reach (`Short`, `Extended`, `Thrown`, `Long`) and enemy encounter range (`Close`, `Mid`, `Far`).

use crate::professions::Profession;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FormationZone {
    Front = 0,
    Left = 1,
    Right = 2,
    Center = 3,
    Rear = 4,
}

impl FormationZone {
    pub const ALL: [FormationZone; 5] = [
        FormationZone::Front,
        FormationZone::Left,
        FormationZone::Right,
        FormationZone::Center,
        FormationZone::Rear,
    ];

    pub fn from_u8(v: u8) -> Self {
        match v {
            0 => Self::Front,
            1 => Self::Left,
            2 => Self::Right,
            3 => Self::Center,
            _ => Self::Rear,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Front => "FRONT",
            Self::Left => "LEFT",
            Self::Right => "RIGHT",
            Self::Center => "CENTER",
            Self::Rear => "REAR",
        }
    }

    pub fn badge(self) -> &'static str {
        match self {
            Self::Front => "FRT",
            Self::Left => "LFT",
            Self::Right => "RGT",
            Self::Center => "CTR",
            Self::Rear => "RER",
        }
    }

    pub fn short_char(self) -> char {
        match self {
            Self::Front => 'F',
            Self::Left => 'L',
            Self::Right => 'R',
            Self::Center => 'C',
            Self::Rear => 'B',
        }
    }

    /// Relative targeting weight when a melee enemy attacks the party.
    /// Front-line warriors soak the brunt of attacks, shielding Center/Rear casters.
    pub fn enemy_target_weight(self) -> u32 {
        match self {
            Self::Front => 6,
            Self::Left | Self::Right => 3,
            Self::Center => 1,
            Self::Rear => 1,
        }
    }

    /// AC bonus from being screened behind the party formation.
    pub fn cover_ac_bonus(self) -> i32 {
        match self {
            Self::Front => 0,
            Self::Left | Self::Right => 1,
            Self::Center => 2,
            Self::Rear => 4,
        }
    }

    /// Next zone when cycling with a hotkey.
    pub fn next(self) -> Self {
        Self::ALL[(self as usize + 1) % Self::ALL.len()]
    }

    /// Sensible default zone for a given Wizardry 8 profession.
    pub fn default_for_profession(prof: Profession) -> Self {
        match prof {
            Profession::Fighter
            | Profession::Valkyrie
            | Profession::Lord
            | Profession::Samurai
            | Profession::Monk => Self::Front,
            Profession::Ranger | Profession::Rogue | Profession::Ninja => Self::Left,
            Profession::Bard | Profession::Gadgeteer => Self::Right,
            Profession::Priest | Profession::Alchemist => Self::Center,
            Profession::Mage | Profession::Psionic | Profession::Bishop => Self::Rear,
        }
    }
}

/// Verified `ITEMS.DBS` `rec[71]` weapon reach classes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WeaponRange {
    Short = 0,
    Extended = 1,
    Thrown = 2,
    Long = 3,
}

impl WeaponRange {
    pub fn from_u8(v: u8) -> Self {
        match v {
            0 => Self::Short,
            1 => Self::Extended,
            2 => Self::Thrown,
            _ => Self::Long,
        }
    }

    pub fn tag(self) -> &'static str {
        match self {
            Self::Short => "MEL",
            Self::Extended => "EXT",
            Self::Thrown => "THR",
            Self::Long => "RNG",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Short => "Short Melee",
            Self::Extended => "Extended Reach",
            Self::Thrown => "Thrown/Mid",
            Self::Long => "Long Range",
        }
    }
}

/// Distance band of an enemy pack relative to the party in 3D combat.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EnemyRange {
    Close,
    Mid,
    Far,
}

impl EnemyRange {
    pub fn label(self) -> &'static str {
        match self {
            Self::Close => "CLOSE",
            Self::Mid => "MID",
            Self::Far => "FAR",
        }
    }

    pub fn advance(self) -> Self {
        match self {
            Self::Far => Self::Mid,
            Self::Mid | Self::Close => Self::Close,
        }
    }

    /// Returns whether a hero in `zone` wielding `weapon_range` can strike an enemy at `self`
    /// without penalty. (`true` = full strike, `false` = out of reach).
    pub fn can_hero_strike(self, zone: FormationZone, weapon_range: WeaponRange) -> bool {
        match self {
            EnemyRange::Close => match weapon_range {
                WeaponRange::Short => {
                    matches!(zone, FormationZone::Front | FormationZone::Left | FormationZone::Right)
                }
                WeaponRange::Extended => zone != FormationZone::Rear,
                WeaponRange::Thrown | WeaponRange::Long => true,
            },
            EnemyRange::Mid => matches!(
                weapon_range,
                WeaponRange::Extended | WeaponRange::Thrown | WeaponRange::Long
            ),
            EnemyRange::Far => matches!(weapon_range, WeaponRange::Thrown | WeaponRange::Long),
        }
    }
}
