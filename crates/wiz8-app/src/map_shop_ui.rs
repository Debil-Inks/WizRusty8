//! Milestone 5 UI:
//! - Toggleable Corner Minimap (`Tab`) using live `.WPT` corridor edges + actors + heading arrow
//! - Toggleable Full-Screen Tactical Automap (`V`) with fog-of-war %, zoom, landmarks & legend
//! - Authentic Merchant Buy/Sell Shop (`J` or `S` from Dialogue) powered by `NPC.DBS` + `ITEMS.DBS`

use crate::rpg_ui::{
    RpgDatabases, RpgUiAssets, COL_BORDER, COL_CREAM, COL_CYAN, COL_GOLD, COL_GREEN, COL_HIGHLIGHT,
    COL_MUTED, COL_PANEL_BG, COL_PANEL_DARK, COL_RED,
};
use wiz8_render::ui2d::{Ui2dRenderer, UiDrawCall};
use wiz8_render::world3d::{FlyCamera, GpuLevelScene, InteractableKind};
use wiz8_rules::{Faction, FactionLedger, Party, QuestJournal};

pub const SHOP_PAGE_ROWS: usize = 14;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShopMode {
    Buy,
    Sell,
}

#[derive(Debug, Clone)]
pub struct ShopUiState {
    pub merchant_idx: usize,
    pub mode: ShopMode,
    pub selected_row: usize,
    pub scroll: usize,
}

impl Default for ShopUiState {
    fn default() -> Self {
        Self {
            merchant_idx: 0,
            mode: ShopMode::Buy,
            selected_row: 0,
            scroll: 0,
        }
    }
}

impl ShopUiState {
    pub fn reset_cursor(&mut self) {
        self.selected_row = 0;
        self.scroll = 0;
    }

    pub fn move_selection(&mut self, delta: isize, total: usize) {
        if total == 0 {
            self.selected_row = 0;
            self.scroll = 0;
            return;
        }
        let next = (self.selected_row as isize + delta).clamp(0, (total - 1) as isize) as usize;
        self.selected_row = next;
        if self.selected_row < self.scroll {
            self.scroll = self.selected_row;
        } else if self.selected_row >= self.scroll + SHOP_PAGE_ROWS {
            self.scroll = self.selected_row + 1 - SHOP_PAGE_ROWS;
        }
    }
}

/// Renders the compact toggleable Corner Minimap (`Tab`) in the bottom-left corner of the 3D HUD.
pub fn push_corner_minimap<'a>(
    draws: &mut Vec<UiDrawCall<'a>>,
    ui: &'a Ui2dRenderer,
    assets: &'a RpgUiAssets,
    scene: &GpuLevelScene,
    camera: &FlyCamera,
) {
    let x0 = 10.0f32;
    let y0 = 330.0f32;
    let size = 140.0f32;
    let cx = x0 + size * 0.5;
    let cy = y0 + size * 0.5 + 6.0;
    let map_half = size * 0.5 - 10.0;
    // View radius in world units (~26 meters around player)
    let world_radius = 13_000.0f32;
    let scale = map_half / world_radius;

    if ui.theme() == wiz8_render::ui2d::UiTheme::Classic {
        if let Some(ref radar) = assets.classic_hud.radar_back {
            draws.push(UiDrawCall::sprite(radar, x0 - 4.0, y0 - 4.0, size + 8.0, size + 8.0));
            draws.push(ui.rect(x0 + 4.0, y0 + 16.0, size - 8.0, size - 20.0, [0.02, 0.03, 0.05, 0.82]));
        } else {
            ui.push_panel(draws, x0, y0, size, size, [0.03, 0.04, 0.06, 0.80], COL_BORDER);
        }
    } else {
        ui.push_panel(draws, x0, y0, size, size, [0.03, 0.04, 0.06, 0.80], COL_BORDER);
    }
    // Top title strip inside minimap
    draws.push(ui.rect(x0 + 1.0, y0 + 1.0, size - 2.0, 15.0, [0.06, 0.06, 0.10, 0.88]));
    Ui2dRenderer::push_text_shadow(
        draws,
        &assets.font_small,
        x0 + 6.0,
        y0 + 3.0,
        1.0,
        COL_GOLD,
        "MAP [Tab] [V]",
    );
    Ui2dRenderer::push_text_shadow(
        draws,
        &assets.font_small,
        x0 + size - 14.0,
        y0 + 3.0,
        1.0,
        COL_CYAN,
        "N",
    );

    let px = camera.position.x;
    let pz = camera.position.z;

    let clip_ok = |mx: f32, my: f32| -> bool {
        mx >= x0 + 4.0 && mx <= x0 + size - 4.0 && my >= y0 + 18.0 && my <= y0 + size - 4.0
    };

    // 1. Draw .WPT corridor edges around player
    if let Some(graph) = &scene.wpt {
        for edge in &graph.edges {
            // Avoid drawing reverse duplicate twice
            if edge.from > edge.to {
                continue;
            }
            let a = graph.nodes[edge.from].position;
            let b = graph.nodes[edge.to].position;
            let ax = cx + (a[0] - px) * scale;
            let ay = cy + (a[2] - pz) * scale;
            let bx = cx + (b[0] - px) * scale;
            let by = cy + (b[2] - pz) * scale;
            if clip_ok(ax, ay) && clip_ok(bx, by) {
                let seen = scene.visited_nodes.get(edge.from).copied().unwrap_or(false)
                    || scene.visited_nodes.get(edge.to).copied().unwrap_or(false);
                let col = if seen {
                    [0.44, 0.64, 0.84, 0.82]
                } else {
                    [0.24, 0.30, 0.38, 0.45]
                };
                ui.push_line(draws, ax, ay, bx, by, 1.4, col);
            }
        }
    }

    // 2. Draw interactive Chests (gold) and Zone Portals (bright cyan)
    for prop in &scene.interactables {
        let mx = cx + (prop.position.x - px) * scale;
        let my = cy + (prop.position.z - pz) * scale;
        if !clip_ok(mx, my) {
            continue;
        }
        match prop.kind {
            InteractableKind::Chest { locked } => {
                let col = if prop.opened {
                    [0.45, 0.42, 0.35, 0.7]
                } else if locked {
                    [1.0, 0.52, 0.20, 1.0]
                } else {
                    COL_GOLD
                };
                draws.push(ui.rect(mx - 2.0, my - 2.0, 4.0, 4.0, col));
            }
            InteractableKind::Door { locked } => {
                let col = if prop.opened {
                    [0.35, 0.65, 0.42, 0.75]
                } else if locked {
                    [0.92, 0.36, 0.24, 0.95]
                } else {
                    [0.72, 0.56, 0.34, 0.9]
                };
                draws.push(ui.rect(mx - 2.0, my - 2.0, 4.0, 4.0, col));
            }
            InteractableKind::Switch => {
                draws.push(ui.rect(mx - 2.0, my - 2.0, 4.0, 4.0, COL_GOLD));
            }
            InteractableKind::ZonePortal { .. } => {
                draws.push(ui.rect(mx - 3.0, my - 3.0, 6.0, 6.0, COL_CYAN));
            }
            InteractableKind::SecretStash { discovered } => {
                if discovered && !prop.opened {
                    draws.push(ui.rect(mx - 2.5, my - 2.5, 5.0, 5.0, COL_GOLD));
                }
            }
        }
    }

    // 3. Draw living 3D actors: NPCs (green/teal) & Hostiles (red)
    for mon in &scene.monsters {
        if !mon.alive {
            continue;
        }
        let mx = cx + (mon.position.x - px) * scale;
        let my = cy + (mon.position.z - pz) * scale;
        if !clip_ok(mx, my) {
            continue;
        }
        if mon.is_boss {
            draws.push(ui.rect(mx - 3.5, my - 3.5, 7.0, 7.0, COL_GOLD));
            draws.push(ui.rect(mx - 2.0, my - 2.0, 4.0, 4.0, COL_RED));
        } else {
            let col = if mon.is_npc { COL_GREEN } else { COL_RED };
            draws.push(ui.rect(mx - 2.0, my - 2.0, 4.0, 4.0, col));
        }
    }

    // 4. Player position + heading arrow
    let fwd = camera.forward_xz();
    let tip_x = cx + fwd.x * 9.0;
    let tip_y = cy + fwd.z * 9.0;
    ui.push_line(draws, cx, cy, tip_x, tip_y, 2.0, [1.0, 0.96, 0.65, 1.0]);
    draws.push(ui.rect(cx - 2.5, cy - 2.5, 5.0, 5.0, [1.0, 1.0, 1.0, 1.0]));
}

/// Renders the Full-Screen Interactive Tactical Automap modal (`V` key).
pub fn build_automap_modal<'a>(
    draws: &mut Vec<UiDrawCall<'a>>,
    ui: &'a Ui2dRenderer,
    assets: &'a RpgUiAssets,
    scene: &GpuLevelScene,
    camera: &FlyCamera,
    zoom: f32,
) {
    let x0 = 16.0f32;
    let y0 = 36.0f32;
    let w = 512.0f32;
    let h = 428.0f32;
    ui.push_panel(draws, x0, y0, w, h, COL_PANEL_DARK, COL_GOLD);

    let (explored, total_nodes) = match &scene.wpt {
        Some(g) => {
            let total = g.nodes.len().saturating_sub(1).max(1);
            let exp = scene.visited_nodes.iter().skip(1).filter(|&&v| v).count();
            (exp, total)
        }
        None => (0, 1),
    };
    let pct = (explored * 100 / total_nodes).min(100);
    let short_lvl = scene
        .name
        .rsplit('/')
        .next()
        .unwrap_or(&scene.name)
        .trim_end_matches(".PVL");
    let hdr = format!(
        "AUTOMAP: {} ({}% explored, Zoom {:.1}x)  [+/- Zoom | Tab Minimap | V Close]",
        short_lvl, pct, zoom
    );
    Ui2dRenderer::push_text_shadow(draws, &assets.font_small, x0 + 10.0, y0 + 10.0, 1.0, COL_GOLD, &hdr);

    // Map canvas bounds
    let map_x = x0 + 12.0;
    let map_y = y0 + 30.0;
    let map_w = w - 24.0;
    let map_h = h - 68.0;
    ui.push_panel(draws, map_x, map_y, map_w, map_h, [0.04, 0.05, 0.08, 0.94], COL_BORDER);

    // Compute world bounds from WPT nodes + player position
    let mut min_x = camera.position.x - 2000.0;
    let mut max_x = camera.position.x + 2000.0;
    let mut min_z = camera.position.z - 2000.0;
    let mut max_z = camera.position.z + 2000.0;
    if let Some(graph) = &scene.wpt {
        for n in graph.nodes.iter().skip(1) {
            min_x = min_x.min(n.position[0]);
            max_x = max_x.max(n.position[0]);
            min_z = min_z.min(n.position[2]);
            max_z = max_z.max(n.position[2]);
        }
    }
    let span_x = (max_x - min_x).max(4000.0);
    let span_z = (max_z - min_z).max(4000.0);
    let base_scale = ((map_w - 32.0) / span_x).min((map_h - 32.0) / span_z);
    let scale = base_scale * zoom;

    // When zoomed in > 1.0, center toward player; at 1.0, center the whole level
    let world_cx = if zoom > 1.05 {
        camera.position.x
    } else {
        (min_x + max_x) * 0.5
    };
    let world_cz = if zoom > 1.05 {
        camera.position.z
    } else {
        (min_z + max_z) * 0.5
    };
    let scr_cx = map_x + map_w * 0.5;
    let scr_cy = map_y + map_h * 0.5;

    let to_map = |wx: f32, wz: f32| -> (f32, f32) {
        (scr_cx + (wx - world_cx) * scale, scr_cy + (wz - world_cz) * scale)
    };
    let in_canvas = |mx: f32, my: f32| -> bool {
        mx >= map_x + 4.0 && mx <= map_x + map_w - 4.0 && my >= map_y + 4.0 && my <= map_y + map_h - 4.0
    };

    // 1. WPT Corridor Edges & Nodes
    if let Some(graph) = &scene.wpt {
        for edge in &graph.edges {
            if edge.from > edge.to {
                continue;
            }
            let a = graph.nodes[edge.from].position;
            let b = graph.nodes[edge.to].position;
            let (ax, ay) = to_map(a[0], a[2]);
            let (bx, by) = to_map(b[0], b[2]);
            if in_canvas(ax, ay) && in_canvas(bx, by) {
                let seen = scene.visited_nodes.get(edge.from).copied().unwrap_or(false)
                    || scene.visited_nodes.get(edge.to).copied().unwrap_or(false);
                let col = if seen {
                    [0.48, 0.72, 0.94, 0.92]
                } else {
                    [0.24, 0.30, 0.40, 0.52]
                };
                ui.push_line(draws, ax, ay, bx, by, 1.8, col);
            }
        }
        for (i, n) in graph.nodes.iter().enumerate().skip(1) {
            let (nx, ny) = to_map(n.position[0], n.position[2]);
            if in_canvas(nx, ny) {
                let seen = scene.visited_nodes.get(i).copied().unwrap_or(false);
                let col = if seen {
                    [0.72, 0.86, 1.0, 0.9]
                } else {
                    [0.32, 0.38, 0.46, 0.5]
                };
                draws.push(ui.rect(nx - 1.5, ny - 1.5, 3.0, 3.0, col));
            }
        }
    }

    // 2. Named Position Points / Landmarks (show up to 6 labels)
    for (name, pos) in scene.landmarks.iter().skip(1).take(6) {
        let (lx, ly) = to_map(pos[0], pos[2]);
        if in_canvas(lx, ly) {
            draws.push(ui.rect(lx - 2.0, ly - 2.0, 4.0, 4.0, [0.85, 0.72, 0.98, 0.9]));
            let short_lbl: String = name.chars().take(14).collect();
            if lx + 60.0 < map_x + map_w {
                Ui2dRenderer::push_text_shadow(
                    draws,
                    &assets.font_small,
                    lx + 5.0,
                    ly - 5.0,
                    1.0,
                    [0.85, 0.76, 0.98, 0.85],
                    &short_lbl,
                );
            }
        }
    }

    // 3. Chests & Zone Portals
    for prop in &scene.interactables {
        let (px, py) = to_map(prop.position.x, prop.position.z);
        if !in_canvas(px, py) {
            continue;
        }
        match prop.kind {
            InteractableKind::Chest { locked } => {
                let col = if prop.opened {
                    COL_MUTED
                } else if locked {
                    [1.0, 0.52, 0.20, 1.0]
                } else {
                    COL_GOLD
                };
                draws.push(ui.rect(px - 3.0, py - 3.0, 6.0, 6.0, col));
            }
            InteractableKind::Door { locked } => {
                let col = if prop.opened {
                    [0.35, 0.65, 0.42, 0.8]
                } else if locked {
                    [0.92, 0.36, 0.24, 0.95]
                } else {
                    [0.72, 0.56, 0.34, 0.9]
                };
                draws.push(ui.rect(px - 2.5, py - 2.5, 5.0, 5.0, col));
            }
            InteractableKind::Switch => {
                draws.push(ui.rect(px - 2.5, py - 2.5, 5.0, 5.0, COL_GOLD));
            }
            InteractableKind::ZonePortal { .. } => {
                draws.push(ui.rect(px - 4.0, py - 4.0, 8.0, 8.0, COL_CYAN));
                if px + 48.0 < map_x + map_w {
                    Ui2dRenderer::push_text_shadow(
                        draws,
                        &assets.font_small,
                        px + 6.0,
                        py - 5.0,
                        1.0,
                        COL_CYAN,
                        "PORTAL",
                    );
                }
            }
            InteractableKind::SecretStash { discovered } => {
                if discovered && !prop.opened {
                    draws.push(ui.rect(px - 3.0, py - 3.0, 6.0, 6.0, COL_GOLD));
                    if px + 48.0 < map_x + map_w {
                        Ui2dRenderer::push_text_shadow(
                            draws,
                            &assets.font_small,
                            px + 6.0,
                            py - 5.0,
                            1.0,
                            COL_GOLD,
                            "SECRET",
                        );
                    }
                }
            }
        }
    }

    // 4. Living Monsters & NPCs
    for mon in &scene.monsters {
        if !mon.alive {
            continue;
        }
        let (mx, my) = to_map(mon.position.x, mon.position.z);
        if in_canvas(mx, my) {
            let col = if mon.is_npc { COL_GREEN } else { COL_RED };
            draws.push(ui.rect(mx - 2.5, my - 2.5, 5.0, 5.0, col));
        }
    }

    // 5. Player Position & Heading Arrow
    let (plx, ply) = to_map(camera.position.x, camera.position.z);
    if in_canvas(plx, ply) {
        let fwd = camera.forward_xz();
        ui.push_line(
            draws,
            plx,
            ply,
            plx + fwd.x * 14.0,
            ply + fwd.z * 14.0,
            2.4,
            [1.0, 0.96, 0.65, 1.0],
        );
        draws.push(ui.rect(plx - 3.5, ply - 3.5, 7.0, 7.0, [1.0, 1.0, 1.0, 1.0]));
    }

    // Legend bar at bottom
    let leg_y = y0 + h - 28.0;
    draws.push(ui.rect(x0 + 14.0, leg_y + 3.0, 6.0, 6.0, [1.0, 1.0, 1.0, 1.0]));
    Ui2dRenderer::push_text_shadow(draws, &assets.font_small, x0 + 24.0, leg_y, 1.0, COL_CREAM, "Party");

    draws.push(ui.rect(x0 + 82.0, leg_y + 3.0, 6.0, 6.0, COL_GOLD));
    Ui2dRenderer::push_text_shadow(draws, &assets.font_small, x0 + 92.0, leg_y, 1.0, COL_GOLD, "Chest");

    draws.push(ui.rect(x0 + 154.0, leg_y + 3.0, 6.0, 6.0, COL_CYAN));
    Ui2dRenderer::push_text_shadow(draws, &assets.font_small, x0 + 164.0, leg_y, 1.0, COL_CYAN, "Zone Portal");

    draws.push(ui.rect(x0 + 258.0, leg_y + 3.0, 6.0, 6.0, COL_GREEN));
    Ui2dRenderer::push_text_shadow(draws, &assets.font_small, x0 + 268.0, leg_y, 1.0, COL_GREEN, "NPC");

    draws.push(ui.rect(x0 + 318.0, leg_y + 3.0, 6.0, 6.0, COL_RED));
    Ui2dRenderer::push_text_shadow(draws, &assets.font_small, x0 + 328.0, leg_y, 1.0, COL_RED, "Hostile");

    Ui2dRenderer::push_text_shadow(
        draws,
        &assets.font_small,
        x0 + 398.0,
        leg_y,
        1.0,
        COL_MUTED,
        "Blue=Explored",
    );
}

/// Renders the Merchant Buy/Sell Shop modal (`J` key or `S` inside NPC Dialogue) with Faction pricing.
pub fn build_shop_modal<'a>(
    draws: &mut Vec<UiDrawCall<'a>>,
    ui: &'a Ui2dRenderer,
    assets: &'a RpgUiAssets,
    dbs: &RpgDatabases,
    party: &Party,
    shop: &ShopUiState,
    factions: &FactionLedger,
    zone_faction: Faction,
) {
    ui.push_panel(draws, 16.0, 36.0, 512.0, 428.0, COL_PANEL_DARK, COL_GOLD);

    let merchants = dbs.npcs.merchants();
    let merchant = merchants.get(shop.merchant_idx % merchants.len().max(1));
    let m_name = merchant.map(|m| m.name.as_str()).unwrap_or("Merchant");
    let standing = factions.standing(zone_faction);
    let mode_tag = match shop.mode {
        ShopMode::Buy => "BUY",
        ShopMode::Sell => "SELL",
    };

    let hdr = format!(
        "SHOP: {} [{}] | {}: {} ({}) | Gold: {}g",
        m_name,
        mode_tag,
        zone_faction.name(),
        standing.label(),
        standing.price_hint(),
        party.gold
    );
    Ui2dRenderer::push_text_shadow(draws, &assets.font_small, 26.0, 46.0, 1.0, COL_GOLD, &hdr);
    Ui2dRenderer::push_text_shadow(
        draws,
        &assets.font_small,
        26.0,
        64.0,
        1.0,
        COL_CYAN,
        "Left/Right Switch Merchant | Tab Buy/Sell | Up/Dn Select | Enter Trade | J/Esc Close",
    );

    ui.push_panel(draws, 24.0, 82.0, 496.0, 338.0, COL_PANEL_BG, COL_BORDER);

    match shop.mode {
        ShopMode::Buy => {
            Ui2dRenderer::push_text_shadow(
                draws,
                &assets.font_small,
                32.0,
                90.0,
                1.0,
                COL_GOLD,
                "  ITEM NAME                  TYPE        STAT       QTY   PRICE",
            );
            if let Some(m) = merchant {
                let total = m.shop_items.len();
                let end = (shop.scroll + SHOP_PAGE_ROWS).min(total);
                for (row, idx) in (shop.scroll..end).enumerate() {
                    let entry = m.shop_items[idx];
                    let y = 110.0 + (row as f32) * 21.0;
                    let sel = idx == shop.selected_row;
                    if sel {
                        draws.push(ui.rect(28.0, y - 2.0, 488.0, 18.0, COL_HIGHLIGHT));
                    }
                    let prefix = if sel { ">" } else { " " };
                    if let Some(item) = dbs.items.get(entry.item_id as usize) {
                        let stat = if item.max_damage > 0 {
                            format!("{}-{}", item.min_damage, item.max_damage)
                        } else if item.armor_class > 0 {
                            format!("AC {}", item.armor_class)
                        } else {
                            "-".to_string()
                        };
                        let qty = if entry.is_unlimited() {
                            "INF".to_string()
                        } else {
                            format!("x{}", entry.quantity())
                        };
                        let price = factions.buy_price(item.price, zone_faction);
                        let can_afford = party.gold >= price;
                        let col = if !can_afford {
                            COL_MUTED
                        } else if sel {
                            COL_GOLD
                        } else {
                            COL_CREAM
                        };
                        if let Some(icon) = assets.item_icon_for(&item.name, item.category) {
                            draws.push(UiDrawCall::sprite(icon, 30.0, y - 1.0, 16.0, 16.0));
                        }
                        let line = format!(
                            "{prefix} {:<23} {:<10} {:<8} {:>4} {:>6}g",
                            item.name.chars().take(22).collect::<String>(),
                            item.category_label(),
                            stat,
                            qty,
                            price
                        );
                        Ui2dRenderer::push_text_shadow(draws, &assets.font_small, 50.0, y, 1.0, col, &line);
                    }
                }
            }
        }
        ShopMode::Sell => {
            Ui2dRenderer::push_text_shadow(
                draws,
                &assets.font_small,
                32.0,
                90.0,
                1.0,
                COL_GOLD,
                "  BACKPACK ITEM              STAT            SELL VALUE",
            );
            if party.backpack.is_empty() {
                Ui2dRenderer::push_text_shadow(
                    draws,
                    &assets.font_small,
                    32.0,
                    120.0,
                    1.0,
                    COL_MUTED,
                    "(No items in party backpack to sell.)",
                );
            } else {
                let total = party.backpack.len();
                let end = (shop.scroll + SHOP_PAGE_ROWS).min(total);
                for (row, idx) in (shop.scroll..end).enumerate() {
                    let it = &party.backpack[idx];
                    let y = 110.0 + (row as f32) * 21.0;
                    let sel = idx == shop.selected_row;
                    if sel {
                        draws.push(ui.rect(28.0, y - 2.0, 488.0, 18.0, COL_HIGHLIGHT));
                    }
                    let prefix = if sel { ">" } else { " " };
                    let sell_price = factions.sell_price(it.price, zone_faction);
                    if let Some(icon) = assets.item_icon_for(&it.name, it.category) {
                        draws.push(UiDrawCall::sprite(icon, 30.0, y - 1.0, 16.0, 16.0));
                    }
                    let disp_name = it.display_name();
                    let disp_stat = it.display_stat_summary();
                    let line = format!(
                        "{prefix} {:<23} {:<15} {:>6}g",
                        disp_name.chars().take(22).collect::<String>(),
                        disp_stat.chars().take(14).collect::<String>(),
                        sell_price
                    );
                    Ui2dRenderer::push_text_shadow(
                        draws,
                        &assets.font_small,
                        50.0,
                        y,
                        1.0,
                        if sel { COL_GREEN } else { COL_CREAM },
                        &line,
                    );
                }
            }
        }
    }

    let unid_cnt = party.backpack.iter().filter(|i| !i.is_identified()).count();
    let footer = if unid_cnt > 0 {
        format!(
            "Backpack: {} items ({unid_cnt} Unidentified!) | Press [A] to Appraise selected item (15% fee)",
            party.backpack.len()
        )
    } else {
        format!(
            "Backpack: {} items | Tip: Higher Faction Standing lowers Buy prices & raises Sell payouts!",
            party.backpack.len()
        )
    };
    Ui2dRenderer::push_text_shadow(
        draws,
        &assets.font_small,
        26.0,
        434.0,
        1.0,
        if unid_cnt > 0 { COL_CYAN } else { COL_MUTED },
        &footer,
    );
}

/// Iconic interconnected Dominus regions for the interactive World Map & Fast-Travel overlay (`F7`).
pub struct WorldRegion {
    pub name: &'static str,
    pub level_query: &'static str,
    pub faction: Faction,
    pub map_x: f32,
    pub map_y: f32,
    pub boss_fact: Option<u32>,
}

pub const DOMINUS_REGIONS: [WorldRegion; 12] = [
    WorldRegion { name: "Lower Monastery", level_query: "MONASTERY1", faction: Faction::Higardi, map_x: 78.0, map_y: 230.0, boss_fact: Some(9101) },
    WorldRegion { name: "Upper Monastery", level_query: "MONASTERY2", faction: Faction::Higardi, map_x: 118.0, map_y: 190.0, boss_fact: None },
    WorldRegion { name: "Arnika Road", level_query: "ARNIKA_ROAD", faction: Faction::Higardi, map_x: 174.0, map_y: 172.0, boss_fact: None },
    WorldRegion { name: "Arnika City", level_query: "ARNIKA2", faction: Faction::Higardi, map_x: 236.0, map_y: 158.0, boss_fact: Some(9102) },
    WorldRegion { name: "Trynton Lower", level_query: "TRYNNIE1", faction: Faction::Trynnies, map_x: 318.0, map_y: 176.0, boss_fact: None },
    WorldRegion { name: "Trynton Upper", level_query: "TRYNNIE2", faction: Faction::Trynnies, map_x: 368.0, map_y: 146.0, boss_fact: None },
    WorldRegion { name: "Swamp", level_query: "SWAMP", faction: Faction::Trynnies, map_x: 392.0, map_y: 210.0, boss_fact: Some(9103) },
    WorldRegion { name: "Umpani Camp", level_query: "CAMP", faction: Faction::Umpani, map_x: 186.0, map_y: 108.0, boss_fact: None },
    WorldRegion { name: "Marten's Bluff", level_query: "MARTEN", faction: Faction::TRang, map_x: 324.0, map_y: 108.0, boss_fact: None },
    WorldRegion { name: "Bayjin / Caves", level_query: "BAYJIN", faction: Faction::Higardi, map_x: 458.0, map_y: 224.0, boss_fact: None },
    WorldRegion { name: "Rapax Castle", level_query: "RAPAXEXTERIOR", faction: Faction::Rapax, map_x: 454.0, map_y: 142.0, boss_fact: Some(9104) },
    WorldRegion { name: "Ascension Peak", level_query: "ASCENSION", faction: Faction::Higardi, map_x: 272.0, map_y: 96.0, boss_fact: Some(9105) },
];

const REGION_LINKS: [(usize, usize); 12] = [
    (0, 1), (1, 2), (2, 3), (3, 4), (4, 5), (4, 6),
    (3, 7), (4, 8), (6, 9), (6, 10), (7, 11), (8, 11),
];

/// Renders the **Dominus World Map & Fast-Travel** modal (`F7` key).
pub fn build_world_map_modal<'a>(
    draws: &mut Vec<UiDrawCall<'a>>,
    ui: &'a Ui2dRenderer,
    assets: &'a RpgUiAssets,
    current_level: &str,
    discovered: &std::collections::HashSet<String>,
    journal: &QuestJournal,
    factions: &FactionLedger,
    selected_idx: usize,
) {
    ui.push_panel(draws, 16.0, 36.0, 512.0, 428.0, COL_PANEL_DARK, COL_GOLD);
    Ui2dRenderer::push_text_shadow(
        draws,
        &assets.font_small,
        26.0,
        46.0,
        1.0,
        COL_GOLD,
        "DOMINUS WORLD MAP & FAST-TRAVEL   [Up/Dn + Enter or Click Region | F7/Esc Close]",
    );

    // Top half: Schematic Dominus region map (`y = 66..256`)
    ui.push_panel(draws, 24.0, 66.0, 496.0, 190.0, [0.04, 0.06, 0.09, 0.94], COL_BORDER);
    for &(a, b) in &REGION_LINKS {
        let ra = &DOMINUS_REGIONS[a];
        let rb = &DOMINUS_REGIONS[b];
        let dx = rb.map_x - ra.map_x;
        let dy = rb.map_y - ra.map_y;
        let steps = ((dx * dx + dy * dy).sqrt() / 3.0).ceil().max(1.0) as usize;
        for s in 0..=steps {
            let t = s as f32 / steps as f32;
            draws.push(ui.rect(
                ra.map_x + dx * t - 1.0,
                ra.map_y + dy * t - 1.0,
                2.0,
                2.0,
                [0.34, 0.44, 0.56, 0.75],
            ));
        }
    }

    let cur_upper = current_level.to_ascii_uppercase();
    for (i, r) in DOMINUS_REGIONS.iter().enumerate() {
        let is_here = cur_upper.contains(r.level_query);
        let is_vis = is_here || discovered.iter().any(|z| z.contains(r.level_query));
        let is_sel = i == selected_idx;
        let col = if is_here {
            COL_GOLD
        } else if is_sel {
            COL_CYAN
        } else if is_vis {
            COL_GREEN
        } else {
            COL_MUTED
        };
        let sz = if is_here || is_sel { 10.0 } else { 7.0 };
        draws.push(ui.rect(r.map_x - sz * 0.5, r.map_y - sz * 0.5, sz, sz, col));
        let short_lbl: String = r.name.chars().take(10).collect();
        Ui2dRenderer::push_text_shadow(
            draws,
            &assets.font_small,
            (r.map_x - 24.0).clamp(28.0, 456.0),
            r.map_y + 7.0,
            1.0,
            col,
            &short_lbl,
        );
    }

    // Bottom half: Clickable 2-column Fast-Travel Directory (`y = 262..452`, 6 rows x 2 cols)
    ui.push_panel(draws, 24.0, 262.0, 496.0, 190.0, COL_PANEL_BG, COL_BORDER);
    for (i, r) in DOMINUS_REGIONS.iter().enumerate() {
        let col_i = i / 6;
        let row_i = i % 6;
        let x = 30.0 + (col_i as f32) * 244.0;
        let y = 268.0 + (row_i as f32) * 29.0;
        let is_here = cur_upper.contains(r.level_query);
        let is_vis = is_here || discovered.iter().any(|z| z.contains(r.level_query));
        let is_sel = i == selected_idx;
        let bg = if is_sel {
            COL_HIGHLIGHT
        } else {
            [0.05, 0.06, 0.09, 0.85]
        };
        let border = if is_here {
            COL_GOLD
        } else if is_sel {
            COL_CYAN
        } else {
            COL_BORDER
        };
        ui.push_panel(draws, x, y, 238.0, 25.0, bg, border);
        let tag = if is_here {
            "[HERE]"
        } else if r.boss_fact.is_some_and(|fid| journal.has_fact(fid)) {
            "[BOSS]"
        } else if is_vis {
            "[OPEN]"
        } else {
            "[MAP]"
        };
        let f_st = factions.standing(r.faction).label();
        let line = format!("{tag} {:<15} ({})", r.name.chars().take(15).collect::<String>(), f_st);
        Ui2dRenderer::push_text_shadow(
            draws,
            &assets.font_small,
            x + 5.0,
            y + 6.0,
            1.0,
            if is_here { COL_GOLD } else if is_sel { COL_CYAN } else { COL_CREAM },
            &line,
        );
    }
}

/// Hit-tests the Dominus World Map 2-column region cards (`0..12`).
pub fn hit_test_world_map(vx: f32, vy: f32) -> Option<usize> {
    if !(268.0..=442.0).contains(&vy) || !(30.0..=512.0).contains(&vx) {
        return None;
    }
    let col_i = if vx < 274.0 { 0usize } else { 1usize };
    let row_i = ((vy - 268.0) / 29.0) as usize;
    let idx = col_i * 6 + row_i;
    if row_i < 6 && idx < DOMINUS_REGIONS.len() {
        Some(idx)
    } else {
        None
    }
}
