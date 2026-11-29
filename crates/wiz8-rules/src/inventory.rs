//! Inventory & equipment system backed by `ITEMS.DBS` records.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EquipmentSlot {
    Weapon,
    Offhand,
    Armor,
}

impl EquipmentSlot {
    pub fn label(self) -> &'static str {
        match self {
            Self::Weapon => "Weapon",
            Self::Offhand => "Shield/Off",
            Self::Armor => "Armor",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InventoryItem {
    pub item_id: u32,
    pub name: String,
    pub category: u8,
    pub min_damage: u8,
    pub max_damage: u8,
    pub armor_class: u8,
    pub price: u32,
    pub weight_tenths: u16,
}

impl InventoryItem {
    pub fn target_slot(&self) -> Option<EquipmentSlot> {
        match self.category {
            0..=3 => Some(EquipmentSlot::Weapon),
            5 => Some(EquipmentSlot::Offhand),
            6 => Some(EquipmentSlot::Armor),
            _ => None,
        }
    }

    pub fn is_consumable_heal(&self) -> bool {
        self.category == 10 || self.name.to_ascii_lowercase().contains("potion")
    }

    pub fn stat_summary(&self) -> String {
        if self.max_damage > 0 {
            format!("DMG {}-{}", self.min_damage, self.max_damage)
        } else if self.armor_class > 0 {
            format!("AC +{}", self.armor_class)
        } else if self.is_consumable_heal() {
            "HEAL +25 HP".to_string()
        } else {
            format!("{}g", self.price)
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Equipment {
    pub weapon: Option<InventoryItem>,
    pub offhand: Option<InventoryItem>,
    pub armor: Option<InventoryItem>,
}

impl Equipment {
    pub fn get(&self, slot: EquipmentSlot) -> Option<&InventoryItem> {
        match slot {
            EquipmentSlot::Weapon => self.weapon.as_ref(),
            EquipmentSlot::Offhand => self.offhand.as_ref(),
            EquipmentSlot::Armor => self.armor.as_ref(),
        }
    }

    pub fn set(&mut self, slot: EquipmentSlot, item: Option<InventoryItem>) -> Option<InventoryItem> {
        match slot {
            EquipmentSlot::Weapon => std::mem::replace(&mut self.weapon, item),
            EquipmentSlot::Offhand => std::mem::replace(&mut self.offhand, item),
            EquipmentSlot::Armor => std::mem::replace(&mut self.armor, item),
        }
    }

    pub fn weapon_damage(&self) -> (u8, u8) {
        match &self.weapon {
            Some(w) if w.max_damage > 0 => (w.min_damage.max(1), w.max_damage.max(w.min_damage)),
            _ => (2, 5), // unarmed fallback
        }
    }

    pub fn armor_bonus(&self) -> i32 {
        let a = self.armor.as_ref().map(|x| x.armor_class as i32).unwrap_or(0);
        let s = self
            .offhand
            .as_ref()
            .map(|x| x.armor_class as i32)
            .unwrap_or(0);
        a + s
    }
}
