//! Milestone 19: Wizardry 8 Faction Diplomacy & Reputation Ledger.
//!
//! Tracks standing across the five major Dominus factions:
//! **Higardi**, **Trynnies**, **Umpani**, **T'Rang**, and **Rapax**.
//! Standing shifts through NPC dialogue, quest turn-ins, trading, and boss kills,
//! directly adjusting merchant buy/sell prices!

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Faction {
    Higardi,
    Trynnies,
    Umpani,
    TRang,
    Rapax,
}

impl Faction {
    pub const ALL: [Self; 5] = [
        Self::Higardi,
        Self::Trynnies,
        Self::Umpani,
        Self::TRang,
        Self::Rapax,
    ];

    pub fn index(self) -> usize {
        match self {
            Self::Higardi => 0,
            Self::Trynnies => 1,
            Self::Umpani => 2,
            Self::TRang => 3,
            Self::Rapax => 4,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Higardi => "Higardi",
            Self::Trynnies => "Trynnies",
            Self::Umpani => "Umpani",
            Self::TRang => "T'Rang",
            Self::Rapax => "Rapax",
        }
    }

    pub fn home_zone(self) -> &'static str {
        match self {
            Self::Higardi => "Arnika",
            Self::Trynnies => "Trynton",
            Self::Umpani => "Umpani Base Camp",
            Self::TRang => "Marten's Bluff",
            Self::Rapax => "Rapax Castle",
        }
    }

    /// Infers the most fitting Dominus faction for an `.NSF` NPC script key.
    pub fn for_npc_key(npc_key: &str) -> Self {
        let u = npc_key.to_ascii_uppercase();
        if u.contains("BURZ") || u.contains("FUZZ") || u.contains("MADRAS") || u.contains("TRYNNIE") || u.contains("SHAMAN") {
            Self::Trynnies
        } else if u.contains("SAXX") || u.contains("BALBRAK") || u.contains("YAMIR") || u.contains("UMPANI") || u.contains("ROD") {
            Self::Umpani
        } else if u.contains("ZANT") || u.contains("DRAZIC") || u.contains("TRANG") || u.contains("SADOK") {
            Self::TRang
        } else if u.contains("RAPAX") || u.contains("AL_SEDEK") || u.contains("FERRO") || u.contains("TEMPLAR") {
            Self::Rapax
        } else {
            Self::Higardi
        }
    }

    /// Infers the governing faction for a `.PVL` level key.
    pub fn for_level(level_key: &str) -> Self {
        let u = level_key.to_ascii_uppercase();
        if u.contains("TRYNNIE") || u.contains("SWAMP") {
            Self::Trynnies
        } else if u.contains("CAMP") {
            Self::Umpani
        } else if u.contains("MARTEN") {
            Self::TRang
        } else if u.contains("RAPAX") || u.contains("RIFT") {
            Self::Rapax
        } else {
            Self::Higardi
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Standing {
    Hostile,
    Wary,
    Neutral,
    Friendly,
    Allied,
}

impl Standing {
    pub fn from_score(score: i32) -> Self {
        if score <= -40 {
            Self::Hostile
        } else if score <= -10 {
            Self::Wary
        } else if score < 25 {
            Self::Neutral
        } else if score < 60 {
            Self::Friendly
        } else {
            Self::Allied
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Hostile => "Hostile",
            Self::Wary => "Wary",
            Self::Neutral => "Neutral",
            Self::Friendly => "Friendly",
            Self::Allied => "Allied",
        }
    }

    /// Merchant buy price multiplier (Allied = 20% discount, Friendly = 10% discount, Wary/Hostile = markup).
    pub fn buy_price_mult(self) -> f32 {
        match self {
            Self::Allied => 0.80,
            Self::Friendly => 0.90,
            Self::Neutral => 1.00,
            Self::Wary => 1.15,
            Self::Hostile => 1.30,
        }
    }

    /// Merchant sell price multiplier (higher standing pays more for your loot).
    pub fn sell_price_mult(self) -> f32 {
        match self {
            Self::Allied => 0.65,
            Self::Friendly => 0.58,
            Self::Neutral => 0.50,
            Self::Wary => 0.42,
            Self::Hostile => 0.35,
        }
    }

    pub fn price_hint(self) -> &'static str {
        match self {
            Self::Allied => "-20% Buy / +30% Sell",
            Self::Friendly => "-10% Buy / +16% Sell",
            Self::Neutral => "Standard Prices",
            Self::Wary => "+15% Markup",
            Self::Hostile => "+30% Hostile Markup",
        }
    }
}

#[derive(Debug, Clone)]
pub struct FactionLedger {
    scores: [i32; 5],
}

impl Default for FactionLedger {
    fn default() -> Self {
        Self::new()
    }
}

impl FactionLedger {
    pub fn new() -> Self {
        Self {
            // Higardi (+10), Trynnies (+5), Umpani (0), T'Rang (0), Rapax (-35)
            scores: [10, 5, 0, 0, -35],
        }
    }

    pub fn score(&self, f: Faction) -> i32 {
        self.scores[f.index()]
    }

    pub fn to_array(&self) -> [i32; 5] {
        self.scores
    }

    pub fn from_array(scores: [i32; 5]) -> Self {
        Self { scores }
    }

    pub fn standing(&self, f: Faction) -> Standing {
        Standing::from_score(self.score(f))
    }

    /// Shifts faction standing by `delta` (clamped `-100..=100`) and returns `(new_score, standing)`.
    pub fn adjust(&mut self, f: Faction, delta: i32) -> (i32, Standing) {
        let slot = &mut self.scores[f.index()];
        *slot = (*slot + delta).clamp(-100, 100);
        (*slot, Standing::from_score(*slot))
    }

    /// Computes effective buy price for `base_price` under `faction`'s current standing.
    pub fn buy_price(&self, base_price: u32, faction: Faction) -> u32 {
        let mult = self.standing(faction).buy_price_mult();
        ((base_price.max(5) as f32) * mult).round().max(3.0) as u32
    }

    /// Computes effective sell payout for `base_price` under `faction`'s current standing.
    pub fn sell_price(&self, base_price: u32, faction: Faction) -> u32 {
        let mult = self.standing(faction).sell_price_mult();
        ((base_price as f32) * mult).round().max(2.0) as u32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn faction_standing_adjusts_merchant_prices() {
        let mut ledger = FactionLedger::new();
        assert_eq!(ledger.standing(Faction::Higardi), Standing::Neutral);
        let neutral_buy = ledger.buy_price(100, Faction::Higardi);
        assert_eq!(neutral_buy, 100);

        ledger.adjust(Faction::Higardi, 55);
        assert_eq!(ledger.standing(Faction::Higardi), Standing::Allied);
        assert_eq!(ledger.buy_price(100, Faction::Higardi), 80);
        assert_eq!(ledger.sell_price(100, Faction::Higardi), 65);
    }
}
