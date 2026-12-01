//! Milestone 4 gameplay overlays:
//! - Phase-based Combat overlay (`CombatState`)
//! - Interactive Party Inventory & Equipment modal
//! - Real `.NSF` NPC Dialogue browser/conversation window
//! - Proximity interaction prompt & status toast banner

use crate::rpg_ui::{
    RpgUiAssets, RpgUiState, COL_BORDER, COL_CREAM, COL_CYAN, COL_GOLD, COL_GREEN, COL_HIGHLIGHT,
    COL_MUTED, COL_PANEL_BG, COL_PANEL_DARK, COL_RED,
};
use wiz8_formats::nsf::NsfScript;
use wiz8_render::ui2d::{Ui2dRenderer, UiDrawCall};
use wiz8_rules::{
    can_mix_recipe, compute_ambush_chance_pct, find_rpc_for_nsf, AlchemyRecipe, AttributeKind,
    CampDuration, CombatOutcome, CombatState, EquipmentSlot, Faction, FactionLedger, FormationZone,
    GadgetBlueprint, LockpickOutcome, LockpickState, Party, PlannedAction, QuestJournal,
    QuestStatus, SaveSlotMeta, SkillKind, Standing, WeaponCoat, ZoneSafety,
};

/// Active `.NSF` NPC dialogue state.
pub struct DialogueSession {
    pub npc_name: String,
    pub script: NsfScript,
    pub selected_topic: usize,
    pub topic_scroll: usize,
    pub current_reply: String,
    pub npc_list_idx: usize,
}

impl DialogueSession {
    pub fn from_script(script: NsfScript, npc_list_idx: usize) -> Self {
        let npc_name = pretty_npc_name(&script.npc_key);
        let greeting = script
            .greetings
            .first()
            .cloned()
            .unwrap_or_else(|| "Greetings, traveler. What brings you here?".to_string());
        Self {
            npc_name,
            script,
            selected_topic: 0,
            topic_scroll: 0,
            current_reply: greeting,
            npc_list_idx,
        }
    }

    pub fn move_topic(&mut self, delta: isize) {
        let n = self.script.topics.len();
        if n == 0 {
            return;
        }
        let next = (self.selected_topic as isize + delta).clamp(0, (n - 1) as isize) as usize;
        self.selected_topic = next;
        let visible = 10usize;
        if self.selected_topic < self.topic_scroll {
            self.topic_scroll = self.selected_topic;
        } else if self.selected_topic >= self.topic_scroll + visible {
            self.topic_scroll = self.selected_topic + 1 - visible;
        }
    }

    pub fn ask_selected_topic(&mut self) {
        if let Some(topic) = self.script.topics.get(self.selected_topic) {
            self.current_reply = format!("[{}] {}", topic.keyword, topic.reply);
        }
    }
}

pub fn pretty_npc_name(key: &str) -> String {
    let stem = key
        .rsplit('/')
        .next()
        .unwrap_or(key)
        .trim_end_matches(".NSF")
        .trim_end_matches(".nsf")
        .trim_start_matches("NPC_")
        .trim_start_matches("npc_");
    let mut out = String::new();
    for (i, part) in stem.split('_').enumerate() {
        if i > 0 {
            out.push(' ');
        }
        let mut chars = part.chars();
        if let Some(first) = chars.next() {
            out.push(first.to_ascii_uppercase());
            for c in chars {
                out.push(c.to_ascii_lowercase());
            }
        }
    }
    if out.is_empty() {
        "Traveler".to_string()
    } else {
        out
    }
}

/// Word-wraps `text` into lines of at most `max_chars` characters for bitmap font panels.
pub fn wrap_text(text: &str, max_chars: usize) -> Vec<String> {
    let mut lines = Vec::new();
    let mut current = String::new();
    for word in text.split_whitespace() {
        if current.is_empty() {
            current.push_str(word);
        } else if current.len() + 1 + word.len() <= max_chars {
            current.push(' ');
            current.push_str(word);
        } else {
            lines.push(std::mem::take(&mut current));
            current.push_str(word);
        }
    }
    if !current.is_empty() {
        lines.push(current);
    }
    if lines.is_empty() {
        lines.push(String::new());
    }
    lines
}

/// Animated rising combat/feedback popup (Milestone 22: `-24`, `CRIT!`, `LEVEL UP!`, etc.).
#[derive(Debug, Clone)]
pub struct FloatingPopup {
    pub text: String,
    pub x: f32,
    pub y: f32,
    pub color: [f32; 4],
    pub life: f32,
    pub max_life: f32,
}

/// Renders floating rising text popups and subtle screen-edge hit/elemental flashes over the 3D view.
pub fn push_floating_popups_and_flash<'a>(
    draws: &mut Vec<UiDrawCall<'a>>,
    ui: &'a Ui2dRenderer,
    assets: &'a RpgUiAssets,
    popups: &[FloatingPopup],
    screen_flash: Option<([f32; 3], f32)>,
) {
    if let Some((rgb, alpha)) = screen_flash {
        if alpha > 0.01 {
            let a = alpha.clamp(0.0, 0.30);
            // Crisp screen-edge border vignette so center 3D view stays clear
            draws.push(ui.rect(0.0, 0.0, 532.0, 14.0, [rgb[0], rgb[1], rgb[2], a]));
            draws.push(ui.rect(0.0, 466.0, 532.0, 14.0, [rgb[0], rgb[1], rgb[2], a]));
            draws.push(ui.rect(0.0, 14.0, 12.0, 452.0, [rgb[0], rgb[1], rgb[2], a]));
            draws.push(ui.rect(520.0, 14.0, 12.0, 452.0, [rgb[0], rgb[1], rgb[2], a]));
        }
    }
    for p in popups {
        let frac = (p.life / p.max_life.max(0.01)).clamp(0.0, 1.0);
        let rise = (1.0 - frac) * 34.0;
        let col = [p.color[0], p.color[1], p.color[2], frac];
        Ui2dRenderer::push_text_shadow(draws, &assets.font_large, p.x, p.y - rise, 1.0, col, &p.text);
    }
}

/// Renders the bottom-center proximity prompt & toast notification banner over the 3D view.
pub fn push_world_prompts<'a>(
    draws: &mut Vec<UiDrawCall<'a>>,
    ui: &'a Ui2dRenderer,
    assets: &'a RpgUiAssets,
    proximity_prompt: Option<&str>,
    toast: Option<&str>,
) {
    if let Some(msg) = toast {
        ui.push_panel(draws, 16.0, 34.0, 512.0, 22.0, [0.06, 0.14, 0.08, 0.88], COL_GREEN);
        Ui2dRenderer::push_text_shadow(draws, &assets.font_small, 24.0, 39.0, 1.0, COL_GREEN, msg);
    }
    if let Some(prompt) = proximity_prompt {
        ui.push_panel(draws, 84.0, 422.0, 380.0, 26.0, COL_PANEL_DARK, COL_GOLD);
        Ui2dRenderer::push_text_shadow(draws, &assets.font_small, 96.0, 429.0, 1.0, COL_GOLD, prompt);
    }
}

/// Renders the interactive Party Inventory & 7-Slot Equipment modal (`E` key).
pub fn build_inventory_modal<'a>(
    draws: &mut Vec<UiDrawCall<'a>>,
    ui: &'a Ui2dRenderer,
    assets: &'a RpgUiAssets,
    party: &Party,
    state: &RpgUiState,
    selected_bp_idx: usize,
) {
    ui.push_panel(draws, 16.0, 36.0, 512.0, 428.0, COL_PANEL_DARK, COL_GOLD);
    let title = format!(
        "7-SLOT EQUIPMENT & PACK - Gold: {}g   [1-6 Hero | Enter Equip/Use | E close]",
        party.gold
    );
    Ui2dRenderer::push_text_shadow(draws, &assets.font_small, 26.0, 46.0, 1.0, COL_GOLD, &title);

    if let Some(hero) = party.members.get(state.selected_slot) {
        ui.push_panel(draws, 26.0, 64.0, 492.0, 134.0, COL_PANEL_BG, COL_BORDER);
        if let Some(port) = assets.portrait_for(hero) {
            draws.push(UiDrawCall::sprite(port, 34.0, 72.0, 68.0, 86.0));
        }
        let (dmin, dmax) = hero.equipment.weapon_damage();
        let hdr = format!(
            "{} [{}] (Lvl {} {})  AC:{}  ATK:{}-{} ({})",
            hero.name,
            hero.formation.badge(),
            hero.level,
            hero.profession.name(),
            hero.armor_class(),
            dmin,
            dmax,
            hero.equipment.weapon_range().tag()
        );
        Ui2dRenderer::push_text_shadow(draws, &assets.font_small, 110.0, 70.0, 1.0, COL_GOLD, &hdr);

        // Two-column 7-slot equipment grid
        let left_slots = [
            EquipmentSlot::Weapon,
            EquipmentSlot::Offhand,
            EquipmentSlot::Head,
            EquipmentSlot::Torso,
        ];
        let right_slots = [
            EquipmentSlot::Legs,
            EquipmentSlot::HandsFeet,
            EquipmentSlot::Accessory,
        ];
        for (i, &slot) in left_slots.iter().enumerate() {
            let y = 90.0 + (i as f32) * 24.0;
            let desc = match hero.equipment.get(slot) {
                Some(it) => format!(
                    "{:<7}: {}",
                    slot.label().chars().take(7).collect::<String>(),
                    it.name.chars().take(16).collect::<String>()
                ),
                None => format!(
                    "{:<7}: [Empty]",
                    slot.label().chars().take(7).collect::<String>()
                ),
            };
            Ui2dRenderer::push_text_shadow(draws, &assets.font_small, 110.0, y, 1.0, COL_CREAM, &desc);
            if let Some(it) = hero.equipment.get(slot) {
                Ui2dRenderer::push_text_shadow(
                    draws,
                    &assets.font_small,
                    118.0,
                    y + 11.0,
                    1.0,
                    COL_CYAN,
                    &it.stat_summary(),
                );
            }
        }
        for (i, &slot) in right_slots.iter().enumerate() {
            let y = 90.0 + (i as f32) * 24.0;
            let desc = match hero.equipment.get(slot) {
                Some(it) => format!(
                    "{:<7}: {}",
                    slot.label().chars().take(7).collect::<String>(),
                    it.name.chars().take(16).collect::<String>()
                ),
                None => format!(
                    "{:<7}: [Empty]",
                    slot.label().chars().take(7).collect::<String>()
                ),
            };
            Ui2dRenderer::push_text_shadow(draws, &assets.font_small, 316.0, y, 1.0, COL_CREAM, &desc);
            if let Some(it) = hero.equipment.get(slot) {
                Ui2dRenderer::push_text_shadow(
                    draws,
                    &assets.font_small,
                    324.0,
                    y + 11.0,
                    1.0,
                    COL_CYAN,
                    &it.stat_summary(),
                );
            }
        }
        let xp_line = format!(
            "XP: {}/{}  Zone Cover AC: +{}",
            hero.xp,
            hero.next_level_xp(),
            hero.formation.cover_ac_bonus()
        );
        Ui2dRenderer::push_text_shadow(draws, &assets.font_small, 316.0, 168.0, 1.0, COL_GREEN, &xp_line);
    }

    // Party backpack list
    ui.push_panel(draws, 26.0, 204.0, 492.0, 248.0, COL_PANEL_BG, COL_BORDER);
    let bp_hdr = format!(
        "PARTY BACKPACK ({} items) - Enter Equip/Study/Drink | [I] Identify Mystery Loot",
        party.backpack.len()
    );
    Ui2dRenderer::push_text_shadow(draws, &assets.font_small, 36.0, 212.0, 1.0, COL_CYAN, &bp_hdr);

    if party.backpack.is_empty() {
        Ui2dRenderer::push_text_shadow(
            draws,
            &assets.font_small,
            36.0,
            238.0,
            1.0,
            COL_MUTED,
            "(Backpack is empty - open chests or defeat monsters for loot!)",
        );
    } else {
        let page = 10usize;
        let scroll = selected_bp_idx.saturating_sub(page - 1);
        let end = (scroll + page).min(party.backpack.len());
        for (row, idx) in (scroll..end).enumerate() {
            let it = &party.backpack[idx];
            let y = 232.0 + (row as f32) * 21.0;
            let sel = idx == selected_bp_idx;
            if sel {
                draws.push(ui.rect(32.0, y - 2.0, 480.0, 18.0, COL_HIGHLIGHT));
            }
            let prefix = if sel { ">" } else { " " };
            let action_hint = if !it.is_identified() {
                "ID?"
            } else if it.is_key() {
                "KEY"
            } else if it.is_scroll() {
                "LRN"
            } else if it.is_consumable_heal() {
                "USE"
            } else if let Some(slot) = it.target_slot() {
                match slot {
                    EquipmentSlot::Weapon => "WPN",
                    EquipmentSlot::Offhand => "SHD",
                    EquipmentSlot::Head => "HLM",
                    EquipmentSlot::Torso => "TRS",
                    EquipmentSlot::Legs => "LEG",
                    EquipmentSlot::HandsFeet => "H/F",
                    EquipmentSlot::Accessory => "ACC",
                }
            } else {
                "ITM"
            };
            if let Some(icon) = assets.item_icon_for(&it.name, it.category) {
                draws.push(UiDrawCall::sprite(icon, 34.0, y - 1.0, 16.0, 16.0));
            }
            let disp_name = it.display_name();
            let disp_stat = it.display_stat_summary();
            let line = format!(
                "{prefix} {:<22} {:<15} {:>5}g [{}]",
                disp_name.chars().take(21).collect::<String>(),
                disp_stat.chars().take(14).collect::<String>(),
                it.price,
                action_hint
            );
            let row_col = if !it.is_identified() {
                COL_CYAN
            } else if sel {
                COL_GOLD
            } else {
                COL_CREAM
            };
            Ui2dRenderer::push_text_shadow(
                draws,
                &assets.font_small,
                54.0,
                y,
                1.0,
                row_col,
                &line,
            );
        }
    }
}

/// Renders the authentic `.NSF` NPC Dialogue conversation overlay (`T` or `[F]` near NPC)
/// with NPC portrait, Faction Standing badge, RPC recruitment banner, and clickable topics.
pub fn build_dialogue_modal<'a>(
    draws: &mut Vec<UiDrawCall<'a>>,
    ui: &'a Ui2dRenderer,
    assets: &'a RpgUiAssets,
    dlg: &DialogueSession,
    factions: &FactionLedger,
    total_npcs: usize,
) {
    ui.push_panel(draws, 16.0, 36.0, 512.0, 428.0, COL_PANEL_DARK, COL_GOLD);
    let faction = Faction::for_npc_key(&dlg.script.npc_key);
    let score = factions.score(faction);
    let standing = factions.standing(faction);
    let stand_col = match standing {
        Standing::Allied | Standing::Friendly => COL_GREEN,
        Standing::Neutral => COL_GOLD,
        Standing::Wary | Standing::Hostile => COL_RED,
    };
    let title = format!(
        "NPC: {} ({}/{})  [S Shop | Left/Right NPC | Esc Close]",
        dlg.npc_name,
        dlg.npc_list_idx + 1,
        total_npcs.max(1)
    );
    Ui2dRenderer::push_text_shadow(draws, &assets.font_small, 26.0, 46.0, 1.0, COL_GOLD, &title);

    // Speech box (top half) with NPC Portrait + Faction Standing badge
    ui.push_panel(draws, 26.0, 68.0, 492.0, 134.0, COL_PANEL_BG, COL_BORDER);
    if !assets.portraits.is_empty() {
        let hash: usize = dlg.npc_name.bytes().fold(0usize, |acc, b| acc.wrapping_mul(31).wrapping_add(b as usize));
        let (_, port) = &assets.portraits[hash % assets.portraits.len()];
        draws.push(UiDrawCall::sprite(port, 34.0, 76.0, 68.0, 86.0));
    }
    let fbadge = format!("{} ({:+})", faction.name(), score);
    Ui2dRenderer::push_text_shadow(draws, &assets.font_small, 32.0, 166.0, 1.0, stand_col, &fbadge);
    Ui2dRenderer::push_text_shadow(draws, &assets.font_small, 32.0, 180.0, 1.0, COL_MUTED, standing.label());

    let wrapped = wrap_text(&dlg.current_reply, 52);
    for (i, line) in wrapped.iter().take(7).enumerate() {
        Ui2dRenderer::push_text_shadow(
            draws,
            &assets.font_small,
            112.0,
            76.0 + (i as f32) * 16.5,
            1.0,
            COL_CREAM,
            line,
        );
    }

    // RPC Recruitment banner if this NPC is one of Wizardry 8's iconic recruitable NPCs!
    if let Some(rpc) = find_rpc_for_nsf(&dlg.script.npc_key) {
        ui.push_panel(draws, 26.0, 204.0, 492.0, 22.0, [0.08, 0.22, 0.12, 0.92], COL_GREEN);
        let banner = format!(
            "[R] RECRUIT {} ({} {} Lvl {}) into Party Slot 6!",
            rpc.name,
            rpc.race.name(),
            rpc.profession.name(),
            rpc.level
        );
        Ui2dRenderer::push_text_shadow(draws, &assets.font_small, 36.0, 209.0, 1.0, COL_GREEN, &banner);
    }

    // Topic list (bottom half)
    ui.push_panel(draws, 26.0, 230.0, 492.0, 222.0, COL_PANEL_BG, COL_BORDER);
    let topic_hdr = format!(
        "ASK ABOUT TOPIC ({} topics in {}.NSF) - Up/Down/Click, Enter ask:",
        dlg.script.topics.len(),
        dlg.script.npc_key
    );
    Ui2dRenderer::push_text_shadow(draws, &assets.font_small, 36.0, 238.0, 1.0, COL_CYAN, &topic_hdr);

    if dlg.script.topics.is_empty() {
        Ui2dRenderer::push_text_shadow(
            draws,
            &assets.font_small,
            36.0,
            264.0,
            1.0,
            COL_MUTED,
            "(No keyword topics in this script; press Left/Right to talk to another NPC.)",
        );
    } else {
        let visible = 10usize;
        let end = (dlg.topic_scroll + visible).min(dlg.script.topics.len());
        for (row, idx) in (dlg.topic_scroll..end).enumerate() {
            let t = &dlg.script.topics[idx];
            let y = 258.0 + (row as f32) * 18.5;
            let sel = idx == dlg.selected_topic;
            if sel {
                draws.push(ui.rect(32.0, y - 2.0, 480.0, 16.0, COL_HIGHLIGHT));
            }
            let prefix = if sel { ">" } else { " " };
            let preview: String = t.reply.chars().take(36).collect();
            let line = format!("{prefix} {:<18} - {}...", t.keyword, preview);
            Ui2dRenderer::push_text_shadow(
                draws,
                &assets.font_small,
                36.0,
                y,
                1.0,
                if sel { COL_GOLD } else { COL_CREAM },
                &line,
            );
        }
    }
}

/// Renders the **Live 3D Combat Viewport HUD** (Milestone 10):
/// - Leaves the center 3D viewport (`y = 82..262`) completely OPEN so you watch live animated `.MON` foes!
/// - Top compact Enemy Target Cards with Range (`CLOSE`/`MID`/`FAR`), Ability & HP bars
/// - Bottom Tactical Combat Deck with 6-hero Orders, Clickable Action Bar, Interactive 5-Zone Formation Mini-Wheel & Log
/// - Center Post-Battle Spoils & Loot Panel upon Victory
pub fn build_combat_modal<'a>(
    draws: &mut Vec<UiDrawCall<'a>>,
    ui: &'a Ui2dRenderer,
    assets: &'a RpgUiAssets,
    party: &Party,
    combat: &CombatState,
) {
    // 1. Top compact Enemy Target Strip (y = 30..80) — center 3D view stays wide open below!
    ui.push_panel(
        draws,
        8.0,
        30.0,
        516.0,
        50.0,
        [0.04, 0.02, 0.03, 0.82],
        COL_RED,
    );

    let hdr = match combat.outcome {
        CombatOutcome::Ongoing => format!(
            "LIVE 3D COMBAT - RND {} | PL{} (+/-)  [Enter: GO | Tab: Target | Y: Form]",
            combat.round, combat.power_level
        ),
        CombatOutcome::Victory {
            xp_each,
            gold_found,
            leveled_up,
        } => format!(
            "VICTORY! +{xp_each} XP each, +{gold_found}g{}  [Enter / T: Take All Loot]",
            if leveled_up { " - LEVEL UP!" } else { "" }
        ),
        CombatOutcome::Fled => "RETREATED FROM COMBAT  [Press Enter to Continue]".to_string(),
        CombatOutcome::Defeat => "PARTY DEFEATED  [Press Enter to Rally & Rest]".to_string(),
    };
    Ui2dRenderer::push_text_shadow(
        draws,
        &assets.font_small,
        14.0,
        34.0,
        1.0,
        if matches!(combat.outcome, CombatOutcome::Victory { .. }) {
            COL_GREEN
        } else {
            COL_GOLD
        },
        &hdr,
    );

    // Up to 3 Enemy Target Cards side-by-side — OR dramatic full-width Boss HP Bar when fighting a Boss!
    if let (Some(b_title), Some(boss)) = (&combat.boss_title, combat.enemies.first()) {
        ui.push_panel(draws, 12.0, 47.0, 508.0, 29.0, [0.28, 0.05, 0.05, 0.92], COL_GOLD);
        let b_status = if !boss.is_alive() {
            "VANQUISHED!".to_string()
        } else if let Some((eff, _)) = boss.status {
            format!("HP {}/{} [{}] [{}]", boss.hp, boss.max_hp, boss.range.label(), eff.tag())
        } else {
            format!("HP {}/{} [{}]", boss.hp, boss.max_hp, boss.range.label())
        };
        let hdr_line = format!("BOSS: {}  -  {}", b_title, b_status);
        Ui2dRenderer::push_text_shadow(draws, &assets.font_small, 18.0, 50.0, 1.0, COL_GOLD, &hdr_line);
        let frac = (boss.hp as f32 / boss.max_hp.max(1) as f32).clamp(0.0, 1.0);
        draws.push(ui.rect(18.0, 65.0, 496.0, 7.0, [0.16, 0.03, 0.03, 0.95]));
        draws.push(ui.rect(18.0, 65.0, 496.0 * frac, 7.0, [0.96, 0.22, 0.16, 0.98]));
    } else {
        for (i, e) in combat.enemies.iter().take(3).enumerate() {
            let cx = 12.0 + (i as f32) * 170.0;
            let is_target = i == combat.selected_target && e.is_alive();
            let bg = if !e.is_alive() {
                [0.06, 0.06, 0.07, 0.72]
            } else if is_target {
                [0.36, 0.10, 0.10, 0.88]
            } else {
                [0.08, 0.05, 0.06, 0.82]
            };
            let border = if is_target { COL_GOLD } else { COL_BORDER };
            ui.push_panel(draws, cx, 47.0, 166.0, 29.0, bg, border);

            let short_name: String = e.name.chars().take(13).collect();
            let badge = if !e.is_alive() {
                "SLAIN".to_string()
            } else if let Some((eff, _)) = e.status {
                format!("[{}]", eff.tag())
            } else {
                format!("[{}]", e.range.label())
            };
            let top_txt = format!("#{} {} {}", i + 1, short_name, badge);
            Ui2dRenderer::push_text_shadow(
                draws,
                &assets.font_small,
                cx + 4.0,
                50.0,
                1.0,
                if !e.is_alive() {
                    COL_MUTED
                } else if is_target {
                    COL_GOLD
                } else {
                    COL_CREAM
                },
                &top_txt,
            );

            // HP bar + stats
            if e.is_alive() {
                let frac = (e.hp as f32 / e.max_hp.max(1) as f32).clamp(0.0, 1.0);
                draws.push(ui.rect(cx + 4.0, 66.0, 102.0, 6.0, [0.22, 0.05, 0.05, 0.95]));
                draws.push(ui.rect(cx + 4.0, 66.0, 102.0 * frac, 6.0, [0.92, 0.24, 0.24, 0.95]));
                let hp_s = format!("{}/{}", e.hp, e.max_hp);
                Ui2dRenderer::push_text_shadow(draws, &assets.font_small, cx + 110.0, 63.0, 1.0, COL_CREAM, &hp_s);
            }
        }
    }

    // 2. Post-Battle Spoils & Loot Panel (center viewport overlay ONLY on Victory!)
    if let CombatOutcome::Victory {
        xp_each,
        gold_found,
        leveled_up,
    } = combat.outcome
    {
        ui.push_panel(draws, 46.0, 92.0, 440.0, 162.0, [0.04, 0.06, 0.05, 0.94], COL_GOLD);
        Ui2dRenderer::push_text_shadow(
            draws,
            &assets.font_large,
            60.0,
            100.0,
            1.0,
            COL_GREEN,
            "BATTLE SPOILS & LOOT",
        );
        let reward_line = format!(
            "XP Earned: +{xp_each} each   |   Gold Looted: +{gold_found}g{}",
            if leveled_up { "   |   LEVEL UP! [Z]" } else { "" }
        );
        Ui2dRenderer::push_text_shadow(draws, &assets.font_small, 60.0, 122.0, 1.0, COL_GOLD, &reward_line);

        if combat.loot_pool.is_empty() {
            Ui2dRenderer::push_text_shadow(
                draws,
                &assets.font_small,
                60.0,
                150.0,
                1.0,
                COL_MUTED,
                "(All spoils claimed! Press Enter to return to 3D exploration.)",
            );
        } else {
            for (idx, it) in combat.loot_pool.iter().take(4).enumerate() {
                let y = 142.0 + (idx as f32) * 20.0;
                draws.push(ui.rect(56.0, y - 2.0, 420.0, 18.0, [0.10, 0.14, 0.10, 0.72]));
                if let Some(icon) = assets.item_icon_for(&it.name, it.category) {
                    draws.push(UiDrawCall::sprite(icon, 58.0, y - 1.0, 16.0, 16.0));
                }
                let row = format!(
                    "{}. {:<22} {:<15} {:>4}g [Click Take]",
                    idx + 1,
                    it.name.chars().take(21).collect::<String>(),
                    it.stat_summary().chars().take(14).collect::<String>(),
                    it.price
                );
                Ui2dRenderer::push_text_shadow(draws, &assets.font_small, 78.0, y, 1.0, COL_CREAM, &row);
            }
        }
        // Take All & Continue button (`x=140..392, y=226..248`)
        ui.push_panel(draws, 140.0, 226.0, 252.0, 22.0, [0.10, 0.28, 0.14, 0.95], COL_GREEN);
        Ui2dRenderer::push_text_shadow(
            draws,
            &assets.font_small,
            156.0,
            231.0,
            1.0,
            COL_GREEN,
            "[Enter / T] TAKE ALL LOOT & CONTINUE",
        );
    }

    // 3. Bottom Tactical Combat Deck (y = 264..474)
    ui.push_panel(
        draws,
        8.0,
        264.0,
        516.0,
        210.0,
        [0.04, 0.03, 0.05, 0.88],
        COL_BORDER,
    );

    // 3a. Left half: 6-Hero Action Planner (x = 12..342)
    let planner_hdr = if let Some(h) = party.members.get(combat.active_hero) {
        format!(
            "PLAN [{} {}]  PL{} (+/-)",
            h.name,
            h.formation.badge(),
            combat.power_level
        )
    } else {
        "PARTY ORDERS:".to_string()
    };
    Ui2dRenderer::push_text_shadow(draws, &assets.font_small, 16.0, 270.0, 1.0, COL_CYAN, &planner_hdr);

    for (i, hero) in party.members.iter().enumerate() {
        let y = 286.0 + (i as f32) * 24.5;
        let sel = i == combat.active_hero && combat.outcome == CombatOutcome::Ongoing;
        if sel {
            draws.push(ui.rect(12.0, y - 2.0, 330.0, 22.0, COL_HIGHLIGHT));
        } else if i % 2 == 1 {
            draws.push(ui.rect(12.0, y - 2.0, 330.0, 22.0, [1.0, 1.0, 1.0, 0.025]));
        }
        let act_label = if hero.hp <= 0 {
            "UNCONSCIOUS".to_string()
        } else {
            let base = combat
                .planned
                .get(i)
                .map(|a| a.short_label())
                .unwrap_or_default();
            if let Some(PlannedAction::Attack { target }) = combat.planned.get(i).copied() {
                if !combat.hero_can_reach(party, i, target) {
                    format!("{base} [NO REACH!]")
                } else {
                    base
                }
            } else {
                base
            }
        };
        let row = format!(
            "{}[{}]{}. {:<7} {:<3} -> {}",
            if sel { ">" } else { " " },
            hero.formation.short_char(),
            i + 1,
            hero.name.chars().take(7).collect::<String>(),
            hero.equipment.weapon_range().tag(),
            act_label.chars().take(24).collect::<String>()
        );
        let col = if hero.hp <= 0 || act_label.contains("NO REACH") {
            COL_RED
        } else if sel {
            COL_GOLD
        } else {
            COL_CREAM
        };
        Ui2dRenderer::push_text_shadow(draws, &assets.font_small, 14.0, y + 2.0, 1.0, col, &row);
    }

    // Clickable Action Button Strip (`y = 442..466`, 7 compact buttons across x=12..342)
    let btns = [
        (12.0, 44.0, "A:Atk", COL_CREAM),
        (58.0, 45.0, "S:Spl", COL_CYAN),
        (105.0, 45.0, "D:Hel", COL_GREEN),
        (152.0, 46.0, "F:Spc", [0.92, 0.56, 1.0, 1.0]),
        (200.0, 44.0, "V:Def", COL_CREAM),
        (246.0, 44.0, "Q:Pot", COL_GOLD),
        (292.0, 50.0, "ENT:GO", COL_GREEN),
    ];
    for (bx, bw, lbl, col) in btns {
        let bg = if lbl.contains("GO") {
            [0.10, 0.24, 0.12, 0.95]
        } else if lbl.contains("Spc") {
            [0.18, 0.08, 0.22, 0.94]
        } else {
            [0.09, 0.08, 0.12, 0.92]
        };
        ui.push_panel(draws, bx, 442.0, bw, 24.0, bg, col);
        Ui2dRenderer::push_text_shadow(draws, &assets.font_small, bx + 3.0, 448.0, 1.0, col, lbl);
    }

    // 3b. Right Top: Interactive 5-Zone Formation Mini-Wheel (`x = 346..520, y = 268..356`)
    ui.push_panel(draws, 346.0, 268.0, 174.0, 88.0, COL_PANEL_DARK, COL_BORDER);
    Ui2dRenderer::push_text_shadow(
        draws,
        &assets.font_small,
        352.0,
        271.0,
        1.0,
        COL_GOLD,
        "FORMATION (Click Zone)",
    );
    let active_zone = party
        .members
        .get(combat.active_hero)
        .map(|h| h.formation);
    let mini_zones = [
        (FormationZone::Front, 404.0, 285.0, 58.0, 21.0, "F"),
        (FormationZone::Left, 350.0, 308.0, 52.0, 21.0, "L"),
        (FormationZone::Center, 404.0, 308.0, 58.0, 21.0, "C"),
        (FormationZone::Right, 464.0, 308.0, 52.0, 21.0, "R"),
        (FormationZone::Rear, 404.0, 331.0, 58.0, 21.0, "B"),
    ];
    for (zone, zx, zy, zw, zh, tag) in mini_zones {
        let is_cur = active_zone == Some(zone);
        let nums: String = party
            .members
            .iter()
            .enumerate()
            .filter(|(_, m)| m.formation == zone)
            .map(|(idx, _)| char::from_digit((idx + 1) as u32, 10).unwrap_or('?'))
            .collect();
        let bg = if is_cur {
            [0.36, 0.28, 0.10, 0.90]
        } else {
            [0.08, 0.08, 0.12, 0.85]
        };
        let border = if is_cur { COL_GOLD } else { [0.42, 0.36, 0.24, 0.85] };
        ui.push_panel(draws, zx, zy, zw, zh, bg, border);
        let txt = if nums.is_empty() {
            format!("{tag}:-")
        } else {
            format!("{tag}:{nums}")
        };
        Ui2dRenderer::push_text_shadow(
            draws,
            &assets.font_small,
            zx + 4.0,
            zy + 5.0,
            1.0,
            if is_cur { COL_GOLD } else { COL_CREAM },
            &txt,
        );
    }

    // 3c. Right Bottom: Play-by-play Combat Log (`x = 346..520, y = 360..468`)
    ui.push_panel(draws, 346.0, 360.0, 174.0, 108.0, COL_PANEL_DARK, COL_BORDER);
    let tail_start = combat.log.len().saturating_sub(6);
    for (row, line) in combat.log[tail_start..].iter().enumerate() {
        let col = if line.contains("VICTORY") || line.contains("LEVEL UP") {
            COL_GREEN
        } else if line.contains("SLAIN") || line.contains("CRITS") {
            COL_GOLD
        } else if line.contains("UNCONSCIOUS") || line.contains("strikes") || line.contains("cannot reach") {
            COL_RED
        } else if line.starts_with("---") {
            COL_CYAN
        } else {
            COL_CREAM
        };
        Ui2dRenderer::push_text_shadow(
            draws,
            &assets.font_small,
            350.0,
            364.0 + (row as f32) * 16.5,
            1.0,
            col,
            &line.chars().take(25).collect::<String>(),
        );
    }
}

/// Renders the dedicated **5-Zone Party Formation Wheel Modal** (`Y` key anytime in 3D).
pub fn build_formation_modal<'a>(
    draws: &mut Vec<UiDrawCall<'a>>,
    ui: &'a Ui2dRenderer,
    assets: &'a RpgUiAssets,
    party: &Party,
    selected_slot: usize,
) {
    ui.push_panel(draws, 16.0, 36.0, 512.0, 428.0, COL_PANEL_DARK, COL_GOLD);
    Ui2dRenderer::push_text_shadow(
        draws,
        &assets.font_large,
        28.0,
        44.0,
        1.0,
        COL_GOLD,
        "PARTY FORMATION WHEEL (5 ZONES)",
    );
    Ui2dRenderer::push_text_shadow(
        draws,
        &assets.font_small,
        28.0,
        66.0,
        1.0,
        COL_CYAN,
        "1-6 Select Hero | Click Zone or W:Front A:Left D:Right S:Center X:Rear | Y/Esc Close",
    );

    let active_zone = party.members.get(selected_slot).map(|h| h.formation);
    let zones = [
        (
            FormationZone::Front,
            188.0,
            88.0,
            168.0,
            72.0,
            "FRONT [W]  (All Melee, Tank)",
        ),
        (
            FormationZone::Left,
            26.0,
            168.0,
            156.0,
            76.0,
            "LEFT [A] (+1 AC)",
        ),
        (
            FormationZone::Center,
            188.0,
            168.0,
            168.0,
            76.0,
            "CENTER [S] (+2 AC, Ext/Rng)",
        ),
        (
            FormationZone::Right,
            362.0,
            168.0,
            156.0,
            76.0,
            "RIGHT [D] (+1 AC)",
        ),
        (
            FormationZone::Rear,
            188.0,
            252.0,
            168.0,
            72.0,
            "REAR [X] (+4 AC, Screened)",
        ),
    ];

    for (zone, zx, zy, zw, zh, title) in zones {
        let is_cur = active_zone == Some(zone);
        let bg = if is_cur {
            [0.24, 0.18, 0.06, 0.92]
        } else {
            COL_PANEL_BG
        };
        let border = if is_cur { COL_GOLD } else { COL_BORDER };
        ui.push_panel(draws, zx, zy, zw, zh, bg, border);
        Ui2dRenderer::push_text_shadow(
            draws,
            &assets.font_small,
            zx + 6.0,
            zy + 5.0,
            1.0,
            if is_cur { COL_GOLD } else { COL_CYAN },
            title,
        );

        let occupants: Vec<(usize, &wiz8_rules::Character)> = party
            .members
            .iter()
            .enumerate()
            .filter(|(_, m)| m.formation == zone)
            .collect();
        if occupants.is_empty() {
            Ui2dRenderer::push_text_shadow(
                draws,
                &assets.font_small,
                zx + 8.0,
                zy + 28.0,
                1.0,
                COL_MUTED,
                "(Empty - Click to move)",
            );
        } else {
            for (row, (idx, hero)) in occupants.iter().take(3).enumerate() {
                let is_sel = *idx == selected_slot;
                let line = format!(
                    "{}{}. {} [{}]",
                    if is_sel { ">" } else { " " },
                    idx + 1,
                    hero.name.chars().take(9).collect::<String>(),
                    hero.equipment.weapon_range().tag()
                );
                Ui2dRenderer::push_text_shadow(
                    draws,
                    &assets.font_small,
                    zx + 6.0,
                    zy + 22.0 + (row as f32) * 16.0,
                    1.0,
                    if is_sel { COL_GOLD } else { COL_CREAM },
                    &line,
                );
            }
        }
    }

    // Bottom Tactical Guide & Selected Hero Reach Summary
    ui.push_panel(draws, 26.0, 334.0, 492.0, 118.0, COL_PANEL_BG, COL_BORDER);
    if let Some(hero) = party.members.get(selected_slot) {
        let wname = hero
            .equipment
            .weapon
            .as_ref()
            .map(|w| w.name.as_str())
            .unwrap_or("Unarmed");
        let hline = format!(
            "SELECTED: {}. {} ({}) | Zone: {} (+{} Cover AC) | Weapon: {} ({})",
            selected_slot + 1,
            hero.name,
            hero.profession.name(),
            hero.formation.label(),
            hero.formation.cover_ac_bonus(),
            wname,
            hero.equipment.weapon_range().label()
        );
        Ui2dRenderer::push_text_shadow(draws, &assets.font_small, 34.0, 344.0, 1.0, COL_GOLD, &hline);
    }
    let tips = [
        "- FRONT / LEFT / RIGHT: Strike Close enemies with Short Melee (MEL) & soak enemy attacks.",
        "- CENTER: Protected (+2 Cover AC). Extended Reach (EXT: Spears/Staves), Bows & Spells reach!",
        "- REAR: Screened from melee while Front/Flanks stand (+4 Cover AC). Ideal for Mages & Bows!",
        "- RANGED (RNG/THR) & SPELLS: Hit enemies at FAR & MID range before they close into melee!",
    ];
    for (i, t) in tips.iter().enumerate() {
        Ui2dRenderer::push_text_shadow(
            draws,
            &assets.font_small,
            34.0,
            368.0 + (i as f32) * 19.0,
            1.0,
            COL_CREAM,
            t,
        );
    }
}

/// Renders the **Cosmic Circle Campaign Victory Modal** when Nebdar / Ascension Peak is conquered!
pub fn build_campaign_victory_modal<'a>(
    draws: &mut Vec<UiDrawCall<'a>>,
    ui: &'a Ui2dRenderer,
    assets: &'a RpgUiAssets,
    party: &Party,
    journal: &QuestJournal,
) {
    ui.push_panel(draws, 28.0, 44.0, 488.0, 404.0, [0.04, 0.04, 0.08, 0.95], COL_GOLD);
    Ui2dRenderer::push_text_shadow(
        draws,
        &assets.font_large,
        74.0,
        58.0,
        1.0,
        COL_GOLD,
        "ASCENSION TO THE COSMIC CIRCLE!",
    );
    Ui2dRenderer::push_text_shadow(
        draws,
        &assets.font_small,
        52.0,
        88.0,
        1.0,
        COL_CYAN,
        "You have vanquished the Guardians of Dominus and claimed the Astral Dominae!",
    );

    let bosses_slain = [9101u32, 9102, 9103, 9104, 9105]
        .iter()
        .filter(|&&fid| journal.has_fact(fid))
        .count();
    let stats = format!(
        "Boss Trophies: {}/5  |  Story Facts: {}  |  Treasury: {}g",
        bosses_slain,
        journal.active_facts.len(),
        party.gold
    );
    Ui2dRenderer::push_text_shadow(draws, &assets.font_small, 52.0, 112.0, 1.0, COL_GREEN, &stats);

    // Heroic Party Hall of Fame
    ui.push_panel(draws, 42.0, 136.0, 460.0, 232.0, COL_PANEL_BG, COL_BORDER);
    Ui2dRenderer::push_text_shadow(
        draws,
        &assets.font_small,
        54.0,
        144.0,
        1.0,
        COL_GOLD,
        "CHAMPIONS OF THE COSMIC CIRCLE:",
    );
    for (i, h) in party.members.iter().enumerate() {
        let y = 166.0 + (i as f32) * 32.0;
        if let Some(port) = assets.portrait_for(h) {
            draws.push(UiDrawCall::sprite(port, 52.0, y, 24.0, 28.0));
        }
        let line = format!(
            "{}. {:<10} Lvl {:>2} {:<10} ({})  XP: {}",
            i + 1,
            h.name,
            h.level,
            h.profession.name(),
            h.race.name(),
            h.xp
        );
        Ui2dRenderer::push_text_shadow(draws, &assets.font_small, 84.0, y + 7.0, 1.0, COL_CREAM, &line);
    }

    ui.push_panel(draws, 116.0, 390.0, 312.0, 34.0, [0.10, 0.24, 0.14, 0.95], COL_GREEN);
    Ui2dRenderer::push_text_shadow(
        draws,
        &assets.font_small,
        136.0,
        401.0,
        1.0,
        COL_GREEN,
        "[Enter / Esc] Continue Exploring Dominus",
    );
}

/// Renders the **Alchemy, Gadgeteer Engineering & Hub Bank Stash** Workshop modal (`X` key).
/// `workshop_tab`: `0 = Alchemy`, `1 = Engineering & Weapon Coating`, `2 = Hub Bank Stash`.
pub fn build_alchemy_modal<'a>(
    draws: &mut Vec<UiDrawCall<'a>>,
    ui: &'a Ui2dRenderer,
    assets: &'a RpgUiAssets,
    party: &Party,
    selected_row: usize,
    workshop_tab: usize,
    selected_hero: usize,
) {
    ui.push_panel(draws, 16.0, 36.0, 512.0, 428.0, COL_PANEL_DARK, COL_GOLD);
    let hdr = format!(
        "WORKSHOP & HUB STASH  (Gold: {}g)   [Tab Switch Tab | 1-6 Hero | X/Esc Close]",
        party.gold
    );
    Ui2dRenderer::push_text_shadow(draws, &assets.font_small, 26.0, 44.0, 1.0, COL_GOLD, &hdr);

    // 3 clickable Tab Pills (`y = 60..80`)
    let tabs = ["[1] Alchemy Mixing", "[2] Engineering & Coat", "[3] Hub Bank Stash"];
    for (ti, lbl) in tabs.iter().enumerate() {
        let tx = 24.0 + (ti as f32) * 166.0;
        let active = ti == workshop_tab;
        ui.push_panel(
            draws,
            tx,
            60.0,
            160.0,
            20.0,
            if active { COL_HIGHLIGHT } else { COL_PANEL_BG },
            if active { COL_GOLD } else { COL_BORDER },
        );
        Ui2dRenderer::push_text_shadow(
            draws,
            &assets.font_small,
            tx + 8.0,
            65.0,
            1.0,
            if active { COL_GOLD } else { COL_CREAM },
            lbl,
        );
    }

    if workshop_tab == 1 {
        // Tab 1: Gadgeteer Engineering Blueprints (rows 0..5) + Alchemical Weapon Coating (rows 5..8)
        ui.push_panel(draws, 24.0, 84.0, 496.0, 180.0, COL_PANEL_BG, COL_BORDER);
        Ui2dRenderer::push_text_shadow(
            draws,
            &assets.font_small,
            32.0,
            90.0,
            1.0,
            COL_CYAN,
            "GADGETEER ENGINEERING BLUEPRINTS (Enter or Click to Assemble):",
        );
        for (i, &bp) in GadgetBlueprint::ALL.iter().enumerate() {
            let y = 108.0 + (i as f32) * 30.0;
            let sel = i == selected_row;
            if sel {
                draws.push(ui.rect(28.0, y - 2.0, 488.0, 27.0, COL_HIGHLIGHT));
            }
            let can = party.gold >= bp.cost_gold();
            let line1 = format!(
                "{} {:<22} {:>4}g  -  {}",
                if sel { ">" } else { " " },
                bp.name(),
                bp.cost_gold(),
                bp.summary().chars().take(30).collect::<String>()
            );
            Ui2dRenderer::push_text_shadow(
                draws,
                &assets.font_small,
                32.0,
                y + 4.0,
                1.0,
                if !can { COL_MUTED } else if sel { COL_GOLD } else { COL_CREAM },
                &line1,
            );
        }

        // Bottom panel: Alchemical Weapon Coating for selected hero (`1-6`)
        ui.push_panel(draws, 24.0, 270.0, 496.0, 184.0, COL_PANEL_BG, COL_BORDER);
        let h_desc = party
            .members
            .get(selected_hero)
            .map(|h| {
                let w = h
                    .equipment
                    .weapon
                    .as_ref()
                    .map(|w| w.name.as_str())
                    .unwrap_or("None");
                format!("WEAPON COATING FOR {} (Equipped: {w}):", h.name)
            })
            .unwrap_or_else(|| "WEAPON COATING:".to_string());
        Ui2dRenderer::push_text_shadow(draws, &assets.font_small, 32.0, 278.0, 1.0, COL_GOLD, &h_desc);
        for (i, &coat) in WeaponCoat::ALL.iter().enumerate() {
            let row_idx = GadgetBlueprint::ALL.len() + i;
            let y = 302.0 + (i as f32) * 38.0;
            let sel = row_idx == selected_row;
            if sel {
                draws.push(ui.rect(28.0, y - 2.0, 488.0, 32.0, COL_HIGHLIGHT));
            }
            let can = party.gold >= coat.cost_gold();
            let line = format!(
                "{} {:<16}  {}   [Enter / Click to Coat Weapon]",
                if sel { ">" } else { " " },
                coat.name(),
                coat.bonus_desc()
            );
            Ui2dRenderer::push_text_shadow(
                draws,
                &assets.font_small,
                32.0,
                y + 6.0,
                1.0,
                if !can { COL_MUTED } else if sel { COL_GREEN } else { COL_CREAM },
                &line,
            );
        }
        Ui2dRenderer::push_text_shadow(
            draws,
            &assets.font_small,
            32.0,
            432.0,
            1.0,
            COL_MUTED,
            "Press 1-6 to switch target hero before applying a permanent weapon coating!",
        );
        return;
    }

    if workshop_tab == 2 {
        // Tab 2: Persistent Arnika / Trynton Hub Bank Stash (`W8RS` v6)
        ui.push_panel(draws, 24.0, 84.0, 496.0, 184.0, COL_PANEL_BG, COL_BORDER);
        let shdr = format!(
            "PERSISTENT HUB BANK STASH ({} stored) — Enter / Click to WITHDRAW:",
            party.stash.len()
        );
        Ui2dRenderer::push_text_shadow(draws, &assets.font_small, 32.0, 90.0, 1.0, COL_GOLD, &shdr);
        if party.stash.is_empty() {
            Ui2dRenderer::push_text_shadow(
                draws,
                &assets.font_small,
                36.0,
                122.0,
                1.0,
                COL_MUTED,
                "(Stash is empty — press [D] to deposit top backpack item for safekeeping!)",
            );
        } else {
            for (i, it) in party.stash.iter().take(7).enumerate() {
                let y = 110.0 + (i as f32) * 21.0;
                let sel = i == selected_row;
                if sel {
                    draws.push(ui.rect(28.0, y - 2.0, 488.0, 18.0, COL_HIGHLIGHT));
                }
                let line = format!(
                    "{} {:<26}  {}  [WITHDRAW]",
                    if sel { ">" } else { " " },
                    it.display_name().chars().take(25).collect::<String>(),
                    it.display_stat_summary()
                );
                Ui2dRenderer::push_text_shadow(
                    draws,
                    &assets.font_small,
                    34.0,
                    y,
                    1.0,
                    if sel { COL_GREEN } else { COL_CREAM },
                    &line,
                );
            }
        }

        ui.push_panel(draws, 24.0, 274.0, 496.0, 180.0, COL_PANEL_BG, COL_BORDER);
        let bhdr = format!(
            "PARTY BACKPACK ({} items) — Press [D] or Click row to DEPOSIT into Stash:",
            party.backpack.len()
        );
        Ui2dRenderer::push_text_shadow(draws, &assets.font_small, 32.0, 282.0, 1.0, COL_CYAN, &bhdr);
        for (i, it) in party.backpack.iter().take(7).enumerate() {
            let y = 302.0 + (i as f32) * 21.0;
            let line = format!(
                "  {:<26}  {}  [DEPOSIT]",
                it.display_name().chars().take(25).collect::<String>(),
                it.display_stat_summary()
            );
            Ui2dRenderer::push_text_shadow(draws, &assets.font_small, 34.0, y, 1.0, COL_CREAM, &line);
        }
        return;
    }

    // Tab 0: Alchemy Mixing Bench (6 Recipes + Pack Reagents)
    ui.push_panel(draws, 24.0, 82.0, 496.0, 198.0, COL_PANEL_BG, COL_BORDER);
    let selected_recipe = selected_row;
    for (i, &recipe) in AlchemyRecipe::ALL.iter().enumerate() {
        let y = 88.0 + (i as f32) * 31.0;
        let sel = i == selected_recipe;
        let ready = can_mix_recipe(party, recipe);
        if sel {
            draws.push(ui.rect(28.0, y - 2.0, 488.0, 28.0, COL_HIGHLIGHT));
        }
        if let Some(icon) = assets.item_icon_for(recipe.name(), recipe.output_category()) {
            draws.push(UiDrawCall::sprite(icon, 32.0, y + 2.0, 20.0, 20.0));
        }
        let line1 = format!(
            "{} {}. {}",
            if sel { ">" } else { " " },
            i + 1,
            recipe.name()
        );
        Ui2dRenderer::push_text_shadow(
            draws,
            &assets.font_small,
            56.0,
            y,
            1.0,
            if sel { COL_GOLD } else { COL_CREAM },
            &line1,
        );
        let line2 = format!("      Needs: {}", recipe.ingredients_hint());
        Ui2dRenderer::push_text_shadow(draws, &assets.font_small, 56.0, y + 13.0, 1.0, COL_MUTED, &line2);

        let badge = if ready { "[MIX]" } else { "[NEED]" };
        let bcol = if ready { COL_GREEN } else { COL_MUTED };
        ui.push_panel(draws, 444.0, y + 2.0, 66.0, 22.0, COL_PANEL_DARK, bcol);
        Ui2dRenderer::push_text_shadow(draws, &assets.font_small, 454.0, y + 7.0, 1.0, bcol, badge);
    }

    // Bottom panel: Current Party Potions, Powders, Instruments, Gadgets, Bombs & Scrolls
    ui.push_panel(draws, 24.0, 286.0, 496.0, 168.0, COL_PANEL_BG, COL_BORDER);
    Ui2dRenderer::push_text_shadow(
        draws,
        &assets.font_small,
        32.0,
        294.0,
        1.0,
        COL_GOLD,
        "PACK REAGENTS, INSTRUMENTS, GADGETS, BOMBS & SCROLLS:",
    );
    let specials: Vec<&wiz8_rules::InventoryItem> = party
        .backpack
        .iter()
        .filter(|it| it.is_consumable_heal() || it.is_combat_special())
        .collect();
    if specials.is_empty() {
        Ui2dRenderer::push_text_shadow(
            draws,
            &assets.font_small,
            32.0,
            318.0,
            1.0,
            COL_MUTED,
            "(No reagents or specialty items — loot chests, win battles, or buy in Shop [J]!)",
        );
    } else {
        for (row, it) in specials.iter().take(7).enumerate() {
            let y = 312.0 + (row as f32) * 19.5;
            if let Some(icon) = assets.item_icon_for(&it.name, it.category) {
                draws.push(UiDrawCall::sprite(icon, 32.0, y - 1.0, 16.0, 16.0));
            }
            let line = format!(
                "{:<26}  {}",
                it.name.chars().take(25).collect::<String>(),
                it.stat_summary()
            );
            Ui2dRenderer::push_text_shadow(draws, &assets.font_small, 54.0, y, 1.0, COL_CREAM, &line);
        }
    }
}

/// Renders the 8-Slot Save/Load Manager (`F8` key).
pub fn build_save_manager_modal<'a>(
    draws: &mut Vec<UiDrawCall<'a>>,
    ui: &'a Ui2dRenderer,
    assets: &'a RpgUiAssets,
    slots: &[SaveSlotMeta],
    selected_slot: usize,
) {
    ui.push_panel(draws, 16.0, 36.0, 512.0, 428.0, COL_PANEL_DARK, COL_GOLD);
    Ui2dRenderer::push_text_shadow(
        draws,
        &assets.font_large,
        28.0,
        46.0,
        1.0,
        COL_GOLD,
        "SAVE / LOAD MANAGER (8 SLOTS)",
    );
    Ui2dRenderer::push_text_shadow(
        draws,
        &assets.font_small,
        28.0,
        68.0,
        1.0,
        COL_CYAN,
        "Up/Dn Select | S (or Click SAVE) Save Slot | L/Enter (or Click LOAD) Load | F8/Esc Close",
    );

    for (i, meta) in slots.iter().enumerate() {
        let y = 92.0 + (i as f32) * 42.0;
        let sel = i == selected_slot;
        let bg = if sel {
            COL_HIGHLIGHT
        } else {
            [0.07, 0.07, 0.10, 0.85]
        };
        let border = if sel { COL_GOLD } else { COL_BORDER };
        ui.push_panel(draws, 26.0, y, 492.0, 36.0, bg, border);

        let desc = if meta.exists {
            format!(
                "Slot {}: {} | {} Lvl {} | {}g | {} Facts",
                meta.slot, meta.level_label, meta.leader_name, meta.avg_level, meta.gold, meta.facts_count
            )
        } else {
            format!("Slot {}: [Empty Slot]", meta.slot)
        };
        Ui2dRenderer::push_text_shadow(
            draws,
            &assets.font_small,
            34.0,
            y + 11.0,
            1.0,
            if meta.exists { COL_CREAM } else { COL_MUTED },
            &desc.chars().take(46).collect::<String>(),
        );

        // Clickable [SAVE] (`x=396..450`) and [LOAD] (`x=456..512`) buttons
        ui.push_panel(draws, 396.0, y + 6.0, 54.0, 24.0, [0.10, 0.24, 0.14, 0.94], COL_GREEN);
        Ui2dRenderer::push_text_shadow(draws, &assets.font_small, 405.0, y + 12.0, 1.0, COL_GREEN, "SAVE");

        let load_col = if meta.exists { COL_GOLD } else { COL_MUTED };
        ui.push_panel(draws, 456.0, y + 6.0, 54.0, 24.0, [0.14, 0.12, 0.08, 0.94], load_col);
        Ui2dRenderer::push_text_shadow(draws, &assets.font_small, 465.0, y + 12.0, 1.0, load_col, "LOAD");
    }

    Ui2dRenderer::push_text_shadow(
        draws,
        &assets.font_small,
        28.0,
        438.0,
        1.0,
        COL_MUTED,
        "Saves are stored in saves/slot1.w8s .. saves/slot8.w8s (W8RS v4 format).",
    );
}

/// Renders the Quest Journal, Faction Diplomacy Ledger & `FACT.DBS` Story Flags (`L` key).
pub fn build_quest_journal_modal<'a>(
    draws: &mut Vec<UiDrawCall<'a>>,
    ui: &'a Ui2dRenderer,
    assets: &'a RpgUiAssets,
    journal: &QuestJournal,
    factions: &FactionLedger,
) {
    ui.push_panel(draws, 16.0, 36.0, 512.0, 428.0, COL_PANEL_DARK, COL_GOLD);
    let quests = journal.quests();
    let done_cnt = quests.iter().filter(|(_, s)| *s == QuestStatus::Completed).count();
    let hdr = format!(
        "QUEST JOURNAL, FACTIONS & FACT.DBS ({}/{} Complete, {} Facts)  [L/Esc Close]",
        done_cnt,
        quests.len(),
        journal.active_facts.len()
    );
    Ui2dRenderer::push_text_shadow(draws, &assets.font_small, 26.0, 46.0, 1.0, COL_GOLD, &hdr);

    // Quest list (compact rows so Story Quests + Boss Trophies all fit cleanly!)
    ui.push_panel(draws, 24.0, 66.0, 496.0, 272.0, COL_PANEL_BG, COL_BORDER);
    for (i, (q, status)) in quests.iter().take(11).enumerate() {
        let y = 70.0 + (i as f32) * 23.6;
        let (badge, col) = match status {
            QuestStatus::Completed => ("[DONE]", COL_GREEN),
            QuestStatus::Active => ("[OPEN]", COL_GOLD),
        };
        let line1 = format!("{badge} {} ({})", q.title, q.zone);
        Ui2dRenderer::push_text_shadow(draws, &assets.font_small, 32.0, y, 1.0, col, &line1);
        let line2 = format!("       {}", q.objective.chars().take(58).collect::<String>());
        Ui2dRenderer::push_text_shadow(
            draws,
            &assets.font_small,
            32.0,
            y + 11.0,
            1.0,
            if *status == QuestStatus::Completed {
                COL_MUTED
            } else {
                COL_CREAM
            },
            &line2,
        );
    }

    // Bottom-left: Faction Diplomacy Ledger (all 5 Dominus factions)
    ui.push_panel(draws, 24.0, 344.0, 244.0, 110.0, COL_PANEL_BG, COL_BORDER);
    Ui2dRenderer::push_text_shadow(
        draws,
        &assets.font_small,
        32.0,
        351.0,
        1.0,
        COL_GOLD,
        "FACTION DIPLOMACY:",
    );
    for (i, &f) in Faction::ALL.iter().enumerate() {
        let y = 368.0 + (i as f32) * 16.5;
        let sc = factions.score(f);
        let st = factions.standing(f);
        let col = match st {
            Standing::Allied | Standing::Friendly => COL_GREEN,
            Standing::Neutral => COL_CREAM,
            Standing::Wary | Standing::Hostile => COL_RED,
        };
        let line = format!("{:<9} {:>+4} [{}]", f.name(), sc, st.label());
        Ui2dRenderer::push_text_shadow(draws, &assets.font_small, 32.0, y, 1.0, col, &line);
    }

    // Bottom-right: Recent FACT.DBS live flags
    ui.push_panel(draws, 274.0, 344.0, 246.0, 110.0, COL_PANEL_BG, COL_BORDER);
    Ui2dRenderer::push_text_shadow(
        draws,
        &assets.font_small,
        282.0,
        351.0,
        1.0,
        COL_CYAN,
        "TRIGGERED FACT.DBS FLAGS:",
    );
    if journal.fact_log.is_empty() {
        Ui2dRenderer::push_text_shadow(
            draws,
            &assets.font_small,
            282.0,
            374.0,
            1.0,
            COL_MUTED,
            "(Talk to NPCs, loot & slay!)",
        );
    } else {
        let tail = journal.fact_log.len().saturating_sub(5);
        for (row, (fid, fname)) in journal.fact_log[tail..].iter().enumerate() {
            let short: String = fname.chars().take(24).collect();
            let line = format!("#{:<4} {short}", fid);
            Ui2dRenderer::push_text_shadow(
                draws,
                &assets.font_small,
                282.0,
                368.0 + (row as f32) * 16.5,
                1.0,
                COL_GREEN,
                &line,
            );
        }
    }
}

/// Renders the classic Wizardry 8 Locks & Traps Tumbler Mini-Game (`WorldOverlay::Lockpick`).
pub fn build_lockpick_modal<'a>(
    draws: &mut Vec<UiDrawCall<'a>>,
    ui: &'a Ui2dRenderer,
    assets: &'a RpgUiAssets,
    party: &Party,
    lock: &LockpickState,
) {
    ui.push_panel(draws, 56.0, 74.0, 432.0, 336.0, COL_PANEL_DARK, COL_GOLD);
    let kind = if lock.is_door { "LOCKED DOOR" } else { "LOCKED CONTAINER" };
    let hdr = format!("{kind}: {}", lock.target_name);
    Ui2dRenderer::push_text_shadow(draws, &assets.font_large, 72.0, 86.0, 1.0, COL_GOLD, &hdr);

    let picker_name = party
        .members
        .get(lock.picker_idx)
        .map(|h| h.name.as_str())
        .unwrap_or("Hero");
    let info = format!(
        "Picker: {} (Skill {}) | Difficulty: {} | Attempts: {}",
        picker_name, lock.picker_skill, lock.difficulty, lock.attempts_left
    );
    Ui2dRenderer::push_text_shadow(draws, &assets.font_small, 72.0, 114.0, 1.0, COL_CREAM, &info);

    let (trap_col, trap_txt) = if !lock.trap_inspected {
        (
            COL_GOLD,
            "Trap: ??? (Uninspected — Press I or click [Inspect] for +8 Disarm!)".to_string(),
        )
    } else if lock.trap_disarmed {
        (COL_GREEN, format!("Trap: {} (SAFE / DISARMED)", lock.trap.label()))
    } else {
        (
            COL_RED,
            format!("Trap: {} — ARMED! ({})", lock.trap.label(), lock.trap.danger_hint()),
        )
    };
    Ui2dRenderer::push_text_shadow(draws, &assets.font_small, 72.0, 134.0, 1.0, trap_col, &trap_txt);

    // Visual Brass Tumbler Cylinder
    ui.push_panel(draws, 72.0, 158.0, 400.0, 134.0, [0.06, 0.05, 0.04, 0.94], COL_BORDER);
    // Shear line across cylinder
    draws.push(ui.rect(82.0, 212.0, 380.0, 2.0, COL_CYAN));

    let n = lock.pins_set.len().max(1);
    let spacing = 360.0 / (n as f32);
    for (i, &is_set) in lock.pins_set.iter().enumerate() {
        let px = 92.0 + (i as f32) * spacing + spacing * 0.25;
        let pw = (spacing * 0.48).clamp(28.0, 56.0);
        // Pin housing slot
        draws.push(ui.rect(px - 3.0, 170.0, pw + 6.0, 102.0, [0.12, 0.10, 0.09, 0.95]));
        // Brass tumbler pin shifts up to shear line when set!
        let pin_y = if is_set { 176.0 } else { 216.0 };
        let pin_col = if is_set {
            [0.32, 0.88, 0.44, 1.0]
        } else {
            [0.86, 0.68, 0.28, 1.0]
        };
        draws.push(ui.rect(px, pin_y, pw, 48.0, pin_col));
        let lbl = format!("[{}]", i + 1);
        Ui2dRenderer::push_text_shadow(
            draws,
            &assets.font_small,
            px + pw * 0.5 - 8.0,
            274.0,
            1.0,
            if is_set { COL_GREEN } else { COL_GOLD },
            &lbl,
        );
    }

    // Status feedback line
    ui.push_panel(draws, 72.0, 300.0, 400.0, 44.0, COL_PANEL_BG, COL_BORDER);
    let wrapped = wrap_text(&lock.status_msg, 52);
    for (i, line) in wrapped.iter().take(2).enumerate() {
        Ui2dRenderer::push_text_shadow(
            draws,
            &assets.font_small,
            82.0,
            308.0 + (i as f32) * 16.0,
            1.0,
            if lock.outcome == LockpickOutcome::Unlocked {
                COL_GREEN
            } else {
                COL_CREAM
            },
            line,
        );
    }

    // Clickable action buttons (`y = 354..380`): [I] Inspect | [D] Disarm | [X] Force | [Esc] Leave
    if lock.outcome == LockpickOutcome::Unlocked {
        ui.push_panel(draws, 136.0, 354.0, 272.0, 26.0, [0.10, 0.26, 0.14, 0.94], COL_GREEN);
        Ui2dRenderer::push_text_shadow(
            draws,
            &assets.font_small,
            154.0,
            361.0,
            1.0,
            COL_GREEN,
            "UNLOCKED! Press Enter or Space to open!",
        );
    } else {
        ui.push_panel(draws, 72.0, 354.0, 96.0, 26.0, COL_PANEL_BG, COL_CYAN);
        Ui2dRenderer::push_text_shadow(draws, &assets.font_small, 82.0, 361.0, 1.0, COL_CYAN, "[I] Inspect");
        ui.push_panel(draws, 174.0, 354.0, 96.0, 26.0, COL_PANEL_BG, COL_GREEN);
        Ui2dRenderer::push_text_shadow(draws, &assets.font_small, 185.0, 361.0, 1.0, COL_GREEN, "[D] Disarm");
        ui.push_panel(draws, 276.0, 354.0, 96.0, 26.0, COL_PANEL_BG, COL_GOLD);
        Ui2dRenderer::push_text_shadow(draws, &assets.font_small, 290.0, 361.0, 1.0, COL_GOLD, "[X] Force");
        ui.push_panel(draws, 378.0, 354.0, 94.0, 26.0, COL_PANEL_BG, COL_MUTED);
        Ui2dRenderer::push_text_shadow(draws, &assets.font_small, 392.0, 361.0, 1.0, COL_MUTED, "[Esc] Exit");
    }
    Ui2dRenderer::push_text_shadow(
        draws,
        &assets.font_small,
        72.0,
        388.0,
        1.0,
        COL_MUTED,
        "Keys 1-5 or click brass tumblers to set pins!",
    );
}

/// Renders the **Camp & Rest** modal (`R` key or `[Rst]` Action Dock button) with Zone Safety & Ambush Risk.
pub fn build_camp_modal<'a>(
    draws: &mut Vec<UiDrawCall<'a>>,
    ui: &'a Ui2dRenderer,
    assets: &'a RpgUiAssets,
    party: &Party,
    safety: ZoneSafety,
    time_label: &str,
    nearest_enemy_dist: Option<f32>,
    selected_row: usize,
) {
    ui.push_panel(draws, 46.0, 68.0, 452.0, 336.0, COL_PANEL_DARK, COL_GOLD);
    Ui2dRenderer::push_text_shadow(
        draws,
        &assets.font_large,
        152.0,
        80.0,
        1.0,
        COL_GOLD,
        "MAKE CAMP & REST",
    );

    let (safe_col, safe_txt) = match safety {
        ZoneSafety::SafeHaven => (COL_GREEN, safety.label()),
        ZoneSafety::Wilderness => (COL_GOLD, safety.label()),
        ZoneSafety::HostileDungeon => (COL_RED, safety.label()),
    };
    let meta = format!("Zone: {safe_txt}   |   Sky: {time_label}");
    Ui2dRenderer::push_text_shadow(draws, &assets.font_small, 62.0, 110.0, 1.0, safe_col, &meta);

    // Party status summary box
    let total_hp: i32 = party.members.iter().map(|m| m.hp).sum();
    let max_hp: i32 = party.members.iter().map(|m| m.max_hp).sum();
    let total_sp: i32 = party.members.iter().map(|m| m.sp).sum();
    let max_sp: i32 = party.members.iter().map(|m| m.max_sp).sum();
    let total_stam: i32 = party.members.iter().map(|m| m.stamina).sum();
    let max_stam: i32 = party.members.iter().map(|m| m.max_stamina).sum();
    ui.push_panel(draws, 62.0, 132.0, 420.0, 44.0, COL_PANEL_BG, COL_BORDER);
    let summary = format!(
        "Party Vitals:  HP {total_hp}/{max_hp}   |   SP {total_sp}/{max_sp}   |   Stam {total_stam}/{max_stam}"
    );
    Ui2dRenderer::push_text_shadow(draws, &assets.font_small, 72.0, 140.0, 1.0, COL_CREAM, &summary);
    let prox_note = match nearest_enemy_dist {
        Some(d) if d < 1800.0 => "Warning: Hostiles very close! Ambush chance elevated (+22%).",
        Some(d) if d < 3600.0 => "Caution: Wandering enemies detected nearby (+10% ambush).",
        _ => "Perimeter quiet — standard zone ambush risk applies.",
    };
    Ui2dRenderer::push_text_shadow(draws, &assets.font_small, 72.0, 158.0, 1.0, COL_MUTED, prox_note);

    // 3 Camp Duration Options (`y = 188..326`)
    for (i, &dur) in CampDuration::ALL.iter().enumerate() {
        let y = 188.0 + (i as f32) * 48.0;
        let sel = i == selected_row;
        let chance = compute_ambush_chance_pct(safety, dur, nearest_enemy_dist);
        let bg = if sel { COL_HIGHLIGHT } else { [0.06, 0.06, 0.10, 0.88] };
        let border = if sel { COL_GOLD } else { COL_BORDER };
        ui.push_panel(draws, 62.0, y, 420.0, 40.0, bg, border);
        let line1 = format!("[{}] {}", i + 1, dur.label());
        Ui2dRenderer::push_text_shadow(
            draws,
            &assets.font_small,
            72.0,
            y + 6.0,
            1.0,
            if sel { COL_GOLD } else { COL_CREAM },
            &line1,
        );
        let risk_col = if chance == 0 {
            COL_GREEN
        } else if chance <= 25 {
            COL_GOLD
        } else {
            COL_RED
        };
        let line2 = format!("    Estimated Ambush Risk: {chance}%");
        Ui2dRenderer::push_text_shadow(draws, &assets.font_small, 72.0, y + 22.0, 1.0, risk_col, &line2);
    }

    // Footer button: Break Camp
    ui.push_panel(draws, 182.0, 344.0, 180.0, 26.0, COL_PANEL_BG, COL_BORDER);
    Ui2dRenderer::push_text_shadow(
        draws,
        &assets.font_small,
        208.0,
        351.0,
        1.0,
        COL_CREAM,
        "[Esc] Break Camp",
    );
    Ui2dRenderer::push_text_shadow(
        draws,
        &assets.font_small,
        62.0,
        380.0,
        1.0,
        COL_CYAN,
        "Press 1-3, Enter, or Click a camp option to rest!",
    );
}

/// Hit-tests the Camp & Rest modal: returns `Some(Some(dur))` for a rest option, `Some(None)` for Break Camp.
pub fn hit_test_camp_modal(vx: f32, vy: f32) -> Option<Option<CampDuration>> {
    if (62.0..=482.0).contains(&vx) && (188.0..=332.0).contains(&vy) {
        let idx = ((vy - 188.0) / 48.0) as usize;
        return CampDuration::ALL.get(idx).copied().map(Some);
    }
    if (182.0..=362.0).contains(&vx) && (344.0..=370.0).contains(&vy) {
        return Some(None);
    }
    None
}

/// Renders the Skills & Manual Level-Up Point Allocation modal (`Z` key -> `WorldOverlay::Skills`).
pub fn build_skills_levelup_modal<'a>(
    draws: &mut Vec<UiDrawCall<'a>>,
    ui: &'a Ui2dRenderer,
    assets: &'a RpgUiAssets,
    party: &Party,
    selected_slot: usize,
    selected_row: usize,
) {
    ui.push_panel(draws, 16.0, 36.0, 512.0, 428.0, COL_PANEL_DARK, COL_GOLD);
    Ui2dRenderer::push_text_shadow(
        draws,
        &assets.font_small,
        26.0,
        46.0,
        1.0,
        COL_GOLD,
        "SKILLS & LEVEL-UP SHEET  [1-6 Hero | Up/Dn Select | Enter/Click +1 | Z/Esc Close]",
    );

    let Some(hero) = party.members.get(selected_slot) else {
        return;
    };

    // Hero summary header
    ui.push_panel(draws, 24.0, 66.0, 496.0, 54.0, COL_PANEL_BG, COL_BORDER);
    let title = format!(
        "{} - Lvl {} {} {}   XP: {}/{}",
        hero.name,
        hero.level,
        hero.race.name(),
        hero.profession.name(),
        hero.xp,
        hero.next_level_xp()
    );
    Ui2dRenderer::push_text_shadow(draws, &assets.font_large, 34.0, 72.0, 1.0, COL_CREAM, &title);
    let pts = format!(
        "Unspent Attribute Pts: {}   |   Unspent Skill Pts: {}   |   School: {}",
        hero.bonus_points,
        hero.skill_points,
        hero.profession.spell_school().label()
    );
    Ui2dRenderer::push_text_shadow(
        draws,
        &assets.font_small,
        34.0,
        98.0,
        1.0,
        if hero.bonus_points > 0 || hero.skill_points > 0 {
            COL_GREEN
        } else {
            COL_CYAN
        },
        &pts,
    );

    // Left panel: Attributes (rows 0..7)
    ui.push_panel(draws, 24.0, 128.0, 224.0, 294.0, COL_PANEL_BG, COL_BORDER);
    Ui2dRenderer::push_text_shadow(
        draws,
        &assets.font_small,
        34.0,
        136.0,
        1.0,
        COL_GOLD,
        "ATTRIBUTES (+1 per pt)",
    );
    for (i, &kind) in AttributeKind::ALL.iter().enumerate() {
        let y = 160.0 + (i as f32) * 26.0;
        let sel = selected_row == i;
        if sel {
            draws.push(ui.rect(28.0, y - 3.0, 216.0, 21.0, COL_HIGHLIGHT));
        }
        let val = hero.attributes.get(kind);
        let mark = if sel { ">" } else { " " };
        let line = format!("{mark} {:<13} {:>3}", kind.label(), val);
        Ui2dRenderer::push_text_shadow(
            draws,
            &assets.font_small,
            32.0,
            y,
            1.0,
            if sel { COL_GOLD } else { COL_CREAM },
            &line,
        );
    }

    // Right panel: Skills (rows 7..15)
    ui.push_panel(draws, 256.0, 128.0, 264.0, 294.0, COL_PANEL_BG, COL_BORDER);
    Ui2dRenderer::push_text_shadow(
        draws,
        &assets.font_small,
        266.0,
        136.0,
        1.0,
        COL_GOLD,
        "SKILLS (Practice + Level-Up)",
    );
    for (i, &kind) in SkillKind::ALL.iter().enumerate() {
        let row_idx = 7 + i;
        let y = 160.0 + (i as f32) * 26.0;
        let sel = selected_row == row_idx;
        if sel {
            draws.push(ui.rect(260.0, y - 3.0, 256.0, 21.0, COL_HIGHLIGHT));
        }
        let val = hero.skills.get(kind);
        let mark = if sel { ">" } else { " " };
        let line = format!("{mark} {:<15} {:>3}/100", kind.label(), val);
        Ui2dRenderer::push_text_shadow(
            draws,
            &assets.font_small,
            264.0,
            y,
            1.0,
            if sel { COL_GREEN } else { COL_CREAM },
            &line,
        );
    }

    // Classic Wizardry 8 Multi-Classing (Class Switching) clickable footer bar (`y = 428..454`)
    let eligible = hero.eligible_class_switches();
    if let Some(&next_prof) = eligible.first() {
        ui.push_panel(draws, 24.0, 428.0, 496.0, 26.0, [0.10, 0.14, 0.24, 0.94], COL_CYAN);
        let mc_txt = format!(
            "[C] MULTI-CLASS -> {} ({} eligible classes — keeps skills & HP/SP!)",
            next_prof.name(),
            eligible.len()
        );
        Ui2dRenderer::push_text_shadow(draws, &assets.font_small, 34.0, 435.0, 1.0, COL_CYAN, &mc_txt);
    } else {
        Ui2dRenderer::push_text_shadow(
            draws,
            &assets.font_small,
            26.0,
            434.0,
            1.0,
            COL_MUTED,
            "Raise Attributes to unlock Wizardry 8 Multi-Classing ([C] Class Switch)!",
        );
    }
}
