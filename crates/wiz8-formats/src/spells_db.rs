//! Parser for Wizardry 8 `Data/Databases/SPELLTABLES.DBS`.
//!
//! Verified against `Wiz8.exe` (`FUN_004acc10`, evidence `ev_25834c91...`):
//! - Header: `count: u32` (150), `version: u32` (1).
//! - Body: `count` fixed records of 704 bytes (`0x101` skipped editor prefix + `0x1bf` runtime struct).

use crate::items_db::{read_ascii_z, read_utf16le_z};
use thiserror::Error;

pub const SPELL_RECORD_SIZE: usize = 704; // 0x101 + 0x1bf

#[derive(Debug, Error)]
pub enum SpellsDbError {
    #[error("SPELLTABLES.DBS too short: {0} bytes")]
    TooShort(usize),
    #[error("SPELLTABLES.DBS size mismatch: expected {expected} bytes for {count} spells, got {actual}")]
    SizeMismatch {
        count: u32,
        expected: usize,
        actual: usize,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpellRealm {
    Fire,
    Water,
    Air,
    Earth,
    Mental,
    Divine,
    Unknown(u32),
}

impl SpellRealm {
    pub fn from_id(id: u32) -> Self {
        match id {
            0 => Self::Fire,
            1 => Self::Water,
            2 => Self::Air,
            3 => Self::Earth,
            4 => Self::Mental,
            5 => Self::Divine,
            other => Self::Unknown(other),
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Fire => "Fire",
            Self::Water => "Water",
            Self::Air => "Air",
            Self::Earth => "Earth",
            Self::Mental => "Mental",
            Self::Divine => "Divine",
            Self::Unknown(_) => "Other",
        }
    }
}

#[derive(Debug, Clone)]
pub struct SpellRecord {
    pub id: u32,
    pub name: String,
    pub sp_cost: u8,
    pub level: u8,
    pub realm: SpellRealm,
    pub target_mode: u32,
    pub vfx_tag: String,
}

impl SpellRecord {
    pub fn target_label(&self) -> &'static str {
        match self.target_mode {
            0 => "Self/Party",
            1 => "Ally",
            2 => "Single/Cone",
            3 => "Area",
            _ => "Special",
        }
    }
}

#[derive(Debug, Clone)]
pub struct SpellsDb {
    pub version: u32,
    pub spells: Vec<SpellRecord>,
}

impl SpellsDb {
    pub fn parse(data: &[u8]) -> Result<Self, SpellsDbError> {
        if data.len() < 8 {
            return Err(SpellsDbError::TooShort(data.len()));
        }
        let count = u32::from_le_bytes(data[0..4].try_into().unwrap());
        let version = u32::from_le_bytes(data[4..8].try_into().unwrap());
        let expected = 8 + (count as usize) * SPELL_RECORD_SIZE;
        if data.len() < expected {
            return Err(SpellsDbError::SizeMismatch {
                count,
                expected,
                actual: data.len(),
            });
        }

        let mut spells = Vec::with_capacity(count as usize);
        for i in 0..(count as usize) {
            let rec = &data[8 + i * SPELL_RECORD_SIZE..8 + (i + 1) * SPELL_RECORD_SIZE];
            let utf16_name = read_utf16le_z(&rec[412..476]);
            let name = if utf16_name.is_empty() {
                read_ascii_z(&rec[257..289])
            } else {
                utf16_name
            };
            let sp_cost = rec[330];
            let level = rec[343];
            let target_mode = u32::from_le_bytes(rec[560..564].try_into().unwrap());
            let realm = SpellRealm::from_id(u32::from_le_bytes(rec[564..568].try_into().unwrap()));
            let vfx_tag = read_ascii_z(&rec[588..636]);

            spells.push(SpellRecord {
                id: i as u32,
                name,
                sp_cost,
                level,
                realm,
                target_mode,
                vfx_tag,
            });
        }

        Ok(Self { version, spells })
    }
}
