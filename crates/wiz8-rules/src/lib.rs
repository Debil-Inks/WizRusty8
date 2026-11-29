//! Clean-room Wizardry 8 RPG ruleset: Races, Professions, Attributes,
//! Inventory/Equipment, Phase-Based Combat, Save/Load, and 6-member Party management.

pub mod combat;
pub mod inventory;
pub mod lockpick;
pub mod party;
pub mod professions;
pub mod quests;
pub mod races;
pub mod rpc;
pub mod save;

pub use combat::{CombatEnemy, CombatOutcome, CombatSpell, CombatState, PlannedAction};
pub use inventory::{Equipment, EquipmentSlot, InventoryItem};
pub use lockpick::{LockpickOutcome, LockpickState, TrapKind};
pub use party::{AttributeKind, Attributes, Character, Party};
pub use professions::{Profession, SpellSchool};
pub use quests::{QuestEntry, QuestJournal, QuestStatus};
pub use races::{Gender, Race, Resistances};
pub use rpc::{find_rpc_for_nsf, RpcTemplate, ICONIC_RPCS};
pub use save::SaveSnapshot;
