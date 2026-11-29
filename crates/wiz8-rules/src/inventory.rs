//! Inventory & 7-slot equipment system backed by verified `ITEMS.DBS` records.

use crate::formation::WeaponRange;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EquipmentSlot {
    Weapon,
    Offhand,
    Head,
    Torso,
    Legs,
    HandsFeet,
    Accessory,
}

impl EquipmentSlot {
    pub const ALL: [EquipmentSlot; 7] = [
        EquipmentSlot::Weapon,
        EquipmentSlot::Offhand,
        EquipmentSlot::Head,
        EquipmentSlot::Torso,
        EquipmentSlot::Legs,
        EquipmentSlot::HandsFeet,
        EquipmentSlot::Accessory,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Weapon => "Weapon",
            Self::Offhand => "Shield/Off",
            Self::Head => "Head/Helm",
            Self::Torso => "Torso",
            Self::Legs => "Legs",
            Self::HandsFeet => "Hands/Feet",
            Self::Accessory => "Cloak/Ring",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InventoryItem {
    pub item_id: u32,
    pub name: String,
    /// Verified `ITEMS.DBS` category (`0`=Melee, `1`=Extended, `2`=Thrown, `3`=Ranged,
    /// `5`=Shield, `6`=Upper Armor, `7`=Lower Armor, `8`=Helm, `9`=Gloves, `10`=Boots,
    /// `11`=Ring/Amulet, `12`=Cloak, `16`=Potion).
    pub category: u8,
    /// Verified `ITEMS.DBS` `rec[71]` (`0`=Short, `1`=Extended, `2`=Thrown, `3`=Long).
    pub range: u8,
    /// Verified `ITEMS.DBS` `rec[72]` initiative modifier.
    pub initiative: i8,
    /// Verified `ITEMS.DBS` `rec[73]` to-hit modifier.
    pub to_hit: i8,
    pub min_damage: u8,
    pub max_damage: u8,
    pub armor_class: i8,
    pub price: u32,
    pub weight_tenths: u16,
}

impl InventoryItem {
    pub fn weapon_range(&self) -> WeaponRange {
        if self.range > 0 {
            WeaponRange::from_u8(self.range)
        } else {
            match self.category {
                1 => WeaponRange::Extended,
                2 => WeaponRange::Thrown,
                3 => WeaponRange::Long,
                _ => WeaponRange::Short,
            }
        }
    }

    pub fn target_slot(&self) -> Option<EquipmentSlot> {
        match self.category {
            0..=3 => Some(EquipmentSlot::Weapon),
            5 => Some(EquipmentSlot::Offhand),
            6 => Some(EquipmentSlot::Torso),
            7 => Some(EquipmentSlot::Legs),
            8 => Some(EquipmentSlot::Head),
            9..=10 => Some(EquipmentSlot::HandsFeet),
            11..=12 => Some(EquipmentSlot::Accessory),
            _ => None,
        }
    }

    pub fn is_key(&self) -> bool {
        self.category == 23 || self.name.to_ascii_lowercase().contains("key")
    }

    pub fn is_consumable_heal(&self) -> bool {
        let lower = self.name.to_ascii_lowercase();
        (self.category == 16 && (lower.contains("heal") || lower.contains("cure") || lower.contains("restor") || lower.contains("potion")))
            || lower.contains("heal potion")
            || lower.contains("potion of light heal")
    }

    pub fn effective_damage(&self) -> (u8, u8) {
        if self.max_damage > 0 {
            (self.min_damage.max(1), self.max_damage.max(self.min_damage))
        } else if self.category == 3 {
            // Ranged launchers (bows/crossbows/slings) draw damage from arrows/bolts in ITEMS.DBS;
            // provide authentic quiver baseline scaled slightly by price tier.
            let tier = ((self.price / 400).min(6)) as u8;
            (3 + tier / 2, 8 + tier)
        } else {
            (0, 0)
        }
    }

    pub fn stat_summary(&self) -> String {
        let (lo, hi) = self.effective_damage();
        if hi > 0 {
            let rng = self.weapon_range().tag();
            if self.to_hit != 0 {
                format!("{rng} {lo}-{hi} ({:+}Hit)", self.to_hit)
            } else {
                format!("{rng} {lo}-{hi}")
            }
        } else if self.armor_class != 0 {
            format!("AC {:+}", self.armor_class)
        } else if self.is_key() {
            "KEY".to_string()
        } else if self.is_consumable_heal() {
            "HEAL +30 HP".to_string()
        } else {
            format!("{}g", self.price)
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Equipment {
    pub weapon: Option<InventoryItem>,
    pub offhand: Option<InventoryItem>,
    pub head: Option<InventoryItem>,
    pub torso: Option<InventoryItem>,
    pub legs: Option<InventoryItem>,
    pub hands_feet: Option<InventoryItem>,
    pub accessory: Option<InventoryItem>,
}

impl Equipment {
    pub fn get(&self, slot: EquipmentSlot) -> Option<&InventoryItem> {
        match slot {
            EquipmentSlot::Weapon => self.weapon.as_ref(),
            EquipmentSlot::Offhand => self.offhand.as_ref(),
            EquipmentSlot::Head => self.head.as_ref(),
            EquipmentSlot::Torso => self.torso.as_ref(),
            EquipmentSlot::Legs => self.legs.as_ref(),
            EquipmentSlot::HandsFeet => self.hands_feet.as_ref(),
            EquipmentSlot::Accessory => self.accessory.as_ref(),
        }
    }

    pub fn set(&mut self, slot: EquipmentSlot, item: Option<InventoryItem>) -> Option<InventoryItem> {
        match slot {
            EquipmentSlot::Weapon => std::mem::replace(&mut self.weapon, item),
            EquipmentSlot::Offhand => std::mem::replace(&mut self.offhand, item),
            EquipmentSlot::Head => std::mem::replace(&mut self.head, item),
            EquipmentSlot::Torso => std::mem::replace(&mut self.torso, item),
            EquipmentSlot::Legs => std::mem::replace(&mut self.legs, item),
            EquipmentSlot::HandsFeet => std::mem::replace(&mut self.hands_feet, item),
            EquipmentSlot::Accessory => std::mem::replace(&mut self.accessory, item),
        }
    }

    pub fn weapon_damage(&self) -> (u8, u8) {
        match &self.weapon {
            Some(w) => {
                let (lo, hi) = w.effective_damage();
                if hi > 0 {
                    (lo, hi)
                } else {
                    (2, 5)
                }
            }
            None => (2, 5), // unarmed fallback
        }
    }

    pub fn weapon_range(&self) -> WeaponRange {
        self.weapon
            .as_ref()
            .map(|w| w.weapon_range())
            .unwrap_or(WeaponRange::Short)
    }

    pub fn weapon_to_hit(&self) -> i32 {
        self.weapon.as_ref().map(|w| w.to_hit as i32).unwrap_or(0)
    }

    pub fn weapon_initiative(&self) -> i32 {
        self.weapon.as_ref().map(|w| w.initiative as i32).unwrap_or(0)
    }

    pub fn armor_bonus(&self) -> i32 {
        EquipmentSlot::ALL
            .iter()
            .filter_map(|&s| self.get(s))
            .map(|it| it.armor_class as i32)
            .sum()
    }
}
