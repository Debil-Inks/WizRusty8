use thiserror::Error;

pub const LEVEL_RECORD_SIZE: usize = 216;

#[derive(Debug, Error)]
pub enum LevelsDbError {
    #[error("LEVELS.DBS truncated or invalid size ({0} bytes)")]
    InvalidSize(usize),
}

#[derive(Debug, Clone)]
pub struct LevelDbEntry {
    pub index: usize,
    pub display_name: String,
    pub raw: [u8; LEVEL_RECORD_SIZE],
}

#[derive(Debug, Clone)]
pub struct LevelsDb {
    pub entries: Vec<LevelDbEntry>,
}

impl LevelsDb {
    pub fn parse(data: &[u8]) -> Result<Self, LevelsDbError> {
        if data.len() < 4 {
            return Err(LevelsDbError::InvalidSize(data.len()));
        }
        let count = u32::from_le_bytes(data[0..4].try_into().unwrap()) as usize;
        let expected = 4 + count * LEVEL_RECORD_SIZE;
        if data.len() < expected {
            return Err(LevelsDbError::InvalidSize(data.len()));
        }
        let mut entries = Vec::with_capacity(count);
        for i in 0..count {
            let off = 4 + i * LEVEL_RECORD_SIZE;
            let slice = &data[off..off + LEVEL_RECORD_SIZE];
            let mut raw = [0u8; LEVEL_RECORD_SIZE];
            raw.copy_from_slice(slice);

            // First 64 bytes (32 UTF-16LE code units) store the display name.
            let mut units = Vec::with_capacity(32);
            for chunk in slice[0..64].chunks_exact(2) {
                let w = u16::from_le_bytes([chunk[0], chunk[1]]);
                if w == 0 {
                    break;
                }
                units.push(w);
            }
            let display_name = String::from_utf16_lossy(&units);
            entries.push(LevelDbEntry {
                index: i,
                display_name,
                raw,
            });
        }
        Ok(Self { entries })
    }
}
