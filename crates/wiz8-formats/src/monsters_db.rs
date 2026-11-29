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
    pub hp: u16,
    pub stamina: u16,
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
            let hp = u16::from_le_bytes([rec[214], rec[215]]);
            let stamina = u16::from_le_bytes([rec[218], rec[219]]);
            let model_stem = read_ascii_z(&rec[393..441]);

            monsters.push(MonsterRecord {
                id: i as u32,
                raw_name,
                name,
                plural_name,
                unidentified_name,
                unidentified_plural,
                hp,
                stamina,
                model_stem,
            });
        }

        Ok(Self { monsters })
    }
}

fn strip_editor_tag(s: &str) -> String {
    match s.find('#') {
        Some(idx) => s[..idx].trim().to_string(),
        None => s.trim().to_string(),
    }
}
