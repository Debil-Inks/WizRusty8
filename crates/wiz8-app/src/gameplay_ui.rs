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
use wiz8_rules::{CombatOutcome, CombatSpell, CombatState, EquipmentSlot, Party};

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
        ui.push_panel(draws, 84.0, 444.0, 380.0, 26.0, COL_PANEL_DARK, COL_GOLD);
        Ui2dRenderer::push_text_shadow(draws, &assets.font_small, 96.0, 451.0, 1.0, COL_GOLD, prompt);
    }
}

/// Renders the interactive Party Inventory & Equipment modal (`E` key).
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
        "INVENTORY & EQUIPMENT - Gold: {}g   [1-6 Hero | Up/Dn | Enter Equip/Use | E close]",
        party.gold
    );
    Ui2dRenderer::push_text_shadow(draws, &assets.font_small, 26.0, 46.0, 1.0, COL_GOLD, &title);

    if let Some(hero) = party.members.get(state.selected_slot) {
        ui.push_panel(draws, 26.0, 66.0, 492.0, 108.0, COL_PANEL_BG, COL_BORDER);
        if let Some(port) = assets.portrait_for(hero) {
            draws.push(UiDrawCall::sprite(port, 34.0, 74.0, 74.0, 92.0));
        }
        let (dmin, dmax) = hero.equipment.weapon_damage();
        let hdr = format!(
            "{} (Lvl {} {})  AC: {}   ATK: {}-{}   XP: {}/{}",
            hero.name,
            hero.level,
            hero.profession.name(),
            hero.armor_class(),
            dmin,
            dmax,
            hero.xp,
            hero.next_level_xp()
        );
        Ui2dRenderer::push_text_shadow(draws, &assets.font_small, 118.0, 74.0, 1.0, COL_GOLD, &hdr);

        for (i, slot) in [
            EquipmentSlot::Weapon,
            EquipmentSlot::Offhand,
            EquipmentSlot::Armor,
        ]
        .iter()
        .enumerate()
        {
            let y = 96.0 + (i as f32) * 22.0;
            let desc = match hero.equipment.get(*slot) {
                Some(it) => format!("{:<10}: {:<22} ({})", slot.label(), it.name, it.stat_summary()),
                None => format!("{:<10}: [Empty]", slot.label()),
            };
            Ui2dRenderer::push_text_shadow(draws, &assets.font_small, 118.0, y, 1.0, COL_CREAM, &desc);
        }
    }

    // Party backpack list
    ui.push_panel(draws, 26.0, 182.0, 492.0, 270.0, COL_PANEL_BG, COL_BORDER);
    let bp_hdr = format!("PARTY BACKPACK ({} items) - Press Enter to Equip or Drink", party.backpack.len());
    Ui2dRenderer::push_text_shadow(draws, &assets.font_small, 36.0, 190.0, 1.0, COL_CYAN, &bp_hdr);

    if party.backpack.is_empty() {
        Ui2dRenderer::push_text_shadow(
            draws,
            &assets.font_small,
            36.0,
            218.0,
            1.0,
            COL_MUTED,
            "(Backpack is empty - open chests or defeat monsters for loot!)",
        );
    } else {
        let page = 11usize;
        let scroll = selected_bp_idx.saturating_sub(page - 1);
        let end = (scroll + page).min(party.backpack.len());
        for (row, idx) in (scroll..end).enumerate() {
            let it = &party.backpack[idx];
            let y = 212.0 + (row as f32) * 21.0;
            let sel = idx == selected_bp_idx;
            if sel {
                draws.push(ui.rect(32.0, y - 2.0, 480.0, 18.0, COL_HIGHLIGHT));
            }
            let prefix = if sel { ">" } else { " " };
            let action_hint = if it.is_consumable_heal() {
                "USE"
            } else if it.target_slot().is_some() {
                "EQUIP"
            } else {
                "ITEM"
            };
            let line = format!(
                "{prefix} {:<26} {:<14} {:>5}g   [{}]",
                it.name.chars().take(25).collect::<String>(),
                it.stat_summary(),
                it.price,
                action_hint
            );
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

/// Renders the authentic `.NSF` NPC Dialogue conversation overlay (`T` or `[F]` near NPC).
pub fn build_dialogue_modal<'a>(
    draws: &mut Vec<UiDrawCall<'a>>,
    ui: &'a Ui2dRenderer,
    assets: &'a RpgUiAssets,
    dlg: &DialogueSession,
    total_npcs: usize,
) {
    ui.push_panel(draws, 16.0, 36.0, 512.0, 428.0, COL_PANEL_DARK, COL_GOLD);
    let title = format!(
        "NPC DIALOGUE: {} ({}/{})  [Left/Right NPC | S Shop | Esc Close]",
        dlg.npc_name,
        dlg.npc_list_idx + 1,
        total_npcs.max(1)
    );
    Ui2dRenderer::push_text_shadow(draws, &assets.font_small, 26.0, 46.0, 1.0, COL_GOLD, &title);

    // Speech box (top half)
    ui.push_panel(draws, 26.0, 68.0, 492.0, 152.0, COL_PANEL_BG, COL_BORDER);
    let wrapped = wrap_text(&dlg.current_reply, 62);
    for (i, line) in wrapped.iter().take(8).enumerate() {
        Ui2dRenderer::push_text_shadow(
            draws,
            &assets.font_small,
            36.0,
            78.0 + (i as f32) * 17.0,
            1.0,
            COL_CREAM,
            line,
        );
    }

    // Topic list (bottom half)
    ui.push_panel(draws, 26.0, 228.0, 492.0, 224.0, COL_PANEL_BG, COL_BORDER);
    let topic_hdr = format!(
        "ASK ABOUT TOPIC ({} topics in {}.NSF) - Up/Down select, Enter ask:",
        dlg.script.topics.len(),
        dlg.script.npc_key
    );
    Ui2dRenderer::push_text_shadow(draws, &assets.font_small, 36.0, 236.0, 1.0, COL_CYAN, &topic_hdr);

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

/// Renders the Phase-Based Turn Combat overlay over the live 3D arena!
pub fn build_combat_modal<'a>(
    draws: &mut Vec<UiDrawCall<'a>>,
    ui: &'a Ui2dRenderer,
    assets: &'a RpgUiAssets,
    party: &Party,
    combat: &CombatState,
) {
    ui.push_panel(draws, 14.0, 34.0, 516.0, 434.0, [0.05, 0.03, 0.04, 0.90], COL_RED);

    let hdr = match combat.outcome {
        CombatOutcome::Ongoing => format!(
            "PHASE COMBAT - ROUND {}   [Enter: Execute Round | Tab: Target]",
            combat.round
        ),
        CombatOutcome::Victory {
            xp_each,
            gold_found,
            leveled_up,
        } => format!(
            "VICTORY! +{xp_each} XP each, +{gold_found}g{}  [Press Enter to Continue]",
            if leveled_up { " - LEVEL UP!" } else { "" }
        ),
        CombatOutcome::Fled => "RETREATED FROM COMBAT  [Press Enter to Continue]".to_string(),
        CombatOutcome::Defeat => "PARTY DEFEATED  [Press Enter to Rally & Rest]".to_string(),
    };
    Ui2dRenderer::push_text_shadow(
        draws,
        &assets.font_small,
        24.0,
        44.0,
        1.0,
        if matches!(combat.outcome, CombatOutcome::Victory { .. }) {
            COL_GREEN
        } else {
            COL_GOLD
        },
        &hdr,
    );

    // 1. Enemies box
    ui.push_panel(draws, 24.0, 64.0, 496.0, 82.0, COL_PANEL_BG, COL_BORDER);
    Ui2dRenderer::push_text_shadow(draws, &assets.font_small, 32.0, 70.0, 1.0, COL_RED, "HOSTILES:");
    for (i, e) in combat.enemies.iter().take(3).enumerate() {
        let y = 86.0 + (i as f32) * 19.0;
        let is_target = i == combat.selected_target && e.is_alive();
        if is_target {
            draws.push(ui.rect(30.0, y - 2.0, 484.0, 17.0, [0.45, 0.12, 0.12, 0.65]));
        }
        let marker = if is_target { ">" } else { " " };
        let status = if e.is_alive() {
            format!("HP {:>3}/{:<3}  AC {:>2}", e.hp, e.max_hp, e.armor_class)
        } else {
            "SLAIN".to_string()
        };
        let row = format!("{marker} #{}: {:<26} {}", i + 1, e.name, status);
        Ui2dRenderer::push_text_shadow(
            draws,
            &assets.font_small,
            34.0,
            y,
            1.0,
            if e.is_alive() { COL_CREAM } else { COL_MUTED },
            &row,
        );
        // Enemy HP bar on right
        if e.is_alive() {
            let frac = (e.hp as f32 / e.max_hp.max(1) as f32).clamp(0.0, 1.0);
            draws.push(ui.rect(404.0, y + 3.0, 102.0, 7.0, [0.22, 0.06, 0.06, 0.95]));
            draws.push(ui.rect(404.0, y + 3.0, 102.0 * frac, 7.0, [0.90, 0.24, 0.24, 0.95]));
        }
    }

    // 2. Party Action Planner
    ui.push_panel(draws, 24.0, 152.0, 496.0, 146.0, COL_PANEL_BG, COL_BORDER);
    let planner_hdr = if let Some(h) = party.members.get(combat.active_hero) {
        let atk_sp = CombatSpell::default_offensive_for(h.profession.spell_school())
            .map(|s| format!("{}({}SP)", s.name(), s.sp_cost()))
            .unwrap_or_else(|| "-".to_string());
        let sup_sp = CombatSpell::default_support_for(h.profession.spell_school())
            .map(|s| format!("{}({}SP)", s.name(), s.sp_cost()))
            .unwrap_or_else(|| "-".to_string());
        format!("PLAN [{}]: A Atk | S {} | D {} | V Def | Q Pot | L Flee", h.name, atk_sp, sup_sp)
    } else {
        "PARTY ORDERS:".to_string()
    };
    Ui2dRenderer::push_text_shadow(draws, &assets.font_small, 32.0, 158.0, 1.0, COL_CYAN, &planner_hdr);

    for (i, hero) in party.members.iter().enumerate() {
        let y = 176.0 + (i as f32) * 19.5;
        let sel = i == combat.active_hero && combat.outcome == CombatOutcome::Ongoing;
        if sel {
            draws.push(ui.rect(30.0, y - 2.0, 484.0, 17.0, COL_HIGHLIGHT));
        }
        let act = if hero.hp <= 0 {
            "UNCONSCIOUS".to_string()
        } else {
            combat
                .planned
                .get(i)
                .map(|a| a.short_label())
                .unwrap_or_default()
        };
        let row = format!(
            "{} {}. {:<10} HP {:>3}/{:<3} SP {:>2}/{:<2} -> {}",
            if sel { ">" } else { " " },
            i + 1,
            hero.name,
            hero.hp,
            hero.max_hp,
            hero.sp,
            hero.max_sp,
            act
        );
        Ui2dRenderer::push_text_shadow(
            draws,
            &assets.font_small,
            32.0,
            y,
            1.0,
            if hero.hp <= 0 {
                COL_RED
            } else if sel {
                COL_GOLD
            } else {
                COL_CREAM
            },
            &row,
        );
    }

    // 3. Play-by-play Combat Log (bottom)
    ui.push_panel(draws, 24.0, 304.0, 496.0, 154.0, COL_PANEL_DARK, COL_BORDER);
    Ui2dRenderer::push_text_shadow(draws, &assets.font_small, 32.0, 310.0, 1.0, COL_GOLD, "COMBAT LOG:");
    let tail_start = combat.log.len().saturating_sub(8);
    for (row, line) in combat.log[tail_start..].iter().enumerate() {
        let col = if line.contains("VICTORY") || line.contains("LEVEL UP") {
            COL_GREEN
        } else if line.contains("SLAIN") || line.contains("CRITS") {
            COL_GOLD
        } else if line.contains("UNCONSCIOUS") || line.contains("strikes") {
            COL_RED
        } else if line.starts_with("---") {
            COL_CYAN
        } else {
            COL_CREAM
        };
        Ui2dRenderer::push_text_shadow(
            draws,
            &assets.font_small,
            32.0,
            328.0 + (row as f32) * 15.5,
            1.0,
            col,
            &line.chars().take(64).collect::<String>(),
        );
    }
}
