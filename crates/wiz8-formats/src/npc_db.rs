//! Parser for Wizardry 8 `Data/Databases/NPC.DBS`.
//!
//! Verified byte-exact to EOF (`118,674 / 118,674` bytes) against `Wiz8.exe`
//! (`FUN_0054aac0`, evidence `ev_8640a1d9...`):
//! - Header: `count: u32` (146).
//! - Per record:
//!   - Fixed `0x309` (777) bytes (`version: u16` at `0..2`, UTF-16LE name at `4..68`, `flag_9d` at `0x9d`).
//!   - If `flag_9d == 0 && version > 1`: `shop_count: u32`, followed by `shop_count` 6-byte shop entries.

use crate::items_db::read_utf16le_z;
use thiserror::Error;

pub const NPC_FIXED_SIZE: usize = 0x309; // 777 bytes

#[derive(Debug, Error)]
pub enum NpcDbError {
    #[error("NPC.DBS truncated at offset {offset} (need {need} more bytes, len={len})")]
    Truncated {
        offset: usize,
        need: usize,
        len: usize,
    },
}

#[derive(Debug, Clone, Copy)]
pub struct NpcShopItem {
    pub item_id: u16,
    pub raw_meta: [u8; 4],
}

impl NpcShopItem {
    /// Stock quantity stored in byte 4 of the 6-byte shop record.
    pub fn quantity(&self) -> u8 {
        self.raw_meta[2].max(1)
    }

    /// True if the merchant restocks / carries stackable unlimited supply (byte 5 != 0).
    pub fn is_unlimited(&self) -> bool {
        self.raw_meta[3] != 0
    }
}

#[derive(Debug, Clone)]
pub struct NpcRecord {
    pub id: u32,
    pub version: u16,
    pub name: String,
    pub flag_9d: u8,
    pub shop_items: Vec<NpcShopItem>,
}

#[derive(Debug, Clone)]
pub struct NpcDb {
    pub npcs: Vec<NpcRecord>,
    pub bytes_consumed: usize,
}

impl NpcDb {
    pub fn parse(data: &[u8]) -> Result<Self, NpcDbError> {
        if data.len() < 4 {
            return Err(NpcDbError::Truncated {
                offset: 0,
                need: 4,
                len: data.len(),
            });
        }
        let count = u32::from_le_bytes(data[0..4].try_into().unwrap()) as usize;
        let mut off = 4usize;
        let mut npcs = Vec::with_capacity(count);

        for i in 0..count {
            if off + NPC_FIXED_SIZE > data.len() {
                return Err(NpcDbError::Truncated {
                    offset: off,
                    need: NPC_FIXED_SIZE,
                    len: data.len(),
                });
            }
            let rec = &data[off..off + NPC_FIXED_SIZE];
            off += NPC_FIXED_SIZE;

            let version = u16::from_le_bytes([rec[0], rec[1]]);
            let name = read_utf16le_z(&rec[4..68]);
            let flag_9d = rec[0x9d];

            let mut shop_items = Vec::new();
            if flag_9d == 0 && version > 1 {
                if off + 4 > data.len() {
                    return Err(NpcDbError::Truncated {
                        offset: off,
                        need: 4,
                        len: data.len(),
                    });
                }
                let shop_count = u32::from_le_bytes(data[off..off + 4].try_into().unwrap()) as usize;
                off += 4;
                let need = shop_count * 6;
                if off + need > data.len() {
                    return Err(NpcDbError::Truncated {
                        offset: off,
                        need,
                        len: data.len(),
                    });
                }
                shop_items.reserve(shop_count);
                for _ in 0..shop_count {
                    let entry = &data[off..off + 6];
                    off += 6;
                    shop_items.push(NpcShopItem {
                        item_id: u16::from_le_bytes([entry[0], entry[1]]),
                        raw_meta: [entry[2], entry[3], entry[4], entry[5]],
                    });
                }
            }

            npcs.push(NpcRecord {
                id: i as u32,
                version,
                name,
                flag_9d,
                shop_items,
            });
        }

        Ok(Self {
            npcs,
            bytes_consumed: off,
        })
    }

    /// Returns all NPCs that have a non-empty shop inventory in `NPC.DBS` (13 merchants in GOG v1.2.4).
    pub fn merchants(&self) -> Vec<&NpcRecord> {
        self.npcs
            .iter()
            .filter(|n| !n.shop_items.is_empty() && !n.name.is_empty())
            .collect()
    }
}
