//! Alchemy Mixing Bench (`X` key) & Class Specialty item rules (Milestone 14).
//!
//! Combines real `ITEMS.DBS` potions (`cat=16`) & powders (`cat=18`) into stronger
//! healing elixirs, Magic Nectar (SP), elemental Bombs/Stix (`cat=15`), and
//! Resurrection Powder, practicing Wizardry/Alchemy skill on every mix!

use crate::inventory::InventoryItem;
use crate::party::Party;
use crate::skills::SkillKind;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AlchemyRecipe {
    ModerateHeal,
    HeavyHeal,
    MagicNectar,
    FireStix,
    IcicleStix,
    ResurrectionPowder,
}

impl AlchemyRecipe {
    pub const ALL: [AlchemyRecipe; 6] = [
        AlchemyRecipe::ModerateHeal,
        AlchemyRecipe::HeavyHeal,
        AlchemyRecipe::MagicNectar,
        AlchemyRecipe::FireStix,
        AlchemyRecipe::IcicleStix,
        AlchemyRecipe::ResurrectionPowder,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::ModerateHeal => "Potion of Mod. Heal",
            Self::HeavyHeal => "Potion of Hv. Heal",
            Self::MagicNectar => "Magic Nectar (+25 SP)",
            Self::FireStix => "Fire Stix (AoE Fire Bomb)",
            Self::IcicleStix => "Icicle Stix (AoE Frost)",
            Self::ResurrectionPowder => "Resurrection Powder",
        }
    }

    pub fn ingredients_hint(self) -> &'static str {
        match self {
            Self::ModerateHeal => "2x Light Heal Potion",
            Self::HeavyHeal => "2x Mod. Heal Potion",
            Self::MagicNectar => "Light Heal + Any Powder",
            Self::FireStix => "Any Potion + Any Powder",
            Self::IcicleStix => "2x Any Powder",
            Self::ResurrectionPowder => "Mod. Heal + Any Potion/Powder",
        }
    }

    pub fn output_category(self) -> u8 {
        match self {
            Self::ModerateHeal | Self::HeavyHeal | Self::MagicNectar => 16,
            Self::FireStix | Self::IcicleStix | Self::ResurrectionPowder => 15,
        }
    }

    pub fn output_item(self) -> InventoryItem {
        match self {
            Self::ModerateHeal => InventoryItem {
                item_id: 336,
                name: "Potion of Mod. Heal".to_string(),
                category: 16,
                range: 2,
                initiative: 0,
                to_hit: 0,
                min_damage: 0,
                max_damage: 0,
                armor_class: 0,
                price: 250,
                weight_tenths: 5,
            },
            Self::HeavyHeal => InventoryItem {
                item_id: 337,
                name: "Potion of Hv. Heal".to_string(),
                category: 16,
                range: 2,
                initiative: 0,
                to_hit: 0,
                min_damage: 0,
                max_damage: 0,
                armor_class: 0,
                price: 650,
                weight_tenths: 5,
            },
            Self::MagicNectar => InventoryItem {
                item_id: 264,
                name: "Magic Nectar".to_string(),
                category: 16,
                range: 2,
                initiative: 0,
                to_hit: 0,
                min_damage: 0,
                max_damage: 0,
                armor_class: 0,
                price: 500,
                weight_tenths: 5,
            },
            Self::FireStix => InventoryItem {
                item_id: 101,
                name: "Fire Stix".to_string(),
                category: 15,
                range: 2,
                initiative: 4,
                to_hit: 0,
                min_damage: 14,
                max_damage: 24,
                armor_class: 0,
                price: 200,
                weight_tenths: 4,
            },
            Self::IcicleStix => InventoryItem {
                item_id: 100,
                name: "Icicle Stix".to_string(),
                category: 15,
                range: 2,
                initiative: 4,
                to_hit: 0,
                min_damage: 12,
                max_damage: 20,
                armor_class: 0,
                price: 180,
                weight_tenths: 4,
            },
            Self::ResurrectionPowder => InventoryItem {
                item_id: 429,
                name: "Resurrection Powder".to_string(),
                category: 15,
                range: 2,
                initiative: 0,
                to_hit: 0,
                min_damage: 0,
                max_damage: 0,
                armor_class: 0,
                price: 2000,
                weight_tenths: 3,
            },
        }
    }
}

fn is_light_heal(it: &InventoryItem) -> bool {
    let l = it.name.to_ascii_lowercase();
    it.category == 16 && l.contains("light heal")
}

fn is_mod_heal(it: &InventoryItem) -> bool {
    let l = it.name.to_ascii_lowercase();
    it.category == 16 && (l.contains("mod. heal") || l.contains("moderate"))
}

fn is_powder(it: &InventoryItem) -> bool {
    it.category == 18 || it.name.to_ascii_lowercase().contains("dust") || it.name.to_ascii_lowercase().contains("powder")
}

fn is_any_potion(it: &InventoryItem) -> bool {
    it.category == 16
}

fn find_ingredient_pair(bp: &[InventoryItem], recipe: AlchemyRecipe) -> Option<(usize, usize)> {
    let find_two = |pred_a: fn(&InventoryItem) -> bool, pred_b: fn(&InventoryItem) -> bool| {
        for (i, a) in bp.iter().enumerate() {
            if !pred_a(a) {
                continue;
            }
            for (j, b) in bp.iter().enumerate() {
                if i != j && pred_b(b) {
                    return Some((i, j));
                }
            }
        }
        None
    };

    match recipe {
        AlchemyRecipe::ModerateHeal => find_two(is_light_heal, is_light_heal),
        AlchemyRecipe::HeavyHeal => find_two(is_mod_heal, is_mod_heal),
        AlchemyRecipe::MagicNectar => find_two(is_light_heal, is_powder),
        AlchemyRecipe::FireStix => find_two(is_any_potion, is_powder),
        AlchemyRecipe::IcicleStix => find_two(is_powder, is_powder),
        AlchemyRecipe::ResurrectionPowder => {
            find_two(is_mod_heal, is_powder).or_else(|| find_two(is_mod_heal, is_any_potion))
        }
    }
}

pub fn can_mix_recipe(party: &Party, recipe: AlchemyRecipe) -> bool {
    find_ingredient_pair(&party.backpack, recipe).is_some()
}

/// Mixes `recipe` from ingredients in `party.backpack`, awards Alchemy/Wizardry skill practice,
/// and places the crafted `ITEMS.DBS` elixir/bomb into the backpack.
pub fn mix_alchemy_recipe(party: &mut Party, recipe: AlchemyRecipe) -> Result<String, String> {
    let Some((i, j)) = find_ingredient_pair(&party.backpack, recipe) else {
        return Err(format!(
            "Missing ingredients for {} (need: {})",
            recipe.name(),
            recipe.ingredients_hint()
        ));
    };
    let (hi, lo) = if i > j { (i, j) } else { (j, i) };
    let ing_b = party.backpack.remove(hi);
    let ing_a = party.backpack.remove(lo);
    let crafted = recipe.output_item();
    let crafted_name = crafted.name.clone();
    party.backpack.push(crafted);

    // Practice magic/alchemy skill on the best caster in the party
    if let Some(best) = party
        .members
        .iter_mut()
        .max_by_key(|m| m.skills.wizardry as u16 + m.attributes.intelligence as u16)
    {
        best.skills.practice(SkillKind::Wizardry, 2);
    }

    Ok(format!(
        "Mixed {} + {} -> {}!",
        ing_a.name, ing_b.name, crafted_name
    ))
}
