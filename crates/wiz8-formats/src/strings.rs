use thiserror::Error;

#[derive(Debug, Error)]
pub enum StringDataError {
    #[error("StringData.DAT truncated at offset {0}")]
    Truncated(usize),
}

/// Decodes Wizardry 8's `Data/Strings/StringData.DAT` localized string table.
/// Matches `FUN_00518360` and `FUN_005300e0`: each UTF-16LE word `w` is decrypted as
/// `(!w).wrapping_add(0x9697)` (equivalently `0x9696u16.wrapping_sub(w)`).
#[derive(Debug, Clone)]
pub struct StringTable {
    pub strings: Vec<String>,
}

impl StringTable {
    pub fn parse(data: &[u8]) -> Result<Self, StringDataError> {
        if data.len() < 4 {
            return Err(StringDataError::Truncated(0));
        }
        let count = u32::from_le_bytes(data[0..4].try_into().unwrap()) as usize;
        let mut pos = 4usize;
        let mut strings = Vec::with_capacity(count);
        for _ in 0..count {
            if pos + 4 > data.len() {
                return Err(StringDataError::Truncated(pos));
            }
            let byte_len = u32::from_le_bytes(data[pos..pos + 4].try_into().unwrap()) as usize;
            pos += 4;
            if pos + byte_len > data.len() {
                return Err(StringDataError::Truncated(pos));
            }
            let mut units = Vec::with_capacity(byte_len / 2);
            for chunk in data[pos..pos + byte_len].chunks_exact(2) {
                let raw = u16::from_le_bytes([chunk[0], chunk[1]]);
                let decoded = 0x9696u16.wrapping_sub(raw);
                if decoded == 0 {
                    break;
                }
                units.push(decoded);
            }
            pos += byte_len;
            strings.push(String::from_utf16_lossy(&units));
        }
        Ok(Self { strings })
    }

    pub fn get(&self, index: usize) -> Option<&str> {
        self.strings.get(index).map(|s| s.as_str())
    }
}
