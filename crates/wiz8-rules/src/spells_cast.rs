//! Out-of-combat Utility Spellcasting & Traveling Spell Buffs (Milestone 12).
//!
//! Covers classic Wizardry 8 utility/traveling spells from `SPELLTABLES.DBS`:
//! *Heal Wounds*, *Cure Poison*, *Light*, *Armorplate*, *Enchanted Blade*,
//! *Magic Screen*, *Detect Secrets*, *Knock Knock*, and *Rest All*.

use crate::party::Party;
use crate::skills::SkillKind;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UtilitySpell {
    HealWounds,
    CurePoison,
    Light,
    Armorplate,
    EnchantedBlade,
    MagicScreen,
    DetectSecrets,
    KnockKnock,
    RestAll,
}

impl UtilitySpell {
    pub const ALL: [UtilitySpell; 9] = [
        UtilitySpell::HealWounds,
        UtilitySpell::CurePoison,
        UtilitySpell::Light,
        UtilitySpell::Armorplate,
        UtilitySpell::EnchantedBlade,
        UtilitySpell::MagicScreen,
        UtilitySpell::DetectSecrets,
        UtilitySpell::KnockKnock,
        UtilitySpell::RestAll,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::HealWounds => "Heal Wounds",
            Self::CurePoison => "Cure Poison",
            Self::Light => "Light",
            Self::Armorplate => "Armorplate",
            Self::EnchantedBlade => "Enchanted Blade",
            Self::MagicScreen => "Magic Screen",
            Self::DetectSecrets => "Detect Secrets",
            Self::KnockKnock => "Knock Knock",
            Self::RestAll => "Rest All",
        }
    }

    pub fn realm_tag(self) -> &'static str {
        match self {
            Self::HealWounds | Self::CurePoison | Self::RestAll => "DIV",
            Self::Light => "FIR",
            Self::Armorplate | Self::KnockKnock => "ERT",
            Self::EnchantedBlade | Self::MagicScreen => "MNT",
            Self::DetectSecrets => "AIR",
        }
    }

    pub fn sp_cost(self) -> i32 {
        match self {
            Self::HealWounds => 3,
            Self::Light => 3,
            Self::CurePoison => 4,
            Self::DetectSecrets => 5,
            Self::Armorplate | Self::EnchantedBlade | Self::MagicScreen => 6,
            Self::KnockKnock => 8,
            Self::RestAll => 10,
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Self::HealWounds => "Restore +28 HP to the most wounded hero",
            Self::CurePoison => "Cleanse poison/paralysis across the party",
            Self::Light => "Brighten party dungeon lantern (+5m)",
            Self::Armorplate => "Grant +4 Party AC traveling buff (5m)",
            Self::EnchantedBlade => "Grant +2 Party To-Hit & Damage (5m)",
            Self::MagicScreen => "Grant +2 Party AC & ward barrier (5m)",
            Self::DetectSecrets => "Extend chest/door/secret detection (5m)",
            Self::KnockKnock => "Magically unlock the nearest locked door/chest!",
            Self::RestAll => "Restore party Stamina & +12 HP to all",
        }
    }
}

/// Active out-of-combat traveling spell buffs (displayed with real `TRAVELINGSPELLS/*.STI` icons).
#[derive(Debug, Clone, Default)]
pub struct ActiveBuffs {
    pub light_secs: f32,
    pub armorplate_secs: f32,
    pub enchanted_blade_secs: f32,
    pub magic_screen_secs: f32,
    pub detect_secrets_secs: f32,
}

impl ActiveBuffs {
    pub fn tick(&mut self, dt: f32) {
        self.light_secs = (self.light_secs - dt).max(0.0);
        self.armorplate_secs = (self.armorplate_secs - dt).max(0.0);
        self.enchanted_blade_secs = (self.enchanted_blade_secs - dt).max(0.0);
        self.magic_screen_secs = (self.magic_screen_secs - dt).max(0.0);
        self.detect_secrets_secs = (self.detect_secrets_secs - dt).max(0.0);
    }

    pub fn party_ac_bonus(&self) -> i32 {
        let mut b = 0;
        if self.armorplate_secs > 0.0 {
            b += 4;
        }
        if self.magic_screen_secs > 0.0 {
            b += 2;
        }
        b
    }

    pub fn party_to_hit_bonus(&self) -> i32 {
        if self.enchanted_blade_secs > 0.0 {
            2
        } else {
            0
        }
    }

    pub fn is_light_active(&self) -> bool {
        self.light_secs > 0.0
    }

    pub fn is_detect_secrets_active(&self) -> bool {
        self.detect_secrets_secs > 0.0
    }
}

/// Result of casting an out-of-combat utility spell.
#[derive(Debug, Clone)]
pub struct UtilityCastResult {
    pub ok: bool,
    pub message: String,
    /// Set to `true` when `Knock Knock` succeeds so the caller unlocks the nearest 3D door/chest.
    pub trigger_knock_knock: bool,
}

pub fn cast_utility_spell(
    party: &mut Party,
    buffs: &mut ActiveBuffs,
    caster_idx: usize,
    spell: UtilitySpell,
) -> UtilityCastResult {
    let cost = spell.sp_cost();
    // Use selected hero if they have enough SP, otherwise find the first living caster with enough SP
    let chosen = if party
        .members
        .get(caster_idx)
        .map(|h| h.hp > 0 && h.sp >= cost)
        .unwrap_or(false)
    {
        Some(caster_idx)
    } else {
        party
            .members
            .iter()
            .position(|h| h.hp > 0 && h.sp >= cost)
    };

    let Some(ci) = chosen else {
        return UtilityCastResult {
            ok: false,
            message: format!("No hero has {cost} SP to cast {}!", spell.name()),
            trigger_knock_knock: false,
        };
    };

    party.members[ci].sp -= cost;
    let skill_kind = match spell {
        UtilitySpell::HealWounds | UtilitySpell::CurePoison | UtilitySpell::RestAll => {
            SkillKind::Divinity
        }
        _ => SkillKind::Wizardry,
    };
    party.members[ci].skills.practice(skill_kind, 1);
    let caster_name = party.members[ci].name.clone();

    match spell {
        UtilitySpell::HealWounds => {
            if let Some((ti, _)) = party
                .members
                .iter()
                .enumerate()
                .filter(|(_, m)| m.hp > 0)
                .min_by_key(|(_, m)| m.hp * 100 / m.max_hp.max(1))
            {
                let h = &mut party.members[ti];
                let gain = 28.min(h.max_hp - h.hp);
                h.hp += gain;
                let tname = h.name.clone();
                UtilityCastResult {
                    ok: true,
                    message: format!("{caster_name} casts Heal Wounds on {tname} (+{gain} HP)!"),
                    trigger_knock_knock: false,
                }
            } else {
                UtilityCastResult {
                    ok: true,
                    message: format!("{caster_name} casts Heal Wounds!"),
                    trigger_knock_knock: false,
                }
            }
        }
        UtilitySpell::CurePoison => {
            for m in &mut party.members {
                m.status = None;
            }
            UtilityCastResult {
                ok: true,
                message: format!("{caster_name} casts Cure Poison — all party ailments cleansed!"),
                trigger_knock_knock: false,
            }
        }
        UtilitySpell::Light => {
            buffs.light_secs = 300.0;
            UtilityCastResult {
                ok: true,
                message: format!("{caster_name} casts Light! Your party's lantern shines brightly!"),
                trigger_knock_knock: false,
            }
        }
        UtilitySpell::Armorplate => {
            buffs.armorplate_secs = 300.0;
            UtilityCastResult {
                ok: true,
                message: format!("{caster_name} casts Armorplate! Party gains +4 AC!"),
                trigger_knock_knock: false,
            }
        }
        UtilitySpell::EnchantedBlade => {
            buffs.enchanted_blade_secs = 300.0;
            UtilityCastResult {
                ok: true,
                message: format!("{caster_name} casts Enchanted Blade! Party gains +2 To-Hit!"),
                trigger_knock_knock: false,
            }
        }
        UtilitySpell::MagicScreen => {
            buffs.magic_screen_secs = 300.0;
            UtilityCastResult {
                ok: true,
                message: format!("{caster_name} casts Magic Screen! Party gains +2 AC & ward!"),
                trigger_knock_knock: false,
            }
        }
        UtilitySpell::DetectSecrets => {
            buffs.detect_secrets_secs = 300.0;
            UtilityCastResult {
                ok: true,
                message: format!("{caster_name} casts Detect Secrets! Hidden doors/chests revealed!"),
                trigger_knock_knock: false,
            }
        }
        UtilitySpell::KnockKnock => UtilityCastResult {
            ok: true,
            message: format!("{caster_name} casts Knock Knock!"),
            trigger_knock_knock: true,
        },
        UtilitySpell::RestAll => {
            for m in &mut party.members {
                if m.hp > 0 {
                    m.stamina = m.max_stamina;
                    m.hp = (m.hp + 12).min(m.max_hp);
                }
            }
            UtilityCastResult {
                ok: true,
                message: format!("{caster_name} casts Rest All! Party Stamina restored & +12 HP!"),
                trigger_knock_knock: false,
            }
        }
    }
}
