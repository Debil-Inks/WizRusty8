//! Parser for Wizardry 8 `Data/Databases/FACT.DBS`.
//!
//! Verified against `Wiz8.exe` (`FUN_0054ad00`, evidence `ev_888a027b...`):
//! - Header: `count: u32` (807).
//! - Body: `count` fixed records of `0x1d8` (472) bytes each:
//!   - `0..4`: `fact_id: u32`
//!   - `4..`: null-terminated ASCII fact identifier (e.g. `FACT_NONE`).

use crate::items_db::read_ascii_z;
use thiserror::Error;

pub const FACT_RECORD_SIZE: usize = 0x1d8; // 472 bytes

#[derive(Debug, Error)]
pub enum FactDbError {
    #[error("FACT.DBS too short: {0} bytes")]
    TooShort(usize),
    #[error("FACT.DBS size mismatch: expected {expected} bytes for {count} facts, got {actual}")]
    SizeMismatch {
        count: u32,
        expected: usize,
        actual: usize,
    },
}

#[derive(Debug, Clone)]
pub struct FactRecord {
    pub id: u32,
    pub name: String,
}

#[derive(Debug, Clone)]
pub struct FactDb {
    pub facts: Vec<FactRecord>,
}

impl FactDb {
    pub fn parse(data: &[u8]) -> Result<Self, FactDbError> {
        if data.len() < 4 {
            return Err(FactDbError::TooShort(data.len()));
        }
        let count = u32::from_le_bytes(data[0..4].try_into().unwrap());
        let expected = 4 + (count as usize) * FACT_RECORD_SIZE;
        if data.len() < expected {
            return Err(FactDbError::SizeMismatch {
                count,
                expected,
                actual: data.len(),
            });
        }

        let mut facts = Vec::with_capacity(count as usize);
        for i in 0..(count as usize) {
            let rec = &data[4 + i * FACT_RECORD_SIZE..4 + (i + 1) * FACT_RECORD_SIZE];
            let id = u32::from_le_bytes(rec[0..4].try_into().unwrap());
            let name = read_ascii_z(&rec[4..68]);
            facts.push(FactRecord { id, name });
        }

        Ok(Self { facts })
    }
}
