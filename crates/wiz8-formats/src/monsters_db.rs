//! Parser for Wizardry 8 `Data/Databases/MONSTERS.DBS`.
//!
//! Verified against `Wiz8.exe` (`FUN_0054a760`, evidence `ev_c6152337...`):
//! - Header: `count: u32` (595 in GOG v1.2.4).
//! - Body: `count` fixed records of `0x297` (663) bytes each.

use crate::items_db::{read_ascii_z, read_utf16le_z};
use thiserror::Error;

pub const MONSTER_RECORD_SIZE: usize = 0x297; // 663 bytes

#[derive(Debug, Error)]
pub enum MonstersDbError {
    #[error("MONSTERS.DBS too short: {0} bytes")]
    TooShort(usize),
    #[error("MONSTERS.DBS size mismatch: expected {expected} bytes for {count} monsters, got {actual}")]
    SizeMismatch {
        count: u32,
        expected: usize,
        actual: usize,
    },
}

#[derive(Debug, Clone)]
pub struct MonsterRecord {
    pub id: u32,
    /// Raw singular name as stored in `MONSTERS.DBS` (may include editor `#` tags).
    pub raw_name: String,
    /// Cleaned display name with trailing editor `# ...` tag stripped.
    pub name: String,
    pub plural_name: String,
    pub unidentified_name: String,
    pub unidentified_plural: String,
    /// Verified `rec[195]` / `rec[196]` group size hints.
    pub group_min: u8,
    pub group_max: u8,
    /// Verified `rec[212]` monster speed/initiative attribute.
    pub speed: u8,
    /// Verified `rec[214..216]` base HP.
    pub hp: u16,
    /// Verified `rec[216]` / `rec[217]` normalized primary damage/dice range.
    pub min_damage: u8,
    pub max_damage: u8,
    /// Verified `rec[218..220]` base stamina.
    pub stamina: u16,
    /// Verified `rec[220]` base Armor Class.
    pub armor_class: u8,
    /// Verified `rec[221]` monster level.
    pub level: u8,
    /// Verified `rec[228]` primary attack rating.
    pub attack_rating: u8,
    /// Verified `rec[229]` attacks/swings per round.
    pub swings: u8,
    /// Verified `rec[385..389]` XP reward (`u32`).
    pub xp_value: u32,
    /// `.MLS` animation manifest stem under `Data/Monsters/` (e.g. `slime_green`).
    pub model_stem: String,
}

#[derive(Debug, Clone)]
pub struct MonstersDb {
    pub monsters: Vec<MonsterRecord>,
}

impl MonstersDb {
    pub fn parse(data: &[u8]) -> Result<Self, MonstersDbError> {
        if data.len() < 4 {
            return Err(MonstersDbError::TooShort(data.len()));
        }
        let count = u32::from_le_bytes(data[0..4].try_into().unwrap());
        let expected = 4 + (count as usize) * MONSTER_RECORD_SIZE;
        if data.len() < expected {
            return Err(MonstersDbError::SizeMismatch {
                count,
                expected,
                actual: data.len(),
            });
        }

        let mut monsters = Vec::with_capacity(count as usize);
        for i in 0..(count as usize) {
            let rec = &data[4 + i * MONSTER_RECORD_SIZE..4 + (i + 1) * MONSTER_RECORD_SIZE];
            let raw_name = read_utf16le_z(&rec[0..48]);
            let name = strip_editor_tag(&raw_name);
            let plural_name = strip_editor_tag(&read_utf16le_z(&rec[48..96]));
            let unidentified_name = read_utf16le_z(&rec[96..144]);
            let unidentified_plural = read_utf16le_z(&rec[144..192]);
            let group_min = rec[195].max(1);
            let group_max = rec[196].max(1);
            let speed = rec[212];
            let hp = u16::from_le_bytes([rec[214], rec[215]]);
            let d_a = rec[216];
            let d_b = rec[217];
            let min_damage = d_a.min(d_b).max(1);
            let max_damage = d_a.max(d_b).max(min_damage);
            let stamina = u16::from_le_bytes([rec[218], rec[219]]);
            let armor_class = rec[220];
            let level = rec[221].max(1);
            let attack_rating = rec[228];
            let swings = rec[229].clamp(1, 4);
            let xp_value = u32::from_le_bytes([rec[385], rec[386], rec[387], rec[388]]);
            let model_stem = read_ascii_z(&rec[393..441]);

            monsters.push(MonsterRecord {
                id: i as u32,
                raw_name,
                name,
                plural_name,
                unidentified_name,
                unidentified_plural,
                group_min,
                group_max,
                speed,
                hp,
                min_damage,
                max_damage,
                stamina,
                armor_class,
                level,
                attack_rating,
                swings,
                xp_value,
                model_stem,
            });
        }

        Ok(Self { monsters })
    }

    /// Finds a `MONSTERS.DBS` record matching a `.MON`/`.MLS` filename or model stem.
    /// Prefers lower-level (base) variants when multiple tiers share a model stem.
    pub fn find_by_model_stem(&self, mon_key: &str) -> Option<&MonsterRecord> {
        let stem_raw = mon_key
            .rsplit('/')
            .next()
            .unwrap_or(mon_key)
            .trim_end_matches(".MON")
            .trim_end_matches(".mon")
            .trim_end_matches(".MLS")
            .trim_end_matches(".mls")
            .to_ascii_lowercase();
        // Strip common animation suffixes (`_idle`, `_walk`, `_walk1`, `_run`, etc.)
        let mut clean = stem_raw.as_str();
        for suf in [
            "_idle", "_walk1", "_walk", "_run", "_attack", "_die", "_stand", "_sit",
        ] {
            if let Some(stripped) = clean.strip_suffix(suf) {
                clean = stripped;
                break;
            }
        }
        // Exact model_stem match first (prefer lowest level non-empty name)
        let exact = self
            .monsters
            .iter()
            .filter(|m| !m.name.is_empty() && m.model_stem.eq_ignore_ascii_case(clean))
            .min_by_key(|m| (m.level, m.hp));
        if exact.is_some() {
            return exact;
        }
        // Partial prefix match fallback (e.g. `spider_small` -> `spider`)
        let prefix = clean.split('_').next().unwrap_or(clean);
        if prefix.len() >= 4 {
            return self
                .monsters
                .iter()
                .filter(|m| {
                    !m.name.is_empty()
                        && (m.model_stem.to_ascii_lowercase().starts_with(prefix)
                            || m.name.to_ascii_lowercase().contains(prefix))
                })
                .min_by_key(|m| (m.level, m.hp));
        }
        None
    }
}

fn strip_editor_tag(s: &str) -> String {
    match s.find('#') {
        Some(idx) => s[..idx].trim().to_string(),
        None => s.trim().to_string(),
    }
}
