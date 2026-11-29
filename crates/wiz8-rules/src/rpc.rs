//! Iconic Wizardry 8 Recruitable NPCs (RPCs) tied to `.NSF` scripts and `FACT.DBS` flags.

use crate::party::Character;
use crate::professions::Profession;
use crate::races::{Gender, Race};

#[derive(Debug, Clone, Copy)]
pub struct RpcTemplate {
    pub nsf_stem: &'static str,
    pub name: &'static str,
    pub race: Race,
    pub gender: Gender,
    pub profession: Profession,
    pub level: u16,
    pub portrait_variant: usize,
    pub fact_id: u32,
    pub fact_name: &'static str,
    pub join_quote: &'static str,
}

pub const ICONIC_RPCS: &[RpcTemplate] = &[
    RpcTemplate {
        nsf_stem: "NPC_VI",
        name: "Vi Domina",
        race: Race::Human,
        gender: Gender::Female,
        profession: Profession::Valkyrie,
        level: 3,
        portrait_variant: 0,
        fact_id: 195,
        fact_name: "FACT_VI_IN_PARTY",
        join_quote: "Vi Domina joins the party! 'I'll watch your flank — let's move.'",
    },
    RpcTemplate {
        nsf_stem: "NPC_MYLES",
        name: "Myles",
        race: Race::Human,
        gender: Gender::Male,
        profession: Profession::Rogue,
        level: 4,
        portrait_variant: 1,
        fact_id: 209,
        fact_name: "FACT_MYLES_IN_PARTY",
        join_quote: "Myles joins the party! 'Stick with me and we'll stay one step ahead of the Savant.'",
    },
    RpcTemplate {
        nsf_stem: "NPC_MADRAS",
        name: "Madras",
        race: Race::Hobbit,
        gender: Gender::Male,
        profession: Profession::Gadgeteer,
        level: 5,
        portrait_variant: 0,
        fact_id: 170,
        fact_name: "FACT_SPARKLE_IN_PARTY",
        join_quote: "Madras joins the party! 'My Omnigun is tuned and ready for action!'",
    },
    RpcTemplate {
        nsf_stem: "NPC_SPARKLE",
        name: "Sparkle",
        race: Race::Hobbit,
        gender: Gender::Female,
        profession: Profession::Rogue,
        level: 4,
        portrait_variant: 0,
        fact_id: 170,
        fact_name: "FACT_SPARKLE_IN_PARTY",
        join_quote: "Sparkle joins the party! 'Lead on — let's see what treasures we can find!'",
    },
    RpcTemplate {
        nsf_stem: "NPC_SAXX",
        name: "Saxx",
        race: Race::Dracon,
        gender: Gender::Male,
        profession: Profession::Bard,
        level: 6,
        portrait_variant: 0,
        fact_id: 9003,
        fact_name: "WIZ8_SAXX_IN_PARTY",
        join_quote: "Saxx joins the party! 'Nothing beats a good battle hymn on Dominus!'",
    },
    RpcTemplate {
        nsf_stem: "NPC_RFS81A",
        name: "RFS-81",
        race: Race::Mook,
        gender: Gender::Male,
        profession: Profession::Monk,
        level: 6,
        portrait_variant: 0,
        fact_id: 68,
        fact_name: "FACT_RFS81_HAS_BEEN_FIXED",
        join_quote: "RFS-81 joins the party! 'Combat protocols online. Assisting party.'",
    },
];

pub fn find_rpc_for_nsf(nsf_key: &str) -> Option<&'static RpcTemplate> {
    let upper = nsf_key.to_ascii_uppercase();
    ICONIC_RPCS
        .iter()
        .find(|r| upper.contains(r.nsf_stem))
}

impl RpcTemplate {
    pub fn instantiate(&self) -> Character {
        let mut c = Character::new(
            self.name,
            self.race,
            self.gender,
            self.profession,
            self.portrait_variant,
        );
        c.level = self.level;
        c.recalculate_vitals();
        c
    }
}
