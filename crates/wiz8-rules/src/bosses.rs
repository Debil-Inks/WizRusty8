//! Iconic Wizardry 8 Named Boss Encounters, Legendary `ITEMS.DBS` Drops & Trophies (Milestone 15).
//!
//! Each boss maps to its verified `MONSTERS.DBS` record, `.MON`/`.MLS` 3D model,
//! zone key, `FACT.DBS`/campaign trophy ID, and guaranteed legendary `ITEMS.DBS` drops.

use crate::combat::EnemyAbility;

#[derive(Debug, Clone, Copy)]
pub struct BossDef {
    pub id: &'static str,
    pub zone_match: &'static str,
    pub name: &'static str,
    pub title: &'static str,
    pub mon_vfs_key: &'static str,
    pub scale: f32,
    pub level: u8,
    pub hp: i32,
    pub ac: i32,
    pub min_dmg: i32,
    pub max_dmg: i32,
    pub attack_rating: i32,
    pub swings: u8,
    pub speed: i32,
    pub xp_reward: u32,
    pub gold_reward: u32,
    pub ability: Option<EnemyAbility>,
    pub fact_id: u32,
    pub fact_name: &'static str,
    /// Guaranteed real `ITEMS.DBS` legendary drops on defeat.
    pub legendary_item_ids: &'static [usize],
    pub is_final_boss: bool,
}

pub const ICONIC_BOSSES: &[BossDef] = &[
    BossDef {
        id: "boss_gregor",
        zone_match: "MONASTERY1",
        name: "Gregor",
        title: "GREGOR, MONASTERY HORROR",
        mon_vfs_key: "Data/Monsters/WATER_SCORP_IDLE.MON",
        scale: 1.28,
        level: 8,
        hp: 95,
        ac: 11,
        min_dmg: 6,
        max_dmg: 12,
        attack_rating: 18,
        swings: 3,
        speed: 65,
        xp_reward: 4000,
        gold_reward: 350,
        ability: Some(EnemyAbility::PoisonBite),
        fact_id: 9101,
        fact_name: "WIZ8_BOSS_GREGOR_SLAIN",
        legendary_item_ids: &[466, 336], // Burning Spear + Potion of Mod. Heal
        is_final_boss: false,
    },
    BossDef {
        id: "boss_savant",
        zone_match: "ARNIKA",
        name: "Savant Commander",
        title: "SAVANT TROOPER COMMANDER",
        mon_vfs_key: "Data/Monsters/SAVANT_TROOPER_IDLE.MON",
        scale: 1.26,
        level: 10,
        hp: 155,
        ac: 14,
        min_dmg: 8,
        max_dmg: 15,
        attack_rating: 24,
        swings: 2,
        speed: 72,
        xp_reward: 6200,
        gold_reward: 650,
        ability: Some(EnemyAbility::RangedBolt),
        fact_id: 9102,
        fact_name: "WIZ8_BOSS_SAVANT_SLAIN",
        legendary_item_ids: &[795, 683], // Enchanted Longsword + Lightning Rod
        is_final_boss: false,
    },
    BossDef {
        id: "boss_steelhide",
        zone_match: "SWAMP",
        name: "Steelhide",
        title: "STEELHIDE, SWAMP LEVIATHAN",
        mon_vfs_key: "Data/Monsters/CROCODILE_IDLE.MON",
        scale: 1.38,
        level: 15,
        hp: 240,
        ac: 17,
        min_dmg: 10,
        max_dmg: 20,
        attack_rating: 28,
        swings: 3,
        speed: 68,
        xp_reward: 10500,
        gold_reward: 1100,
        ability: Some(EnemyAbility::AcidSpit),
        fact_id: 9103,
        fact_name: "WIZ8_BOSS_STEELHIDE_SLAIN",
        legendary_item_ids: &[815, 679], // Dread Spear + Dragonhide Cloak
        is_final_boss: false,
    },
    BossDef {
        id: "boss_rapax",
        zone_match: "RAPAX",
        name: "Rapax Demon Templar",
        title: "RAPAX DEMON TEMPLAR",
        mon_vfs_key: "Data/Monsters/GDEMON_IDLE.MON",
        scale: 1.32,
        level: 17,
        hp: 280,
        ac: 18,
        min_dmg: 12,
        max_dmg: 22,
        attack_rating: 32,
        swings: 3,
        speed: 75,
        xp_reward: 14000,
        gold_reward: 1600,
        ability: Some(EnemyAbility::RangedBolt),
        fact_id: 9104,
        fact_name: "WIZ8_BOSS_RAPAX_SLAIN",
        legendary_item_ids: &[805, 320], // Cloak of Many Colors + Pipes of Doom
        is_final_boss: false,
    },
    BossDef {
        id: "boss_nebdar",
        zone_match: "ASCENSION",
        name: "Nebdar",
        title: "NEBDAR, GUARDIAN OF THE COSMIC CIRCLE",
        mon_vfs_key: "Data/Monsters/SORCERESS_IDLE.MON",
        scale: 1.25,
        level: 20,
        hp: 340,
        ac: 19,
        min_dmg: 14,
        max_dmg: 26,
        attack_rating: 36,
        swings: 2,
        speed: 80,
        xp_reward: 25000,
        gold_reward: 3500,
        ability: Some(EnemyAbility::RangedBolt),
        fact_id: 9105,
        fact_name: "WIZ8_BOSS_NEBDAR_SLAIN",
        legendary_item_ids: &[818, 812], // Amulet of Nebdar + Ring of Power
        is_final_boss: true,
    },
];

pub fn find_boss_for_level(level_key: &str) -> Option<&'static BossDef> {
    let u = level_key.to_ascii_uppercase();
    ICONIC_BOSSES.iter().find(|b| u.contains(b.zone_match))
}

pub fn find_boss_by_label(label: &str) -> Option<&'static BossDef> {
    let u = label.to_ascii_uppercase();
    if !u.starts_with("BOSS:") {
        return None;
    }
    ICONIC_BOSSES
        .iter()
        .find(|b| u.contains(&b.name.to_ascii_uppercase()))
}
