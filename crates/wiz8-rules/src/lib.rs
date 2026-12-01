//! Clean-room Wizardry 8 RPG ruleset: Races, Professions, Attributes,
//! Inventory/Equipment, Phase-Based Combat, Save/Load, and 6-member Party management.

pub mod alchemy;
pub mod bosses;
pub mod camp;
pub mod combat;
pub mod crafting;
pub mod factions;
pub mod formation;
pub mod inventory;
pub mod lockpick;
pub mod party;
pub mod professions;
pub mod quests;
pub mod races;
pub mod rpc;
pub mod save;
pub mod skills;
pub mod spells_cast;

pub use alchemy::{can_mix_recipe, mix_alchemy_recipe, AlchemyRecipe};
pub use bosses::{find_boss_by_label, find_boss_for_level, BossDef, ICONIC_BOSSES};
pub use camp::{compute_ambush_chance_pct, execute_camp_rest, CampDuration, CampResult, ZoneSafety};
pub use crafting::{assemble_gadget, coat_equipped_weapon, GadgetBlueprint, WeaponCoat};
pub use factions::{Faction, FactionLedger, Standing};

pub use combat::{
    CombatEnemy, CombatOutcome, CombatSpell, CombatState, EnemyAbility, PlannedAction,
    RoundEffects, StatusEffect,
};
pub use formation::{EnemyRange, FormationZone, WeaponRange};
pub use inventory::{Equipment, EquipmentSlot, InventoryItem};
pub use lockpick::{LockpickOutcome, LockpickState, TrapKind};
pub use party::{AttributeKind, Attributes, Character, Party};
pub use professions::{Profession, SpellSchool};
pub use quests::{find_nsf_quest_reward, NsfQuestReward, QuestEntry, QuestJournal, QuestStatus};
pub use races::{Gender, Race, Resistances};
pub use rpc::{find_rpc_for_nsf, RpcTemplate, ICONIC_RPCS};
pub use save::{SaveSlotMeta, SaveSnapshot, NUM_SAVE_SLOTS};
pub use skills::{SkillKind, Skills};
pub use spells_cast::{cast_utility_spell, ActiveBuffs, UtilityCastResult, UtilitySpell};
