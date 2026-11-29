//! All 11 Wizardry 8 playable races with base Male/Female attributes and resistances.

use crate::party::Attributes;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Gender {
    Male,
    Female,
}

impl Gender {
    pub fn toggle(self) -> Self {
        match self {
            Self::Male => Self::Female,
            Self::Female => Self::Male,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Male => "Male",
            Self::Female => "Female",
        }
    }

    pub fn short(self) -> &'static str {
        match self {
            Self::Male => "M",
            Self::Female => "F",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Resistances {
    pub fire: i16,
    pub water: i16,
    pub air: i16,
    pub earth: i16,
    pub mental: i16,
    pub divine: i16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Race {
    Human,
    Elf,
    Dwarf,
    Gnome,
    Hobbit,
    Faerie,
    Lizardman,
    Dracon,
    Felpurr,
    Rawulf,
    Mook,
}

impl Race {
    pub const ALL: [Race; 11] = [
        Race::Human,
        Race::Elf,
        Race::Dwarf,
        Race::Gnome,
        Race::Hobbit,
        Race::Faerie,
        Race::Lizardman,
        Race::Dracon,
        Race::Felpurr,
        Race::Rawulf,
        Race::Mook,
    ];

    pub fn index(self) -> usize {
        Self::ALL.iter().position(|&r| r == self).unwrap_or(0)
    }

    pub fn next(self) -> Self {
        Self::ALL[(self.index() + 1) % Self::ALL.len()]
    }

    pub fn prev(self) -> Self {
        Self::ALL[(self.index() + Self::ALL.len() - 1) % Self::ALL.len()]
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Human => "Human",
            Self::Elf => "Elf",
            Self::Dwarf => "Dwarf",
            Self::Gnome => "Gnome",
            Self::Hobbit => "Hobbit",
            Self::Faerie => "Faerie",
            Self::Lizardman => "Lizardman",
            Self::Dracon => "Dracon",
            Self::Felpurr => "Felpurr",
            Self::Rawulf => "Rawulf",
            Self::Mook => "Mook",
        }
    }

    /// Portrait filename stem prefix inside `Data/Portraits/Large/` (e.g. `LDWARF`).
    pub fn portrait_prefix(self) -> &'static str {
        match self {
            Self::Human => "LHUM",
            Self::Elf => "LELF",
            Self::Dwarf => "LDWARF",
            Self::Gnome => "LGNOME",
            Self::Hobbit => "LHOB",
            Self::Faerie => "LFAER",
            Self::Lizardman => "LLIZ",
            Self::Dracon => "LDRAC",
            Self::Felpurr => "LFELP",
            Self::Rawulf => "LRAW",
            Self::Mook => "LMOOK",
        }
    }

    /// Base 7 attributes (`STR, INT, PIE, VIT, DEX, SPD, SEN`) for race + gender.
    pub fn base_attributes(self, gender: Gender) -> Attributes {
        let mut a = match self {
            Self::Human => Attributes::new(45, 45, 45, 45, 45, 45, 45),
            Self::Elf => Attributes::new(35, 55, 50, 35, 50, 50, 45),
            Self::Dwarf => Attributes::new(55, 35, 50, 60, 40, 30, 45),
            Self::Gnome => Attributes::new(40, 55, 55, 45, 45, 40, 40),
            Self::Hobbit => Attributes::new(35, 40, 40, 40, 55, 50, 55),
            Self::Faerie => Attributes::new(25, 55, 45, 30, 55, 60, 50),
            Self::Lizardman => Attributes::new(65, 25, 30, 65, 45, 45, 35),
            Self::Dracon => Attributes::new(60, 35, 35, 60, 45, 45, 40),
            Self::Felpurr => Attributes::new(40, 50, 35, 35, 55, 60, 45),
            Self::Rawulf => Attributes::new(50, 35, 60, 50, 45, 45, 40),
            Self::Mook => Attributes::new(55, 55, 35, 50, 40, 35, 50),
        };
        // Wizardry 8 gender modifiers: Male +5 STR / -5 PIE, Female -5 STR / +5 PIE (approx).
        match gender {
            Gender::Male => {
                a.strength = (a.strength + 5).min(100);
            }
            Gender::Female => {
                a.strength = a.strength.saturating_sub(5);
                a.piety = (a.piety + 5).min(100);
                a.senses = (a.senses + 5).min(100);
            }
        }
        a
    }

    /// Natural racial resistances (Fire, Water, Air, Earth, Mental, Divine).
    pub fn resistances(self) -> Resistances {
        match self {
            Self::Human => Resistances::default(),
            Self::Elf => Resistances {
                mental: 15,
                divine: 10,
                ..Default::default()
            },
            Self::Dwarf => Resistances {
                earth: 20,
                fire: 10,
                water: 10,
                ..Default::default()
            },
            Self::Gnome => Resistances {
                earth: 15,
                divine: 15,
                ..Default::default()
            },
            Self::Hobbit => Resistances {
                air: 15,
                divine: 15,
                ..Default::default()
            },
            Self::Faerie => Resistances {
                fire: 10,
                water: 10,
                air: 20,
                earth: 10,
                mental: 20,
                divine: 20,
            },
            Self::Lizardman => Resistances {
                fire: 15,
                water: 15,
                earth: 10,
                mental: -10,
                ..Default::default()
            },
            Self::Dracon => Resistances {
                fire: 20,
                water: 10,
                earth: 10,
                ..Default::default()
            },
            Self::Felpurr => Resistances {
                air: 15,
                mental: 10,
                ..Default::default()
            },
            Self::Rawulf => Resistances {
                divine: 20,
                water: 10,
                ..Default::default()
            },
            Self::Mook => Resistances {
                water: 20,
                mental: 10,
                ..Default::default()
            },
        }
    }
}
