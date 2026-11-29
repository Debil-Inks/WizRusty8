//! Quest Journal & `FACT.DBS` story state tracker for `WizRusty8`.
//!
//! Connects gameplay milestones (NPC dialogue, RPC recruitment, unlocking `.PVL`
//! safes/doors, looting containers, reaching zones, winning battles) to real
//! `FACT.DBS` IDs verified from Wizardry 8 (`FACT_VI_IN_PARTY = 195`,
//! `FACT_MYLES_IN_PARTY = 209`, `FACT_ARNIKA_MYLES_MEET_ONCE = 28`,
//! `FACT_ARNIKA_BANK_VAULT_OPEN = 36`, `FACT_SPARKLE_IN_PARTY = 170`,
//! `FACT_RFS81_HAS_BEEN_FIXED = 68`, `FACT_ASTRAL_POSSESS = 34`, etc.).

use std::collections::HashSet;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QuestStatus {
    Active,
    Completed,
}

#[derive(Debug, Clone)]
pub struct QuestEntry {
    pub id: &'static str,
    pub title: &'static str,
    pub zone: &'static str,
    pub objective: &'static str,
    pub fact_id: u32,
    pub fact_name: &'static str,
}

#[derive(Debug, Clone)]
pub struct QuestJournal {
    pub active_facts: HashSet<u32>,
    pub fact_log: Vec<(u32, String)>,
}

impl Default for QuestJournal {
    fn default() -> Self {
        Self::new()
    }
}

/// Verified `.NSF` NPC quest reward & `FACT.DBS` hook (Milestone 11).
#[derive(Debug, Clone, Copy)]
pub struct NsfQuestReward {
    pub nsf_stem: &'static str,
    pub fact_id: u32,
    pub fact_name: &'static str,
    pub xp_each: u32,
    pub gold: u32,
    /// Optional real `ITEMS.DBS` item ID (e.g. `#588` Wheel Key, `#433` Tarnished Brass Key, `#446` Storage Key).
    pub reward_item_id: Option<usize>,
    pub message: &'static str,
}

pub const NSF_QUEST_REWARDS: &[NsfQuestReward] = &[
    NsfQuestReward {
        nsf_stem: "NPC_VI",
        fact_id: 193,
        fact_name: "FACT_VI_RESCUED",
        xp_each: 200,
        gold: 75,
        reward_item_id: Some(588), // Wheel Key
        message: "Vi Domina hands you the Wheel Key for the Monastery gate (+200 XP, +75g)!",
    },
    NsfQuestReward {
        nsf_stem: "NPC_MYLES",
        fact_id: 28,
        fact_name: "FACT_ARNIKA_MYLES_MEET_ONCE",
        xp_each: 250,
        gold: 120,
        reward_item_id: Some(433), // Tarnished Brass Key
        message: "Myles slips you a Tarnished Brass Key for prison/cell locks (+250 XP, +120g)!",
    },
    NsfQuestReward {
        nsf_stem: "NPC_BURZ",
        fact_id: 9010,
        fact_name: "WIZ8_BURZ_TRYNTON_GIFT",
        xp_each: 300,
        gold: 100,
        reward_item_id: Some(446), // Storage Key
        message: "Burz shares Trynton intel and a Storage Key for vaults/safes (+300 XP, +100g)!",
    },
    NsfQuestReward {
        nsf_stem: "NPC_ANTONE",
        fact_id: 9011,
        fact_name: "WIZ8_ANTONE_ARMORY_TIP",
        xp_each: 350,
        gold: 150,
        reward_item_id: Some(454), // Portcullis Key
        message: "Antone gives you a Portcullis Key for castle gates (+350 XP, +150g)!",
    },
    NsfQuestReward {
        nsf_stem: "NPC_RFS81A",
        fact_id: 68,
        fact_name: "FACT_RFS81_HAS_BEEN_FIXED",
        xp_each: 450,
        gold: 0,
        reward_item_id: Some(421), // Key of Serenity
        message: "RFS-81 transfers the Key of Serenity & diagnostic data (+450 XP)!",
    },
];

pub fn find_nsf_quest_reward(nsf_key: &str) -> Option<&'static NsfQuestReward> {
    let upper = nsf_key.to_ascii_uppercase();
    NSF_QUEST_REWARDS
        .iter()
        .find(|r| upper.contains(r.nsf_stem))
}

impl QuestJournal {
    pub fn new() -> Self {
        Self {
            active_facts: HashSet::new(),
            fact_log: Vec::new(),
        }
    }

    pub fn set_fact(&mut self, fact_id: u32, fact_name: impl Into<String>) -> bool {
        if self.active_facts.insert(fact_id) {
            self.fact_log.push((fact_id, fact_name.into()));
            true
        } else {
            false
        }
    }

    pub fn has_fact(&self, fact_id: u32) -> bool {
        self.active_facts.contains(&fact_id)
    }

    pub fn quests(&self) -> Vec<(QuestEntry, QuestStatus)> {
        let defs = [
            QuestEntry {
                id: "q_monastery_beach",
                title: "Crash-Landed on Dominus",
                zone: "Lower Monastery",
                objective: "Loot the Starter Beach Chest and enter the Lower Monastery.",
                fact_id: 9001,
                fact_name: "WIZ8_MONASTERY_STARTER_LOOTED",
            },
            QuestEntry {
                id: "q_monastery_lock",
                title: "Secrets of the Monastery",
                zone: "Lower Monastery",
                objective: "Pick or unlock a Monastery door, safe, or tomb coffin.",
                fact_id: 9002,
                fact_name: "WIZ8_MONASTERY_LOCK_OPENED",
            },
            QuestEntry {
                id: "q_vi_domina",
                title: "Alliance with Vi Domina",
                zone: "Lower Monastery / Arnika",
                objective: "Speak with Vi Domina (NPC_VI.NSF) and recruit her to your party.",
                fact_id: 195,
                fact_name: "FACT_VI_IN_PARTY",
            },
            QuestEntry {
                id: "q_meet_myles",
                title: "A Guide in Arnika",
                zone: "Arnika",
                objective: "Meet Myles in Arnika (NPC_MYLES.NSF) and ask about the city.",
                fact_id: 28,
                fact_name: "FACT_ARNIKA_MYLES_MEET_ONCE",
            },
            QuestEntry {
                id: "q_recruit_myles",
                title: "Myles Joins the Company",
                zone: "Arnika",
                objective: "Recruit Myles (Rogue) into your adventuring party.",
                fact_id: 209,
                fact_name: "FACT_MYLES_IN_PARTY",
            },
            QuestEntry {
                id: "q_bank_vault",
                title: "Arnika Vault & Locks",
                zone: "Arnika",
                objective: "Crack a locked vault/safe door in Arnika or Monastery.",
                fact_id: 36,
                fact_name: "FACT_ARNIKA_BANK_VAULT_OPEN",
            },
            QuestEntry {
                id: "q_sparkle",
                title: "Recruit Sparkle or Madras",
                zone: "Trynton / Arnika Road",
                objective: "Meet & recruit Sparkle (FACT_SPARKLE_IN_PARTY) or Madras.",
                fact_id: 170,
                fact_name: "FACT_SPARKLE_IN_PARTY",
            },
            QuestEntry {
                id: "q_rfs81",
                title: "The Rogue Android RFS-81",
                zone: "Bayjin / Arnika",
                objective: "Speak with RFS-81 and bring the android monk into your party.",
                fact_id: 68,
                fact_name: "FACT_RFS81_HAS_BEEN_FIXED",
            },
            QuestEntry {
                id: "q_astral",
                title: "Path to the Cosmic Circle",
                zone: "Ascension Peak",
                objective: "Travel via Zone Portals to Ascension Peak and claim the Astral Dominae.",
                fact_id: 34,
                fact_name: "FACT_ASTRAL_POSSESS",
            },
            QuestEntry {
                id: "q_boss_gregor",
                title: "Boss Trophy: Gregor",
                zone: "Lower Monastery",
                objective: "Defeat Gregor, Monastery Horror (drops Burning Spear).",
                fact_id: 9101,
                fact_name: "WIZ8_BOSS_GREGOR_SLAIN",
            },
            QuestEntry {
                id: "q_boss_savant",
                title: "Boss Trophy: Savant Commander",
                zone: "Arnika",
                objective: "Defeat the Savant Trooper Commander (drops Enchanted Longsword).",
                fact_id: 9102,
                fact_name: "WIZ8_BOSS_SAVANT_SLAIN",
            },
            QuestEntry {
                id: "q_boss_steelhide",
                title: "Boss Trophy: Steelhide",
                zone: "Swamp",
                objective: "Slay Steelhide, Swamp Leviathan (drops Dread Spear).",
                fact_id: 9103,
                fact_name: "WIZ8_BOSS_STEELHIDE_SLAIN",
            },
            QuestEntry {
                id: "q_boss_nebdar",
                title: "Final Boss: Nebdar of the Circle",
                zone: "Ascension Peak",
                objective: "Conquer Nebdar at Ascension Peak to ascend the Cosmic Circle!",
                fact_id: 9105,
                fact_name: "WIZ8_BOSS_NEBDAR_SLAIN",
            },
        ];

        defs.into_iter()
            .map(|q| {
                let status = if self.has_fact(q.fact_id) {
                    QuestStatus::Completed
                } else {
                    QuestStatus::Active
                };
                (q, status)
            })
            .collect()
    }
}
