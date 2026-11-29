//! Clean-room Wizardry 8 character skill system (with profession starters & practice-by-doing).

use crate::professions::Profession;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SkillKind {
    CloseCombat,
    Weaponry,
    Ranged,
    Wizardry,
    Divinity,
    LocksAndTraps,
    Mythology,
    Scouting,
}

impl SkillKind {
    pub const ALL: [SkillKind; 8] = [
        SkillKind::CloseCombat,
        SkillKind::Weaponry,
        SkillKind::Ranged,
        SkillKind::Wizardry,
        SkillKind::Divinity,
        SkillKind::LocksAndTraps,
        SkillKind::Mythology,
        SkillKind::Scouting,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::CloseCombat => "Close Combat",
            Self::Weaponry => "Weaponry",
            Self::Ranged => "Ranged Combat",
            Self::Wizardry => "Wizardry",
            Self::Divinity => "Divinity",
            Self::LocksAndTraps => "Locks & Traps",
            Self::Mythology => "Mythology",
            Self::Scouting => "Scouting",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Skills {
    pub close_combat: u8,
    pub weaponry: u8,
    pub ranged: u8,
    pub wizardry: u8,
    pub divinity: u8,
    pub locks_and_traps: u8,
    pub mythology: u8,
    pub scouting: u8,
}

impl Skills {
    pub fn for_profession(profession: Profession) -> Self {
        match profession {
            Profession::Fighter => Self {
                close_combat: 18,
                weaponry: 16,
                ranged: 8,
                scouting: 6,
                ..Default::default()
            },
            Profession::Rogue => Self {
                close_combat: 10,
                weaponry: 12,
                ranged: 14,
                locks_and_traps: 24,
                scouting: 18,
                ..Default::default()
            },
            Profession::Ranger => Self {
                close_combat: 10,
                weaponry: 10,
                ranged: 22,
                locks_and_traps: 8,
                scouting: 22,
                mythology: 10,
                ..Default::default()
            },
            Profession::Bard => Self {
                close_combat: 8,
                weaponry: 10,
                ranged: 10,
                locks_and_traps: 14,
                mythology: 16,
                scouting: 12,
                ..Default::default()
            },
            Profession::Mage => Self {
                wizardry: 24,
                mythology: 16,
                scouting: 6,
                ..Default::default()
            },
            Profession::Priest => Self {
                close_combat: 8,
                weaponry: 8,
                divinity: 24,
                mythology: 14,
                ..Default::default()
            },
            Profession::Alchemist | Profession::Psionic => Self {
                wizardry: 20,
                divinity: 8,
                mythology: 14,
                scouting: 8,
                ..Default::default()
            },
            Profession::Gadgeteer => Self {
                ranged: 16,
                locks_and_traps: 24,
                scouting: 16,
                mythology: 10,
                ..Default::default()
            },
            Profession::Bishop => Self {
                wizardry: 18,
                divinity: 18,
                mythology: 20,
                ..Default::default()
            },
            Profession::Valkyrie | Profession::Lord => Self {
                close_combat: 16,
                weaponry: 14,
                divinity: 10,
                mythology: 8,
                scouting: 8,
                ..Default::default()
            },
            Profession::Ninja => Self {
                close_combat: 14,
                weaponry: 14,
                ranged: 14,
                locks_and_traps: 16,
                scouting: 18,
                ..Default::default()
            },
            Profession::Monk => Self {
                close_combat: 20,
                weaponry: 12,
                wizardry: 10,
                mythology: 12,
                scouting: 10,
                ..Default::default()
            },
            Profession::Samurai => Self {
                close_combat: 16,
                weaponry: 18,
                wizardry: 10,
                mythology: 10,
                scouting: 8,
                ..Default::default()
            },
        }
    }

    pub fn get(self, kind: SkillKind) -> u8 {
        match kind {
            SkillKind::CloseCombat => self.close_combat,
            SkillKind::Weaponry => self.weaponry,
            SkillKind::Ranged => self.ranged,
            SkillKind::Wizardry => self.wizardry,
            SkillKind::Divinity => self.divinity,
            SkillKind::LocksAndTraps => self.locks_and_traps,
            SkillKind::Mythology => self.mythology,
            SkillKind::Scouting => self.scouting,
        }
    }

    pub fn get_mut(&mut self, kind: SkillKind) -> &mut u8 {
        match kind {
            SkillKind::CloseCombat => &mut self.close_combat,
            SkillKind::Weaponry => &mut self.weaponry,
            SkillKind::Ranged => &mut self.ranged,
            SkillKind::Wizardry => &mut self.wizardry,
            SkillKind::Divinity => &mut self.divinity,
            SkillKind::LocksAndTraps => &mut self.locks_and_traps,
            SkillKind::Mythology => &mut self.mythology,
            SkillKind::Scouting => &mut self.scouting,
        }
    }

    pub fn to_array(self) -> [u8; 8] {
        [
            self.close_combat,
            self.weaponry,
            self.ranged,
            self.wizardry,
            self.divinity,
            self.locks_and_traps,
            self.mythology,
            self.scouting,
        ]
    }

    pub fn from_array(a: [u8; 8]) -> Self {
        Self {
            close_combat: a[0],
            weaponry: a[1],
            ranged: a[2],
            wizardry: a[3],
            divinity: a[4],
            locks_and_traps: a[5],
            mythology: a[6],
            scouting: a[7],
        }
    }

    /// Organic Wizardry 8 practice-by-doing skill tick (capped at 100).
    pub fn practice(&mut self, kind: SkillKind, gain: u8) {
        let cur = self.get_mut(kind);
        *cur = cur.saturating_add(gain).min(100);
    }
}
