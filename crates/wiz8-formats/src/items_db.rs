//! Parser for Wizardry 8 `Data/Databases/ITEMS.DBS`.
//!
//! Verified against `Wiz8.exe` (`FUN_0054a400`, evidence `ev_edd1a765...`):
//! - Header: `count: u32` (819 in GOG v1.2.4 with `PATCH.001`).
//! - Body: `count` fixed records of `0x10d` (269) bytes each.

use thiserror::Error;

pub const ITEM_RECORD_SIZE: usize = 0x10d; // 269 bytes

#[derive(Debug, Error)]
pub enum ItemsDbError {
    #[error("ITEMS.DBS too short: {0} bytes")]
    TooShort(usize),
    #[error("ITEMS.DBS size mismatch: expected {expected} bytes for {count} items, got {actual}")]
    SizeMismatch {
        count: u32,
        expected: usize,
        actual: usize,
    },
}

#[derive(Debug, Clone)]
pub struct ItemRecord {
    pub id: u32,
    pub name: String,
    pub graphic_id: u16,
    pub category: u8,
    pub subcategory: u8,
    /// Verified `rec[71]`: `0` = Short/Melee, `1` = Extended, `2` = Thrown/Med, `3` = Long Range.
    pub range: u8,
    /// Verified `rec[72]` (`i8`): weapon initiative modifier (`+4` Dagger, `-4` Halberd).
    pub initiative: i8,
    /// Verified `rec[73]` (`i8`): weapon to-hit modifier.
    pub to_hit: i8,
    pub min_damage: u8,
    pub max_damage: u8,
    pub bonus_or_init: i8,
    /// Verified `rec[98]` (`i8`): Armor Class modifier (can be negative on cursed gear).
    pub armor_class: i8,
    pub class_mask: u16,
    pub race_mask: u16,
    pub price: u32,
    /// Weight in tenths of a pound (e.g. 50 = 5.0 lb).
    pub weight_tenths: u16,
}

impl ItemRecord {
    pub fn weight_lbs(&self) -> f32 {
        self.weight_tenths as f32 / 10.0
    }

    pub fn range_label(&self) -> &'static str {
        match self.range {
            0 => "Short",
            1 => "Extended",
            2 => "Thrown",
            _ => "Long",
        }
    }

    pub fn category_label(&self) -> &'static str {
        match self.category {
            0 => "Melee",
            1 => "Extended",
            2 => "Thrown",
            3 => "Ranged",
            4 => "Ammo",
            5 => "Shield",
            6 => "Armor (U)",
            7 => "Armor (L)",
            8 => "Helm",
            9 => "Gloves",
            10 => "Boots",
            11 => "Ring/Amul",
            12 => "Cloak",
            13 => "Instrument",
            14 => "Gadget",
            15 => "Bomb/Stix",
            16 => "Potion",
            17 => "Misc",
            18 => "Powder",
            19 => "Spellbook",
            20 => "Scroll",
            21 => "Quest/Misc",
            22 => "Other",
            23 => "Key",
            _ => "Other",
        }
    }
}

#[derive(Debug, Clone)]
pub struct ItemsDb {
    pub items: Vec<ItemRecord>,
}

impl ItemsDb {
    pub fn parse(data: &[u8]) -> Result<Self, ItemsDbError> {
        if data.len() < 4 {
            return Err(ItemsDbError::TooShort(data.len()));
        }
        let count = u32::from_le_bytes(data[0..4].try_into().unwrap());
        let expected = 4 + (count as usize) * ITEM_RECORD_SIZE;
        if data.len() < expected {
            return Err(ItemsDbError::SizeMismatch {
                count,
                expected,
                actual: data.len(),
            });
        }

        let mut items = Vec::with_capacity(count as usize);
        for i in 0..(count as usize) {
            let rec = &data[4 + i * ITEM_RECORD_SIZE..4 + (i + 1) * ITEM_RECORD_SIZE];
            let name = read_utf16le_z(&rec[0..60]);
            let graphic_id = u16::from_le_bytes([rec[60], rec[61]]);
            let category = rec[62];
            let subcategory = rec[63];
            let range = rec[71];
            let initiative = rec[72] as i8;
            let to_hit = rec[73] as i8;
            let min_damage = rec[76];
            let max_damage = rec[77];
            let bonus_or_init = rec[78] as i8;
            let armor_class = rec[98] as i8;
            let class_mask = u16::from_le_bytes([rec[118], rec[119]]);
            let race_mask = u16::from_le_bytes([rec[120], rec[121]]);
            let price = u32::from_le_bytes(rec[134..138].try_into().unwrap());
            let weight_tenths = u16::from_le_bytes([rec[138], rec[139]]);

            items.push(ItemRecord {
                id: i as u32,
                name,
                graphic_id,
                category,
                subcategory,
                range,
                initiative,
                to_hit,
                min_damage,
                max_damage,
                bonus_or_init,
                armor_class,
                class_mask,
                race_mask,
                price,
                weight_tenths,
            });
        }

        Ok(Self { items })
    }

    pub fn get(&self, id: usize) -> Option<&ItemRecord> {
        self.items.get(id)
    }
}

pub(crate) fn read_utf16le_z(bytes: &[u8]) -> String {
    let mut units = Vec::with_capacity(bytes.len() / 2);
    for chunk in bytes.chunks_exact(2) {
        let u = u16::from_le_bytes([chunk[0], chunk[1]]);
        if u == 0 {
            break;
        }
        units.push(u);
    }
    String::from_utf16_lossy(&units)
}

pub(crate) fn read_ascii_z(bytes: &[u8]) -> String {
    let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    String::from_utf8_lossy(&bytes[..end]).into_owned()
}
