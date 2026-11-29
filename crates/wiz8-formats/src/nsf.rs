//! Parser for Wizardry 8 NPC dialogue scripts (`Data/NPC SCRIPTS/*.NSF`).
//!
//! Verified against all 165 `.NSF` files in `DATA.SLF` (`NPC_BURZ.NSF`, `NPC_MYLES.NSF`,
//! `NPC_HELI.NSF`, `NPC_ANTONE.NSF`, `NPC_ALETHEIDES.NSF`, etc.):
//! - Header starts with sentinel `0xFFFFFFFF` followed by `node_count: u32`.
//! - Dialogue replies are encoded as `[0x01, char_len: u16, utf16le_chars[char_len]]`.
//! - Topic keywords (e.g. `ARNIKA`, `BAYJIN`, `TRYNTON`, `RAPAX CASTLE`) are length-prefixed
//!   ASCII strings (`[len: u16, ascii_bytes[len]]`) serialized immediately after the reply body
//!   and any inline highlighted link words belonging to that topic.

use thiserror::Error;

#[derive(Debug, Error)]
pub enum NsfError {
    #[error("NSF script too short: {0} bytes")]
    TooShort(usize),
    #[error("NSF invalid magic (expected 0xFFFFFFFF): 0x{0:08X}")]
    InvalidMagic(u32),
}

#[derive(Debug, Clone)]
pub struct NsfTopic {
    pub keyword: String,
    pub reply: String,
}

#[derive(Debug, Clone)]
pub struct NsfScript {
    pub npc_key: String,
    pub node_count: u32,
    pub greetings: Vec<String>,
    pub topics: Vec<NsfTopic>,
    pub total_dialogue_lines: usize,
}

impl NsfScript {
    pub fn parse(npc_key: impl Into<String>, data: &[u8]) -> Result<Self, NsfError> {
        if data.len() < 8 {
            return Err(NsfError::TooShort(data.len()));
        }
        let magic = u32::from_le_bytes(data[0..4].try_into().unwrap());
        if magic != 0xFFFF_FFFF {
            return Err(NsfError::InvalidMagic(magic));
        }
        let node_count = u32::from_le_bytes(data[4..8].try_into().unwrap());

        // Pass 1: extract all length-prefixed UTF-16LE dialogue lines (`0x01 + u16 len + UTF-16LE`).
        let mut lines: Vec<(usize, usize, String)> = Vec::new();
        let mut i = 8usize;
        while i + 5 < data.len() {
            if data[i] == 0x01 {
                let len = u16::from_le_bytes([data[i + 1], data[i + 2]]) as usize;
                let byte_len = len * 2;
                if (3..=512).contains(&len) && i + 3 + byte_len <= data.len() {
                    let mut ok = true;
                    let mut s = String::with_capacity(len);
                    for k in 0..len {
                        let ch = u16::from_le_bytes([
                            data[i + 3 + k * 2],
                            data[i + 3 + k * 2 + 1],
                        ]);
                        if ch == 10 || ch == 13 || (32..=126).contains(&ch) {
                            s.push(ch as u8 as char);
                        } else {
                            ok = false;
                            break;
                        }
                    }
                    if ok && s.chars().filter(|c| c.is_ascii_alphabetic()).count() >= 2 {
                        let end = i + 3 + byte_len;
                        lines.push((i, end, s.trim().to_string()));
                        i = end;
                        continue;
                    }
                }
            }
            i += 1;
        }

        // Pass 2: scan length-prefixed uppercase ASCII topic keywords (`u16 len + ASCII`)
        // followed by node marker `0x01` (or alias chain), and pair each with its immediately
        // preceding dialogue line (verified against NPC_BURZ / NPC_MYLES / NPC_HELI / NPC_ANTONE).
        let mut topics: Vec<NsfTopic> = Vec::new();
        let mut seen_kw = std::collections::HashSet::new();
        let mut idx = 8usize;
        while idx + 6 < data.len() {
            let len = u16::from_le_bytes([data[idx], data[idx + 1]]) as usize;
            if (3..=28).contains(&len) && idx + 2 + len < data.len() {
                let slice = &data[idx + 2..idx + 2 + len];
                let after = data[idx + 2 + len];
                let all_upper_topic = slice
                    .iter()
                    .all(|&b| b.is_ascii_uppercase() || b == b' ' || b == b'\'' || b == b'-');
                let has_letters = slice.iter().filter(|b| b.is_ascii_uppercase()).count() >= 3;
                if all_upper_topic
                    && has_letters
                    && slice[0].is_ascii_uppercase()
                    && (after == 0x01 || after == 0x00)
                {
                    if let Ok(kw) = std::str::from_utf8(slice) {
                        let kw_clean = kw.trim().to_string();
                        if !kw_clean.starts_with("NPC_") && !seen_kw.contains(&kw_clean) {
                            // Find the most recent dialogue line ending within 160 bytes before this keyword.
                            if let Some((_, _, reply)) = lines
                                .iter()
                                .rev()
                                .find(|(_, end, _)| *end <= idx && idx - *end <= 160)
                            {
                                if !is_placeholder_reply(reply) {
                                    seen_kw.insert(kw_clean.clone());
                                    topics.push(NsfTopic {
                                        keyword: kw_clean,
                                        reply: reply.clone(),
                                    });
                                }
                            }
                        }
                    }
                    idx += 2 + len;
                    continue;
                }
            }
            idx += 1;
        }

        // Greetings: first few real non-placeholder dialogue lines near the start of the script.
        let greetings: Vec<String> = lines
            .iter()
            .map(|(_, _, t)| t)
            .filter(|t| !is_placeholder_reply(t) && t.len() >= 8)
            .take(5)
            .cloned()
            .collect();

        Ok(Self {
            npc_key: npc_key.into(),
            node_count,
            greetings,
            topics,
            total_dialogue_lines: lines.len(),
        })
    }
}

fn is_placeholder_reply(s: &str) -> bool {
    matches!(
        s.trim().to_ascii_uppercase().as_str(),
        "EMPTY" | "UNKNOWN" | "CLASSIFIED" | "NONE"
    )
}
