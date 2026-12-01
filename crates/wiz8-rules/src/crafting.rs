//! Milestone 23: Gadgeteer Engineering Blueprints & Alchemical Weapon Coating.

use crate::inventory::InventoryItem;
use crate::party::Party;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GadgetBlueprint {
    OmnigunMk2,
    JackInTheBox,
    HologramProjector,
    ForcefieldGenerator,
    LightningRod,
}

impl GadgetBlueprint {
    pub const ALL: [Self; 5] = [
        Self::OmnigunMk2,
        Self::JackInTheBox,
        Self::HologramProjector,
        Self::ForcefieldGenerator,
        Self::LightningRod,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::OmnigunMk2 => "Omnigun Mk.II",
            Self::JackInTheBox => "Jack-in-the-Box",
            Self::HologramProjector => "Hologram Projector",
            Self::ForcefieldGenerator => "Forcefield Generator",
            Self::LightningRod => "Lightning Rod",
        }
    }

    pub fn cost_gold(self) -> u32 {
        match self {
            Self::JackInTheBox => 120,
            Self::HologramProjector => 140,
            Self::OmnigunMk2 => 180,
            Self::LightningRod => 200,
            Self::ForcefieldGenerator => 220,
        }
    }

    pub fn summary(self) -> &'static str {
        match self {
            Self::OmnigunMk2 => "Long-range launcher (10-20 dmg, +3 Hit)",
            Self::JackInTheBox => "Gadget: Combat [F] AoE Fear/Sleep burst",
            Self::HologramProjector => "Gadget: Combat [F] Party AC & evasion",
            Self::ForcefieldGenerator => "Accessory: +5 AC energy barrier",
            Self::LightningRod => "Gadget: Combat [F] High-voltage shock",
        }
    }

    pub fn build_item(self) -> InventoryItem {
        match self {
            Self::OmnigunMk2 => InventoryItem {
                item_id: 9201,
                name: "Omnigun Mk.II".to_string(),
                category: 3,
                range: 3,
                initiative: 2,
                to_hit: 3,
                min_damage: 10,
                max_damage: 20,
                armor_class: 0,
                price: 520,
                weight_tenths: 45,
            },
            Self::JackInTheBox => InventoryItem {
                item_id: 9202,
                name: "Jack-in-the-Box".to_string(),
                category: 14,
                range: 2,
                initiative: 1,
                to_hit: 0,
                min_damage: 0,
                max_damage: 0,
                armor_class: 0,
                price: 340,
                weight_tenths: 20,
            },
            Self::HologramProjector => InventoryItem {
                item_id: 9203,
                name: "Hologram Projector".to_string(),
                category: 14,
                range: 2,
                initiative: 1,
                to_hit: 0,
                min_damage: 0,
                max_damage: 0,
                armor_class: 0,
                price: 380,
                weight_tenths: 20,
            },
            Self::ForcefieldGenerator => InventoryItem {
                item_id: 9204,
                name: "Forcefield Generator".to_string(),
                category: 11,
                range: 0,
                initiative: 0,
                to_hit: 0,
                min_damage: 0,
                max_damage: 0,
                armor_class: 5,
                price: 620,
                weight_tenths: 15,
            },
            Self::LightningRod => InventoryItem {
                item_id: 9205,
                name: "Lightning Rod".to_string(),
                category: 14,
                range: 3,
                initiative: 2,
                to_hit: 0,
                min_damage: 0,
                max_damage: 0,
                armor_class: 0,
                price: 540,
                weight_tenths: 25,
            },
        }
    }
}

/// Assembles a Gadgeteer Engineering Blueprint into the party backpack.
pub fn assemble_gadget(party: &mut Party, bp: GadgetBlueprint) -> Result<String, String> {
    let cost = bp.cost_gold();
    if party.gold < cost {
        return Err(format!("Need {cost}g in parts to assemble {}!", bp.name()));
    }
    party.gold -= cost;
    party.backpack.push(bp.build_item());
    if let Some(h) = party.members.iter_mut().find(|m| m.hp > 0) {
        h.award_xp(30);
    }
    Ok(format!("Assembled {} (-{cost}g, +30 XP)!", bp.name()))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WeaponCoat {
    Venom,
    Flame,
    Frost,
}

impl WeaponCoat {
    pub const ALL: [Self; 3] = [Self::Venom, Self::Flame, Self::Frost];

    pub fn name(self) -> &'static str {
        match self {
            Self::Venom => "Venom Coating",
            Self::Flame => "Flame Oil",
            Self::Frost => "Frost Rune",
        }
    }

    pub fn tag(self) -> &'static str {
        match self {
            Self::Venom => "[Venom]",
            Self::Flame => "[Flame]",
            Self::Frost => "[Frost]",
        }
    }

    pub fn cost_gold(self) -> u32 {
        match self {
            Self::Venom => 90,
            Self::Flame => 140,
            Self::Frost => 150,
        }
    }

    pub fn bonus_desc(self) -> &'static str {
        match self {
            Self::Venom => "+2 Dmg, +1 To-Hit (90g)",
            Self::Flame => "+3 Dmg, +2 To-Hit (140g)",
            Self::Frost => "+3 Dmg, +2 Init (150g)",
        }
    }
}

/// Permanently coats/enchants the selected hero's equipped weapon (once per weapon).
pub fn coat_equipped_weapon(
    party: &mut Party,
    hero_idx: usize,
    coat: WeaponCoat,
) -> Result<String, String> {
    let cost = coat.cost_gold();
    if party.gold < cost {
        return Err(format!("Need {cost}g for {}!", coat.name()));
    }
    let Some(hero) = party.members.get_mut(hero_idx) else {
        return Err("Invalid hero.".to_string());
    };
    let Some(wpn) = hero.equipment.weapon.as_mut() else {
        return Err(format!("{} has no weapon equipped!", hero.name));
    };
    if wpn.name.contains("[Venom]") || wpn.name.contains("[Flame]") || wpn.name.contains("[Frost]") {
        return Err(format!("{} is already coated/enchanted!", wpn.name));
    }
    party.gold -= cost;
    match coat {
        WeaponCoat::Venom => {
            wpn.min_damage = wpn.min_damage.saturating_add(2);
            wpn.max_damage = wpn.max_damage.saturating_add(2);
            wpn.to_hit = wpn.to_hit.saturating_add(1);
        }
        WeaponCoat::Flame => {
            wpn.min_damage = wpn.min_damage.saturating_add(3);
            wpn.max_damage = wpn.max_damage.saturating_add(3);
            wpn.to_hit = wpn.to_hit.saturating_add(2);
        }
        WeaponCoat::Frost => {
            wpn.min_damage = wpn.min_damage.saturating_add(3);
            wpn.max_damage = wpn.max_damage.saturating_add(3);
            wpn.initiative = wpn.initiative.saturating_add(2);
        }
    }
    wpn.name = format!("{} {}", wpn.name, coat.tag());
    let new_name = wpn.name.clone();
    let hname = hero.name.clone();
    Ok(format!("{hname}'s weapon upgraded to {new_name} (-{cost}g)!"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gadget_assembly_and_weapon_coating_work() {
        let mut party = Party::default_starter();
        party.gold = 500;
        let msg = assemble_gadget(&mut party, GadgetBlueprint::OmnigunMk2).expect("assemble");
        assert!(msg.contains("Omnigun Mk.II"));
        assert!(party.backpack.iter().any(|i| i.name == "Omnigun Mk.II"));

        let old_max = party.members[0].equipment.weapon.as_ref().unwrap().max_damage;
        let cmsg = coat_equipped_weapon(&mut party, 0, WeaponCoat::Flame).expect("coat");
        assert!(cmsg.contains("[Flame]"));
        assert_eq!(
            party.members[0].equipment.weapon.as_ref().unwrap().max_damage,
            old_max + 3
        );
        // Double-coating same weapon is rejected cleanly
        assert!(coat_equipped_weapon(&mut party, 0, WeaponCoat::Venom).is_err());
    }
}
