//! Clean-room Wizardry 8 RPG ruleset: Races, Professions, Attributes,
//! derived combat/magic stats, and 6-member Party management.

pub mod party;
pub mod professions;
pub mod races;

pub use party::{AttributeKind, Attributes, Character, Party};
pub use professions::{Profession, SpellSchool};
pub use races::{Gender, Race, Resistances};
