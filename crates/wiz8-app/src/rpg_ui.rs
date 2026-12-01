//! Milestone 3 RPG UI: Party Creation screen, classic right-edge party portrait HUD,
//! Party Sheet (`P`), Items DB browser (`I`), Spellbook DB browser (`B`),
//! Bestiary DB browser (`O`), and Controls Help (`H`).

use std::collections::HashMap;
use wiz8_formats::fact_db::FactDb;
use wiz8_formats::font::BitmapFont;
use wiz8_formats::items_db::ItemsDb;
use wiz8_formats::monsters_db::MonstersDb;
use wiz8_formats::npc_db::NpcDb;
use wiz8_formats::spells_db::{SpellRealm, SpellsDb};
use wiz8_formats::sti::StiImage;
use wiz8_render::ui2d::{
    GpuBitmapFont, GpuSprite, Ui2dRenderer, UiDrawCall, UiTheme, VIRTUAL_HEIGHT, VIRTUAL_WIDTH,
};
use wiz8_rules::{ActiveBuffs, AttributeKind, Character, Gender, Party, Race, UtilitySpell};
use wiz8_vfs::Wiz8Vfs;

pub const COL_GOLD: [f32; 4] = [0.98, 0.84, 0.42, 1.0];
pub const COL_CREAM: [f32; 4] = [0.95, 0.92, 0.84, 1.0];
pub const COL_MUTED: [f32; 4] = [0.68, 0.68, 0.72, 1.0];
pub const COL_GREEN: [f32; 4] = [0.42, 0.92, 0.50, 1.0];
pub const COL_RED: [f32; 4] = [0.96, 0.36, 0.36, 1.0];
pub const COL_CYAN: [f32; 4] = [0.46, 0.84, 0.98, 1.0];
pub const COL_PANEL_BG: [f32; 4] = [0.05, 0.05, 0.08, 0.84];
pub const COL_PANEL_DARK: [f32; 4] = [0.03, 0.03, 0.05, 0.90];
pub const COL_BORDER: [f32; 4] = [0.64, 0.52, 0.28, 0.92];
pub const COL_HIGHLIGHT: [f32; 4] = [0.42, 0.32, 0.12, 0.65];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorldOverlay {
    None,
    Party,
    Inventory,
    Formation,
    Items,
    Spells,
    Monsters,
    Dialogue,
    Shop,
    Automap,
    WorldMap,
    Quests,
    Skills,
    Lockpick,
    Combat,
    SaveManager,
    Alchemy,
    Camp,
    CampaignVictory,
    PauseMenu,
    Settings,
    Help,
}

/// Loaded Milestone 3 RPG databases from `Data/Databases/*.DBS`.
pub struct RpgDatabases {
    pub items: ItemsDb,
    pub spells: SpellsDb,
    pub monsters: MonstersDb,
    pub npcs: NpcDb,
    pub facts: FactDb,
}

impl RpgDatabases {
    pub fn load(vfs: &Wiz8Vfs) -> Self {
        let items = ItemsDb::parse(
            &vfs.read("Data/Databases/ITEMS.DBS")
                .expect("Data/Databases/ITEMS.DBS"),
        )
        .expect("parse ITEMS.DBS");
        let spells = SpellsDb::parse(
            &vfs.read("Data/Databases/SPELLTABLES.DBS")
                .expect("Data/Databases/SPELLTABLES.DBS"),
        )
        .expect("parse SPELLTABLES.DBS");
        let monsters = MonstersDb::parse(
            &vfs.read("Data/Databases/MONSTERS.DBS")
                .expect("Data/Databases/MONSTERS.DBS"),
        )
        .expect("parse MONSTERS.DBS");
        let npcs = NpcDb::parse(
            &vfs.read("Data/Databases/NPC.DBS")
                .expect("Data/Databases/NPC.DBS"),
        )
        .expect("parse NPC.DBS");
        let facts = FactDb::parse(
            &vfs.read("Data/Databases/FACT.DBS")
                .expect("Data/Databases/FACT.DBS"),
        )
        .expect("parse FACT.DBS");

        Self {
            items,
            spells,
            monsters,
            npcs,
            facts,
        }
    }
}

/// Authentic original Wizardry 8 HUD bitmaps loaded at runtime from `Data/MAIN INTERFACE/*.STI`.
pub struct ClassicHudSprites {
    /// `Data/MAIN INTERFACE/MAIN_ROOF.STI` (640x18 ornate top HUD roof bar).
    pub main_roof: Option<GpuSprite>,
    /// `Data/MAIN INTERFACE/PBACK.STI` (90x72 authentic hero portrait card backing).
    pub portrait_back: Option<GpuSprite>,
    /// `Data/MAIN INTERFACE/HEALTHBARWIDE.STI` (5x45 vertical HP bitmap gauge).
    pub health_bar: Option<GpuSprite>,
    /// `Data/MAIN INTERFACE/STAMINABARWIDE.STI` (5x45 vertical Stamina bitmap gauge).
    pub stamina_bar: Option<GpuSprite>,
    /// `Data/MAIN INTERFACE/MAGICBARWIDE.STI` (5x45 vertical Magic/SP bitmap gauge).
    pub magic_bar: Option<GpuSprite>,
    /// `Data/MAIN INTERFACE/COMPASS.STI` (90x90 classic compass face).
    pub compass_dial: Option<GpuSprite>,
    /// `Data/MAIN INTERFACE/COMPASSRIM.STI` (90x90 classic bronze compass rim).
    pub compass_rim: Option<GpuSprite>,
    /// `Data/MAIN INTERFACE/MAIN_RADAR_BACK.STI` (105x92 classic corner radar housing).
    pub radar_back: Option<GpuSprite>,
    /// `Data/MAIN INTERFACE/MAIN_TEXTBOX_BACK.STI` (384x92 classic bottom metal bar backing).
    pub textbox_back: Option<GpuSprite>,
}

impl ClassicHudSprites {
    fn load(
        vfs: &Wiz8Vfs,
        ui: &Ui2dRenderer,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
    ) -> Self {
        let load_first = |path: &str| -> Option<GpuSprite> {
            let bytes = vfs.read(path).ok()?;
            let sti = StiImage::parse(&bytes).ok()?;
            let frame = sti.frames.first()?;
            Some(ui.upload_frame(device, queue, path, frame))
        };
        Self {
            main_roof: load_first("Data/MAIN INTERFACE/MAIN_ROOF.STI"),
            portrait_back: load_first("Data/MAIN INTERFACE/PBACK.STI"),
            health_bar: load_first("Data/MAIN INTERFACE/HEALTHBARWIDE.STI"),
            stamina_bar: load_first("Data/MAIN INTERFACE/STAMINABARWIDE.STI"),
            magic_bar: load_first("Data/MAIN INTERFACE/MAGICBARWIDE.STI"),
            compass_dial: load_first("Data/MAIN INTERFACE/COMPASS.STI"),
            compass_rim: load_first("Data/MAIN INTERFACE/COMPASSRIM.STI"),
            radar_back: load_first("Data/MAIN INTERFACE/MAIN_RADAR_BACK.STI"),
            textbox_back: load_first("Data/MAIN INTERFACE/MAIN_TEXTBOX_BACK.STI"),
        }
    }
}

/// GPU assets for fonts, party creation background, portraits, real `.STI` item icons, traveling buff icons & Classic HUD bitmaps.
pub struct RpgUiAssets {
    pub font_large: GpuBitmapFont,
    pub font_small: GpuBitmapFont,
    pub party_gen_bg: Option<GpuSprite>,
    /// All uploaded large portraits indexed by uppercase key (e.g. `LDWARFMM`).
    pub portraits: Vec<(String, GpuSprite)>,
    /// Fast lookup of candidate portrait indices per `(Race, Gender)`.
    pub portrait_buckets: HashMap<(Race, Gender), Vec<usize>>,
    /// Real Sir-Tech `Data/ITEMS/*.STI` icons keyed by uppercase stem (e.g. `DAGGER`, `KEY`, `BLUEPOTION`).
    pub item_icons: HashMap<String, GpuSprite>,
    /// Real Sir-Tech `Data/ICONS/TRAVELINGSPELLS/*.STI` active buff icons.
    pub buff_icons: HashMap<&'static str, GpuSprite>,
    /// Authentic original Wizardry 8 HUD bitmaps for `UiTheme::Classic`.
    pub classic_hud: ClassicHudSprites,
}

impl RpgUiAssets {
    pub fn load(
        vfs: &Wiz8Vfs,
        ui: &Ui2dRenderer,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
    ) -> Self {
        let large_bytes = vfs
            .read("Data/Fonts/LARGEFONT.STI")
            .expect("Data/Fonts/LARGEFONT.STI");
        let small_bytes = vfs
            .read("Data/Fonts/WIZ_TEXT_FONT.STI")
            .expect("Data/Fonts/WIZ_TEXT_FONT.STI");
        let large_bm = BitmapFont::parse(&large_bytes).expect("parse LARGEFONT.STI");
        let small_bm = BitmapFont::parse(&small_bytes).expect("parse WIZ_TEXT_FONT.STI");

        let font_large = ui.upload_bitmap_font(device, queue, "font_large", &large_bm);
        let font_small = ui.upload_bitmap_font(device, queue, "font_small", &small_bm);

        let party_gen_bg = vfs
            .read("Data/Party Generation/BACK.STI")
            .ok()
            .and_then(|b| StiImage::parse(&b).ok())
            .and_then(|s| s.frames.into_iter().next())
            .map(|f| ui.upload_frame(device, queue, "party_gen_bg", &f));

        // Load all large portraits (80 small 144x180 images — uploads in <20ms)
        let mut portraits = Vec::new();
        for key in vfs.list("Data/Portraits/Large/", Some(".STI")) {
            if let Ok(bytes) = vfs.read(&key) {
                if let Ok(sti) = StiImage::parse(&bytes) {
                    if let Some(frame) = sti.frames.first() {
                        let stem = key
                            .rsplit('/')
                            .next()
                            .unwrap_or(&key)
                            .trim_end_matches(".STI")
                            .trim_end_matches(".sti")
                            .to_ascii_uppercase();
                        let sprite = ui.upload_frame(device, queue, &stem, frame);
                        portraits.push((stem, sprite));
                    }
                }
            }
        }

        let mut portrait_buckets: HashMap<(Race, Gender), Vec<usize>> = HashMap::new();
        for &race in &Race::ALL {
            let prefix = race.portrait_prefix();
            for &gender in &[Gender::Male, Gender::Female] {
                let g_tag = match gender {
                    Gender::Male => "M",
                    Gender::Female => "F",
                };
                let mut matches: Vec<usize> = portraits
                    .iter()
                    .enumerate()
                    .filter(|(_, (stem, _))| {
                        stem.starts_with(prefix)
                            && stem.len() > prefix.len()
                            && stem[prefix.len()..].starts_with(g_tag)
                    })
                    .map(|(i, _)| i)
                    .collect();
                // Fallback to any portrait matching the race prefix
                if matches.is_empty() {
                    matches = portraits
                        .iter()
                        .enumerate()
                        .filter(|(_, (stem, _))| stem.starts_with(prefix))
                        .map(|(i, _)| i)
                        .collect();
                }
                portrait_buckets.insert((race, gender), matches);
            }
        }

        // Load curated real Sir-Tech `Data/ITEMS/*.STI` icons (takes <8ms!)
        let mut item_icons = HashMap::new();
        let icon_stems = [
            "DAGGER", "GREATSWORD", "ALDERSTAFF", "GREATBOW", "CROSSBOW",
            "KITESHIELD", "CUIRASS", "BOXHELM", "GLOVES", "BOOTS",
            "CLOAK", "DIAMONDRING", "AMULET", "BLUEPOTION", "GREENPOTION",
            "KEY", "ARMORYKEY", "JAILKEY", "ARROW", "BAGPIPES", "CANEZOUROBE",
        ];
        for stem in icon_stems {
            let path = format!("Data/ITEMS/{stem}.STI");
            if let Ok(bytes) = vfs.read(&path) {
                if let Ok(sti) = StiImage::parse(&bytes) {
                    if let Some(frame) = sti.frames.first() {
                        item_icons.insert(
                            stem.to_string(),
                            ui.upload_frame(device, queue, &path, frame),
                        );
                    }
                }
            }
        }

        // Load real Sir-Tech `Data/ICONS/TRAVELINGSPELLS/*.STI` active buff icons
        let mut buff_icons = HashMap::new();
        let buff_defs = [
            ("LIGHT", "Data/ICONS/TRAVELINGSPELLS/LIGHT.STI"),
            ("ARMOR_PLATE", "Data/ICONS/TRAVELINGSPELLS/ARMOR_PLATE.STI"),
            ("ENCHANTED_BLADE", "Data/ICONS/TRAVELINGSPELLS/ENCHANTED_BLADE.STI"),
            ("MAGIC_SCREEN", "Data/ICONS/TRAVELINGSPELLS/MAGIC_SCREEN.STI"),
            ("DETECT_SECRET", "Data/ICONS/TRAVELINGSPELLS/DETECT_SECRET.STI"),
        ];
        for (tag, path) in buff_defs {
            if let Ok(bytes) = vfs.read(path) {
                if let Ok(sti) = StiImage::parse(&bytes) {
                    if let Some(frame) = sti.frames.first() {
                        buff_icons.insert(tag, ui.upload_frame(device, queue, path, frame));
                    }
                }
            }
        }

        let classic_hud = ClassicHudSprites::load(vfs, ui, device, queue);

        Self {
            font_large,
            font_small,
            party_gen_bg,
            portraits,
            portrait_buckets,
            item_icons,
            buff_icons,
            classic_hud,
        }
    }

    /// Resolves a real Sir-Tech `Data/ITEMS/*.STI` icon sprite for any `ITEMS.DBS` item!
    pub fn item_icon_for(&self, name: &str, category: u8) -> Option<&GpuSprite> {
        let u = name.to_ascii_uppercase();
        let stem = if category == 23 || u.contains("KEY") {
            if u.contains("WHEEL") || u.contains("ARMORY") { "ARMORYKEY" } else { "KEY" }
        } else if category == 16 || u.contains("POTION") {
            if u.contains("HEAL") { "BLUEPOTION" } else { "GREENPOTION" }
        } else if u.contains("DAGGER") || u.contains("KNIFE") || u.contains("STILETTO") {
            "DAGGER"
        } else if u.contains("STAFF") || u.contains("SPEAR") || u.contains("HALBERD") {
            "ALDERSTAFF"
        } else if u.contains("CROSSBOW") {
            "CROSSBOW"
        } else if u.contains("BOW") || u.contains("SLING") {
            "GREATBOW"
        } else if u.contains("ARROW") || u.contains("BOLT") {
            "ARROW"
        } else if u.contains("ROBE") {
            "CANEZOUROBE"
        } else if u.contains("AMULET") {
            "AMULET"
        } else if u.contains("RING") {
            "DIAMONDRING"
        } else if u.contains("CLOAK") || u.contains("CAPE") || u.contains("SHROUD") {
            "CLOAK"
        } else {
            match category {
                0 => "GREATSWORD",
                1 => "ALDERSTAFF",
                2 => "DAGGER",
                3 => "GREATBOW",
                4 => "ARROW",
                5 => "KITESHIELD",
                6 | 7 => "CUIRASS",
                8 => "BOXHELM",
                9 => "GLOVES",
                10 => "BOOTS",
                11 => "DIAMONDRING",
                12 => "CLOAK",
                13 => "BAGPIPES",
                _ => "GREATSWORD",
            }
        };
        self.item_icons.get(stem).or_else(|| self.item_icons.values().next())
    }

    pub fn portrait_for(&self, hero: &Character) -> Option<&GpuSprite> {
        if self.portraits.is_empty() {
            return None;
        }
        if let Some(bucket) = self.portrait_buckets.get(&(hero.race, hero.gender)) {
            if !bucket.is_empty() {
                let idx = bucket[hero.portrait_variant % bucket.len()];
                return Some(&self.portraits[idx].1);
            }
        }
        Some(&self.portraits[hero.portrait_variant % self.portraits.len()].1)
    }
}

/// Interactive state for Party Creation & Database browsers.
pub struct RpgUiState {
    pub selected_slot: usize,
    pub selected_attr: usize,
    pub overlay: WorldOverlay,
    pub show_hud: bool,
    pub list_scroll: usize,
}

impl Default for RpgUiState {
    fn default() -> Self {
        Self {
            selected_slot: 0,
            selected_attr: 0,
            overlay: WorldOverlay::None,
            show_hud: true,
            list_scroll: 0,
        }
    }
}

impl RpgUiState {
    pub fn toggle_overlay(&mut self, target: WorldOverlay) {
        if self.overlay == target {
            self.overlay = WorldOverlay::None;
        } else {
            self.overlay = target;
            self.list_scroll = 0;
        }
    }

    pub fn scroll_list(&mut self, delta: isize, total: usize, page: usize) {
        let max_scroll = total.saturating_sub(page);
        let next = (self.list_scroll as isize + delta).clamp(0, max_scroll as isize);
        self.list_scroll = next as usize;
    }
}

/// Build 2D draw calls for the full-screen Party Creation screen (640x480 virtual coords).
pub fn build_party_creation_draws<'a>(
    ui: &'a Ui2dRenderer,
    assets: &'a RpgUiAssets,
    party: &Party,
    state: &RpgUiState,
) -> Vec<UiDrawCall<'a>> {
    let mut draws = Vec::with_capacity(256);

    // 1. Authentic Party Generation background
    if let Some(bg) = &assets.party_gen_bg {
        draws.push(UiDrawCall::sprite(bg, 0.0, 0.0, VIRTUAL_WIDTH, VIRTUAL_HEIGHT));
        draws.push(ui.rect(0.0, 0.0, VIRTUAL_WIDTH, VIRTUAL_HEIGHT, [0.02, 0.02, 0.04, 0.35]));
    } else {
        draws.push(ui.rect(0.0, 0.0, VIRTUAL_WIDTH, VIRTUAL_HEIGHT, [0.06, 0.05, 0.08, 1.0]));
    }

    // Header bar
    ui.push_panel(&mut draws, 12.0, 8.0, 616.0, 32.0, COL_PANEL_DARK, COL_BORDER);
    Ui2dRenderer::push_text_shadow(
        &mut draws,
        &assets.font_large,
        22.0,
        15.0,
        1.0,
        COL_GOLD,
        "PARTY CREATION - WIZARDLY COMPANY",
    );
    Ui2dRenderer::push_text_shadow(
        &mut draws,
        &assets.font_small,
        420.0,
        19.0,
        1.0,
        COL_CYAN,
        "ENTER: Begin Adventure | ESC: Menu",
    );

    // Left column: 6 party member slots
    ui.push_panel(&mut draws, 12.0, 46.0, 188.0, 386.0, COL_PANEL_BG, COL_BORDER);
    Ui2dRenderer::push_text_shadow(
        &mut draws,
        &assets.font_small,
        22.0,
        54.0,
        1.0,
        COL_GOLD,
        "PARTY ROSTER (Keys 1-6)",
    );

    for (idx, member) in party.members.iter().enumerate() {
        let y = 72.0 + (idx as f32) * 58.0;
        let selected = idx == state.selected_slot;
        let bg = if selected {
            COL_HIGHLIGHT
        } else {
            [0.08, 0.08, 0.12, 0.72]
        };
        let border = if selected { COL_GOLD } else { [0.35, 0.32, 0.25, 0.8] };
        ui.push_panel(&mut draws, 18.0, y, 176.0, 52.0, bg, border);

        if let Some(port) = assets.portrait_for(member) {
            draws.push(UiDrawCall::sprite(port, 22.0, y + 4.0, 36.0, 44.0));
        }
        let header = format!("{}. {}", idx + 1, member.name);
        Ui2dRenderer::push_text_shadow(
            &mut draws,
            &assets.font_small,
            64.0,
            y + 6.0,
            1.0,
            if selected { COL_GOLD } else { COL_CREAM },
            &header,
        );
        let sub = format!("{} {}", member.race.name(), member.profession.name());
        Ui2dRenderer::push_text_shadow(
            &mut draws,
            &assets.font_small,
            64.0,
            y + 20.0,
            1.0,
            COL_MUTED,
            &sub,
        );
        let vitals = format!("HP:{}  SP:{}", member.max_hp, member.max_sp);
        Ui2dRenderer::push_text_shadow(
            &mut draws,
            &assets.font_small,
            64.0,
            y + 34.0,
            1.0,
            COL_GREEN,
            &vitals,
        );
    }

    // Right main detail editor for selected hero
    if let Some(hero) = party.members.get(state.selected_slot) {
        ui.push_panel(&mut draws, 208.0, 46.0, 420.0, 386.0, COL_PANEL_BG, COL_BORDER);

        // Portrait frame
        ui.push_panel(&mut draws, 220.0, 58.0, 114.0, 140.0, COL_PANEL_DARK, COL_GOLD);
        if let Some(port) = assets.portrait_for(hero) {
            draws.push(UiDrawCall::sprite(port, 223.0, 61.0, 108.0, 134.0));
        }
        Ui2dRenderer::push_text_shadow(
            &mut draws,
            &assets.font_small,
            232.0,
            203.0,
            1.0,
            COL_MUTED,
            "[T] Cycle Portrait",
        );

        // Identity & Race/Gender/Profession
        Ui2dRenderer::push_text_shadow(
            &mut draws,
            &assets.font_large,
            346.0,
            58.0,
            1.0,
            COL_GOLD,
            &hero.name,
        );

        let lines = [
            (format!("[R] Race: {}", hero.race.name()), COL_CREAM),
            (format!("[X] Gender: {}", hero.gender.label()), COL_CREAM),
            (format!("[F] Profession: {}", hero.profession.name()), COL_GOLD),
            (
                format!("    Magic: {}", hero.profession.spell_school().label()),
                COL_CYAN,
            ),
            (
                if hero.is_profession_valid() {
                    "    Status: QUALIFIED".to_string()
                } else {
                    "    Status: STATS TOO LOW".to_string()
                },
                if hero.is_profession_valid() {
                    COL_GREEN
                } else {
                    COL_RED
                },
            ),
        ];
        for (i, (text, col)) in lines.iter().enumerate() {
            Ui2dRenderer::push_text_shadow(
                &mut draws,
                &assets.font_small,
                346.0,
                84.0 + (i as f32) * 18.0,
                1.0,
                *col,
                text,
            );
        }

        // Derived vitals box
        ui.push_panel(&mut draws, 346.0, 178.0, 270.0, 42.0, COL_PANEL_DARK, [0.4, 0.36, 0.25, 0.9]);
        let vit_line = format!(
            "LVL:{}   HP:{}   STM:{}   SP:{}",
            hero.level, hero.max_hp, hero.max_stamina, hero.max_sp
        );
        Ui2dRenderer::push_text_shadow(
            &mut draws,
            &assets.font_small,
            356.0,
            186.0,
            1.0,
            COL_GREEN,
            &vit_line,
        );
        let kit = format!("Kit: {}", hero.profession.starting_kit_hint());
        Ui2dRenderer::push_text_shadow(
            &mut draws,
            &assets.font_small,
            356.0,
            202.0,
            1.0,
            COL_MUTED,
            &kit,
        );

        // Attributes panel (Up/Down select, Left/Right or +/- allocate)
        ui.push_panel(&mut draws, 220.0, 228.0, 240.0, 192.0, COL_PANEL_DARK, COL_BORDER);
        let pool_title = format!("ATTRIBUTES   Bonus Pts: {}", hero.bonus_points);
        Ui2dRenderer::push_text_shadow(
            &mut draws,
            &assets.font_small,
            230.0,
            236.0,
            1.0,
            COL_GOLD,
            &pool_title,
        );

        let mins = hero.profession.min_attributes();
        for (i, &kind) in AttributeKind::ALL.iter().enumerate() {
            let y = 256.0 + (i as f32) * 21.0;
            let sel = i == state.selected_attr;
            if sel {
                draws.push(ui.rect(224.0, y - 2.0, 232.0, 18.0, COL_HIGHLIGHT));
            }
            let val = hero.attributes.get(kind);
            let req = mins.get(kind);
            let col = if val < req {
                COL_RED
            } else if sel {
                COL_GOLD
            } else {
                COL_CREAM
            };
            let prefix = if sel { ">" } else { " " };
            let row = if req > 0 {
                format!("{prefix} {:<12} {:>3}  (min {})", kind.label(), val, req)
            } else {
                format!("{prefix} {:<12} {:>3}", kind.label(), val)
            };
            Ui2dRenderer::push_text_shadow(
                &mut draws,
                &assets.font_small,
                228.0,
                y,
                1.0,
                col,
                &row,
            );
        }

        // Racial resistances box
        ui.push_panel(&mut draws, 468.0, 228.0, 148.0, 192.0, COL_PANEL_DARK, COL_BORDER);
        Ui2dRenderer::push_text_shadow(
            &mut draws,
            &assets.font_small,
            478.0,
            236.0,
            1.0,
            COL_GOLD,
            "RESISTANCES",
        );
        let res = hero.race.resistances();
        let res_rows = [
            ("Fire", res.fire),
            ("Water", res.water),
            ("Air", res.air),
            ("Earth", res.earth),
            ("Mental", res.mental),
            ("Divine", res.divine),
        ];
        for (i, (label, val)) in res_rows.iter().enumerate() {
            let y = 258.0 + (i as f32) * 21.0;
            let txt = format!("{:<7} {:>+3}%", label, val);
            let col = if *val > 0 {
                COL_GREEN
            } else if *val < 0 {
                COL_RED
            } else {
                COL_MUTED
            };
            Ui2dRenderer::push_text_shadow(
                &mut draws,
                &assets.font_small,
                478.0,
                y,
                1.0,
                col,
                &txt,
            );
        }
    }

    // Bottom help strip
    ui.push_panel(&mut draws, 12.0, 440.0, 616.0, 32.0, COL_PANEL_DARK, COL_BORDER);
    Ui2dRenderer::push_text_shadow(
        &mut draws,
        &assets.font_small,
        22.0,
        450.0,
        1.0,
        COL_CREAM,
        "1-6 Slot | R Race | X Gender | F Class | T Portrait | Up/Dn Attr | Left/Right +/- Pts | Enter Start",
    );

    draws
}

/// Build 2D HUD + optional modal browser draw calls rendered transparently over the 3D world.
pub fn build_world_overlay_draws<'a>(
    ui: &'a Ui2dRenderer,
    assets: &'a RpgUiAssets,
    dbs: &RpgDatabases,
    party: &Party,
    state: &RpgUiState,
    level_name: &str,
    walk_mode: bool,
) -> Vec<UiDrawCall<'a>> {
    let mut draws = Vec::with_capacity(256);

    // 1. Compact HUD: top status strip + classic right-edge 6-portrait party sidebar
    if state.show_hud {
        let theme = ui.theme();
        let mode = if walk_mode { "WALK" } else { "FLY" };
        let bar = format!(
            "{} [{}] {}g | F:Act Y:Form X:Alch B:Book K:Fight E:Inv H:Help",
            level_name.rsplit('/').next().unwrap_or(level_name).trim_end_matches(".PVL"),
            mode,
            party.gold
        );
        if theme == UiTheme::Classic {
            if let Some(ref roof) = assets.classic_hud.main_roof {
                draws.push(UiDrawCall::sprite(roof, 0.0, 0.0, 526.0, 24.0));
            } else {
                ui.push_panel(&mut draws, 8.0, 6.0, 516.0, 22.0, [0.04, 0.04, 0.06, 0.78], COL_BORDER);
            }
            Ui2dRenderer::push_text_shadow(
                &mut draws,
                &assets.font_small,
                12.0,
                6.0,
                1.0,
                COL_GOLD,
                &bar,
            );
        } else {
            ui.push_panel(&mut draws, 8.0, 6.0, 516.0, 22.0, [0.04, 0.04, 0.06, 0.78], COL_BORDER);
            Ui2dRenderer::push_text_shadow(
                &mut draws,
                &assets.font_small,
                13.0,
                11.0,
                1.0,
                COL_GOLD,
                &bar,
            );
        }

        // Right-edge party strip (6 portrait cards)
        for (i, hero) in party.members.iter().enumerate() {
            let x = 530.0;
            let y = 6.0 + (i as f32) * 78.0;
            let sel = i == state.selected_slot;
            let hp_frac = (hero.hp as f32 / hero.max_hp.max(1) as f32).clamp(0.0, 1.0);
            let stam_frac = (hero.stamina as f32 / hero.max_stamina.max(1) as f32).clamp(0.0, 1.0);
            let sp_frac = if hero.max_sp > 0 {
                (hero.sp as f32 / hero.max_sp as f32).clamp(0.0, 1.0)
            } else {
                0.0
            };

            if theme == UiTheme::Classic {
                // Original Wizardry 8 bitmap portrait card (`PBACK.STI`) + vertical bitmap gauges
                if let Some(ref pback) = assets.classic_hud.portrait_back {
                    draws.push(UiDrawCall::sprite(pback, x, y, 104.0, 72.0));
                } else {
                    ui.push_panel(
                        &mut draws,
                        x,
                        y,
                        104.0,
                        72.0,
                        [0.04, 0.04, 0.06, 0.88],
                        if sel { COL_GOLD } else { COL_BORDER },
                    );
                }
                if sel {
                    draws.push(ui.rect(x, y, 104.0, 1.5, COL_GOLD));
                    draws.push(ui.rect(x, y + 70.5, 104.0, 1.5, COL_GOLD));
                    draws.push(ui.rect(x, y, 1.5, 72.0, COL_GOLD));
                    draws.push(ui.rect(x + 102.5, y, 1.5, 72.0, COL_GOLD));
                }
                if let Some(port) = assets.portrait_for(hero) {
                    draws.push(UiDrawCall::sprite(port, x + 5.0, y + 5.0, 36.0, 44.0));
                }
                if let Some((eff, _)) = hero.status {
                    let scol = eff.color();
                    draws.push(ui.rect(x + 5.0, y + 37.0, 36.0, 12.0, [0.05, 0.04, 0.08, 0.90]));
                    Ui2dRenderer::push_text_shadow(
                        &mut draws,
                        &assets.font_small,
                        x + 9.0,
                        y + 38.0,
                        1.0,
                        scol,
                        eff.tag(),
                    );
                }
                // Hero info beside portrait
                let short_class: String = hero.profession.name().chars().take(6).collect();
                Ui2dRenderer::push_text_shadow(
                    &mut draws,
                    &assets.font_small,
                    x + 44.0,
                    y + 7.0,
                    1.0,
                    COL_MUTED,
                    &short_class,
                );
                let hp_txt = if hero.bonus_points > 0 || hero.skill_points > 0 {
                    format!("HP{}+", hero.hp)
                } else {
                    format!("HP {}", hero.hp)
                };
                Ui2dRenderer::push_text_shadow(
                    &mut draws,
                    &assets.font_small,
                    x + 44.0,
                    y + 23.0,
                    1.0,
                    if hero.bonus_points > 0 || hero.skill_points > 0 {
                        COL_GOLD
                    } else {
                        COL_GREEN
                    },
                    &hp_txt,
                );
                let form_txt = format!("[{}]", hero.formation.short_char());
                Ui2dRenderer::push_text_shadow(
                    &mut draws,
                    &assets.font_small,
                    x + 44.0,
                    y + 38.0,
                    1.0,
                    COL_CYAN,
                    &form_txt,
                );
                // Hero name along the classic bottom nameplate
                let name_lbl: String = hero.name.chars().take(12).collect();
                Ui2dRenderer::push_text_shadow(
                    &mut draws,
                    &assets.font_small,
                    x + 6.0,
                    y + 55.0,
                    1.0,
                    if sel { COL_GOLD } else { COL_CREAM },
                    &name_lbl,
                );

                // Authentic Wizardry 8 vertical bitmap bars (`HEALTHBARWIDE`, `STAMINABARWIDE`, `MAGICBARWIDE`)
                let bars: [(&Option<GpuSprite>, f32, f32, [f32; 4]); 3] = [
                    (&assets.classic_hud.health_bar, hp_frac, x + 83.0, [0.24, 0.82, 0.36, 1.0]),
                    (&assets.classic_hud.stamina_bar, stam_frac, x + 89.5, [0.92, 0.76, 0.28, 1.0]),
                    (&assets.classic_hud.magic_bar, sp_frac, x + 96.0, [0.26, 0.64, 0.98, 1.0]),
                ];
                let bar_y = y + 5.0;
                let bar_h = 46.0;
                for (sprite_opt, frac, bx, fallback_col) in bars {
                    draws.push(ui.rect(bx, bar_y, 5.0, bar_h, [0.04, 0.04, 0.06, 0.92]));
                    let fill_h = (bar_h * frac).max(0.0);
                    if fill_h > 0.5 {
                        let fy = bar_y + (bar_h - fill_h);
                        if let Some(sp) = sprite_opt {
                            draws.push(UiDrawCall {
                                sprite: sp,
                                x: bx,
                                y: fy,
                                w: 5.0,
                                h: fill_h,
                                uv: [0.0, 1.0 - frac, 1.0, 1.0],
                                color: [1.0, 1.0, 1.0, 1.0],
                                extra_color: [0.0; 4],
                                vparams: [0.0; 4],
                                quad: None,
                            });
                        } else {
                            draws.push(ui.rect(bx, fy, 5.0, fill_h, fallback_col));
                        }
                    }
                }
            } else {
                // Vector SDF Gothic-Bronze or Flat Minimal card layout
                ui.push_panel(
                    &mut draws,
                    x,
                    y,
                    104.0,
                    72.0,
                    [0.04, 0.04, 0.06, 0.84],
                    if sel { COL_GOLD } else { [0.42, 0.36, 0.24, 0.85] },
                );
                if theme == UiTheme::Vector {
                    // Recessed bronze portrait bezel
                    ui.push_panel(
                        &mut draws,
                        x + 3.0,
                        y + 3.0,
                        38.0,
                        46.0,
                        [0.02, 0.02, 0.03, 0.95],
                        if sel { COL_GOLD } else { COL_BORDER },
                    );
                }
                if let Some(port) = assets.portrait_for(hero) {
                    draws.push(UiDrawCall::sprite(port, x + 5.0, y + 5.0, 34.0, 42.0));
                }
                if let Some((eff, _)) = hero.status {
                    let scol = eff.color();
                    draws.push(ui.rect(x + 4.0, y + 36.0, 36.0, 12.0, [0.05, 0.04, 0.08, 0.90]));
                    Ui2dRenderer::push_text_shadow(
                        &mut draws,
                        &assets.font_small,
                        x + 9.0,
                        y + 37.0,
                        1.0,
                        scol,
                        eff.tag(),
                    );
                }
                let short_name: String = format!(
                    "{} [{}]",
                    hero.name.chars().take(6).collect::<String>(),
                    hero.formation.short_char()
                );
                Ui2dRenderer::push_text_shadow(
                    &mut draws,
                    &assets.font_small,
                    x + 43.0,
                    y + 6.0,
                    1.0,
                    COL_CREAM,
                    &short_name,
                );
                let short_class: String = hero.profession.name().chars().take(9).collect();
                Ui2dRenderer::push_text_shadow(
                    &mut draws,
                    &assets.font_small,
                    x + 43.0,
                    y + 20.0,
                    1.0,
                    COL_MUTED,
                    &short_class,
                );
                let hp_txt = if hero.bonus_points > 0 || hero.skill_points > 0 {
                    format!("HP {} +", hero.hp)
                } else {
                    format!("HP {}", hero.hp)
                };
                Ui2dRenderer::push_text_shadow(
                    &mut draws,
                    &assets.font_small,
                    x + 43.0,
                    y + 34.0,
                    1.0,
                    if hero.bonus_points > 0 || hero.skill_points > 0 {
                        COL_GOLD
                    } else {
                        COL_GREEN
                    },
                    &hp_txt,
                );
                // Glossy Vector (or Flat) HP, Stamina & SP gauges
                let hp_col = if hp_frac < 0.30 {
                    [0.92, 0.24, 0.22, 0.98]
                } else if hp_frac < 0.60 {
                    [0.94, 0.72, 0.22, 0.98]
                } else {
                    [0.24, 0.82, 0.36, 0.98]
                };
                ui.push_vector_gauge(
                    &mut draws,
                    x + 4.0,
                    y + 52.0,
                    96.0,
                    6.0,
                    hp_frac,
                    hp_col,
                    [0.14, 0.05, 0.05, 0.92],
                );
                ui.push_vector_gauge(
                    &mut draws,
                    x + 4.0,
                    y + 59.0,
                    96.0,
                    4.5,
                    stam_frac,
                    [0.92, 0.76, 0.28, 0.96],
                    [0.14, 0.11, 0.04, 0.92],
                );
                ui.push_vector_gauge(
                    &mut draws,
                    x + 4.0,
                    y + 64.5,
                    96.0,
                    4.5,
                    sp_frac,
                    [0.26, 0.64, 0.98, 0.98],
                    [0.05, 0.08, 0.18, 0.92],
                );
            }
        }
    }

    // 2. Active modal window (Inventory/Dialogue/Shop/Automap/Quests/Lockpick/Combat rendered in main.rs)
    match state.overlay {
        WorldOverlay::None
        | WorldOverlay::Inventory
        | WorldOverlay::Formation
        | WorldOverlay::Dialogue
        | WorldOverlay::Shop
        | WorldOverlay::Automap
        | WorldOverlay::WorldMap
        | WorldOverlay::Quests
        | WorldOverlay::Skills
        | WorldOverlay::Lockpick
        | WorldOverlay::Combat
        | WorldOverlay::SaveManager
        | WorldOverlay::Alchemy
        | WorldOverlay::Camp
        | WorldOverlay::CampaignVictory
        | WorldOverlay::PauseMenu
        | WorldOverlay::Settings => {}
        WorldOverlay::Party => {
            build_party_modal(&mut draws, ui, assets, party, state);
        }
        WorldOverlay::Items => {
            build_items_modal(&mut draws, ui, assets, dbs, state);
        }
        WorldOverlay::Spells => {
            build_spells_modal(&mut draws, ui, assets, dbs, state);
        }
        WorldOverlay::Monsters => {
            build_monsters_modal(&mut draws, ui, assets, dbs, state);
        }
        WorldOverlay::Help => {
            build_help_modal(&mut draws, ui, assets);
        }
    }

    draws
}

fn build_party_modal<'a>(
    draws: &mut Vec<UiDrawCall<'a>>,
    ui: &'a Ui2dRenderer,
    assets: &'a RpgUiAssets,
    party: &Party,
    state: &RpgUiState,
) {
    ui.push_panel(draws, 16.0, 36.0, 512.0, 428.0, COL_PANEL_DARK, COL_GOLD);
    Ui2dRenderer::push_text_shadow(
        draws,
        &assets.font_large,
        28.0,
        44.0,
        1.0,
        COL_GOLD,
        "PARTY SHEET (Keys 1-6 select hero, C edit party, P close)",
    );

    if let Some(hero) = party.members.get(state.selected_slot) {
        if let Some(port) = assets.portrait_for(hero) {
            ui.push_panel(draws, 28.0, 74.0, 102.0, 126.0, COL_PANEL_BG, COL_GOLD);
            draws.push(UiDrawCall::sprite(port, 31.0, 77.0, 96.0, 120.0));
        }

        let title = format!(
            "{} - Lvl {} {} {} {}",
            hero.name,
            hero.level,
            hero.gender.label(),
            hero.race.name(),
            hero.profession.name()
        );
        Ui2dRenderer::push_text_shadow(draws, &assets.font_large, 144.0, 74.0, 1.0, COL_CREAM, &title);
        let vit = format!(
            "HP: {}/{}   Stamina: {}/{}   SP: {}/{}   School: {}",
            hero.hp,
            hero.max_hp,
            hero.stamina,
            hero.max_stamina,
            hero.sp,
            hero.max_sp,
            hero.profession.spell_school().label()
        );
        Ui2dRenderer::push_text_shadow(draws, &assets.font_small, 144.0, 100.0, 1.0, COL_GREEN, &vit);
        let kit = format!("Starting Kit: {}", hero.profession.starting_kit_hint());
        Ui2dRenderer::push_text_shadow(draws, &assets.font_small, 144.0, 118.0, 1.0, COL_CYAN, &kit);

        // Two-column Attributes + Resistances
        for (i, &kind) in AttributeKind::ALL.iter().enumerate() {
            let y = 146.0 + (i as f32) * 18.0;
            let row = format!("{:<14} {:>3}", kind.label(), hero.attributes.get(kind));
            Ui2dRenderer::push_text_shadow(draws, &assets.font_small, 144.0, y, 1.0, COL_CREAM, &row);
        }

        let res = hero.race.resistances();
        let r_list = [
            ("Fire Res", res.fire),
            ("Water Res", res.water),
            ("Air Res", res.air),
            ("Earth Res", res.earth),
            ("Mental Res", res.mental),
            ("Divine Res", res.divine),
        ];
        for (i, (name, val)) in r_list.iter().enumerate() {
            let y = 146.0 + (i as f32) * 18.0;
            let row = format!("{:<11} {:>+3}%", name, val);
            Ui2dRenderer::push_text_shadow(draws, &assets.font_small, 336.0, y, 1.0, COL_MUTED, &row);
        }
    }

    // Bottom roster summary table
    ui.push_panel(draws, 28.0, 292.0, 488.0, 158.0, COL_PANEL_BG, COL_BORDER);
    Ui2dRenderer::push_text_shadow(
        draws,
        &assets.font_small,
        36.0,
        300.0,
        1.0,
        COL_GOLD,
        "#  NAME        RACE        CLASS       HP     STM    SP",
    );
    for (i, m) in party.members.iter().enumerate() {
        let y = 320.0 + (i as f32) * 20.0;
        let sel = i == state.selected_slot;
        if sel {
            draws.push(ui.rect(32.0, y - 2.0, 480.0, 17.0, COL_HIGHLIGHT));
        }
        let row = format!(
            "{}  {:<11} {:<11} {:<11} {:>3}    {:>3}    {:>3}",
            i + 1,
            m.name,
            m.race.name(),
            m.profession.name(),
            m.max_hp,
            m.max_stamina,
            m.max_sp
        );
        Ui2dRenderer::push_text_shadow(
            draws,
            &assets.font_small,
            36.0,
            y,
            1.0,
            if sel { COL_GOLD } else { COL_CREAM },
            &row,
        );
    }
}

pub const BROWSER_PAGE_ROWS: usize = 18;

fn build_items_modal<'a>(
    draws: &mut Vec<UiDrawCall<'a>>,
    ui: &'a Ui2dRenderer,
    assets: &'a RpgUiAssets,
    dbs: &RpgDatabases,
    state: &RpgUiState,
) {
    ui.push_panel(draws, 16.0, 36.0, 512.0, 428.0, COL_PANEL_DARK, COL_GOLD);
    let total = dbs.items.items.len();
    let end = (state.list_scroll + BROWSER_PAGE_ROWS).min(total);
    let hdr = format!(
        "ITEMS.DBS ({} items) - Showing {}-{}  [Up/Dn/PgUp/PgDn, I close]",
        total,
        state.list_scroll + 1,
        end
    );
    Ui2dRenderer::push_text_shadow(draws, &assets.font_small, 26.0, 46.0, 1.0, COL_GOLD, &hdr);
    Ui2dRenderer::push_text_shadow(
        draws,
        &assets.font_small,
        26.0,
        66.0,
        1.0,
        COL_CYAN,
        "ID   NAME                     TYPE        DMG/AC   WT(lb)   GOLD",
    );

    for (row_idx, item) in dbs.items.items[state.list_scroll..end].iter().enumerate() {
        let y = 86.0 + (row_idx as f32) * 20.0;
        if row_idx % 2 == 1 {
            draws.push(ui.rect(22.0, y - 2.0, 500.0, 18.0, [1.0, 1.0, 1.0, 0.03]));
        }
        let stat = if item.max_damage > 0 {
            format!("{}-{}", item.min_damage, item.max_damage)
        } else if item.armor_class != 0 {
            format!("AC {:+}", item.armor_class)
        } else {
            "-".to_string()
        };
        let name_trunc: String = item.name.chars().take(23).collect();
        let line = format!(
            "{:>3}  {:<24} {:<11} {:<8} {:>5.1}  {:>6}",
            item.id,
            name_trunc,
            item.category_label(),
            stat,
            item.weight_lbs(),
            item.price
        );
        Ui2dRenderer::push_text_shadow(draws, &assets.font_small, 26.0, y, 1.0, COL_CREAM, &line);
    }
}

/// Renders the classic Wizardry 8 **Compass Rose**, **Enemy Proximity Eye** (Green/Yellow/Red),
/// **Time-of-Day Badge**, and active **Traveling Spell Buff `.STI` Icons** on the 3D HUD!
pub fn push_classic_hud_widgets<'a>(
    draws: &mut Vec<UiDrawCall<'a>>,
    ui: &'a Ui2dRenderer,
    assets: &'a RpgUiAssets,
    camera_yaw: f32,
    nearest_enemy_dist: Option<f32>,
    time_label: &str,
    buffs: &ActiveBuffs,
) {
    let deg = camera_yaw.to_degrees().rem_euclid(360.0);
    // FlyCamera forward_xz = (cos(yaw), sin(yaw)) where -Z is North (yaw = -90 deg = 270 deg)
    let dirs = ["E", "SE", "S", "SW", "W", "NW", "N", "NE"];
    let dir_idx = (((deg + 22.5) / 45.0).floor() as usize) % 8;
    let compass = format!("[{}] {}", dirs[dir_idx], time_label);
    let (eye_col, eye_txt, eye_flat) = match nearest_enemy_dist {
        Some(d) if d < 1700.0 => (COL_RED, "DANGER", "EYE:RED"),
        Some(d) if d < 4200.0 => ([0.98, 0.82, 0.24, 1.0], "ALERT", "EYE:YEL"),
        _ => (COL_GREEN, "CLEAR", "EYE:GRN"),
    };

    match ui.theme() {
        UiTheme::Vector => {
            // 1. Resolution-independent Vector Bronze Compass Rose + Time-of-Day pill
            ui.push_panel(draws, 412.0, 32.0, 112.0, 24.0, [0.04, 0.04, 0.06, 0.86], COL_BORDER);
            ui.push_vector_compass(draws, 425.0, 44.0, 10.5, camera_yaw, COL_GOLD);
            Ui2dRenderer::push_text_shadow(draws, &assets.font_small, 439.0, 39.0, 1.0, COL_GOLD, &compass);

            // 2. Vector Glowing Enemy Proximity Eye
            ui.push_panel(draws, 332.0, 32.0, 76.0, 24.0, [0.04, 0.04, 0.06, 0.86], eye_col);
            ui.push_vector_eye(draws, 345.0, 44.0, 9.5, eye_col, COL_BORDER);
            Ui2dRenderer::push_text_shadow(draws, &assets.font_small, 358.0, 39.0, 1.0, eye_col, eye_txt);
        }
        UiTheme::Classic => {
            // 1. Authentic Wizardry 8 bitmap compass (`COMPASS.STI` + `COMPASSRIM.STI`) + rotating needle
            let cx = 496.0;
            let cy = 54.0;
            if let Some(ref dial) = assets.classic_hud.compass_dial {
                draws.push(UiDrawCall::sprite(dial, cx - 24.0, cy - 24.0, 48.0, 48.0));
            }
            if let Some(ref rim) = assets.classic_hud.compass_rim {
                draws.push(UiDrawCall::sprite(rim, cx - 24.0, cy - 24.0, 48.0, 48.0));
            }
            let (sy, cy_ang) = camera_yaw.sin_cos();
            ui.push_line(draws, cx, cy, cx + cy_ang * 15.0, cy + sy * 15.0, 2.0, [0.98, 0.34, 0.24, 1.0]);
            ui.push_line(draws, cx, cy, cx - cy_ang * 8.0, cy - sy * 8.0, 1.4, [0.88, 0.82, 0.68, 0.92]);

            // 2. Classic bitmap-textured Time-of-Day & Threat Eye plaques beside the compass
            ui.push_panel(draws, 386.0, 28.0, 82.0, 22.0, [0.04, 0.04, 0.06, 0.90], COL_BORDER);
            Ui2dRenderer::push_text_shadow(draws, &assets.font_small, 393.0, 34.0, 1.0, COL_GOLD, &compass);

            ui.push_panel(draws, 386.0, 52.0, 82.0, 22.0, [0.04, 0.04, 0.06, 0.90], eye_col);
            draws.push(ui.rect(392.0, 59.0, 8.0, 8.0, eye_col));
            Ui2dRenderer::push_text_shadow(draws, &assets.font_small, 404.0, 58.0, 1.0, eye_col, eye_txt);
        }
        UiTheme::Flat => {
            // Clean minimal flat-bordered pills
            ui.push_panel(draws, 418.0, 32.0, 106.0, 20.0, [0.04, 0.04, 0.06, 0.80], COL_BORDER);
            Ui2dRenderer::push_text_shadow(draws, &assets.font_small, 424.0, 37.0, 1.0, COL_GOLD, &compass);

            ui.push_panel(draws, 340.0, 32.0, 74.0, 20.0, [0.04, 0.04, 0.06, 0.80], eye_col);
            draws.push(ui.rect(345.0, 38.0, 8.0, 8.0, eye_col));
            Ui2dRenderer::push_text_shadow(draws, &assets.font_small, 356.0, 37.0, 1.0, eye_col, eye_flat);
        }
    }

    // 3. Active Traveling Spell Buff `.STI` Icons (`x = 10.., y = 32`)
    let active_list: [(&str, f32); 5] = [
        ("LIGHT", buffs.light_secs),
        ("ARMOR_PLATE", buffs.armorplate_secs),
        ("ENCHANTED_BLADE", buffs.enchanted_blade_secs),
        ("MAGIC_SCREEN", buffs.magic_screen_secs),
        ("DETECT_SECRET", buffs.detect_secrets_secs),
    ];
    let mut bx = 10.0f32;
    for (tag, secs) in active_list {
        if secs <= 0.0 {
            continue;
        }
        ui.push_panel(draws, bx, 32.0, 24.0, 24.0, COL_PANEL_DARK, COL_CYAN);
        if let Some(sp) = assets.buff_icons.get(tag) {
            draws.push(UiDrawCall::sprite(sp, bx + 2.0, 34.0, 20.0, 20.0));
        }
        bx += 28.0;
    }
}

/// Renders a glowing golden `[SEARCHING]` badge on the HUD when Search Mode (`U`) is active.
pub fn push_search_mode_badge<'a>(
    draws: &mut Vec<UiDrawCall<'a>>,
    ui: &'a Ui2dRenderer,
    assets: &'a RpgUiAssets,
) {
    ui.push_panel(draws, 152.0, 32.0, 84.0, 20.0, [0.16, 0.13, 0.04, 0.88], COL_GOLD);
    Ui2dRenderer::push_text_shadow(draws, &assets.font_small, 160.0, 37.0, 1.0, COL_GOLD, "SEARCHING");
}

fn build_spells_modal<'a>(
    draws: &mut Vec<UiDrawCall<'a>>,
    ui: &'a Ui2dRenderer,
    assets: &'a RpgUiAssets,
    dbs: &RpgDatabases,
    state: &RpgUiState,
) {
    ui.push_panel(draws, 16.0, 36.0, 512.0, 428.0, COL_PANEL_DARK, COL_GOLD);
    Ui2dRenderer::push_text_shadow(
        draws,
        &assets.font_small,
        26.0,
        45.0,
        1.0,
        COL_GOLD,
        "SPELLBOOK & UTILITY CASTING  [Click or Press 1-9 to Cast | Wheel Scroll 150 Spells | B Close]",
    );

    // Top half: Out-of-Combat Castable Utility Spells (3x3 clickable grid, y = 64..178)
    ui.push_panel(draws, 24.0, 62.0, 496.0, 118.0, COL_PANEL_BG, COL_BORDER);
    for (i, &sp) in UtilitySpell::ALL.iter().enumerate() {
        let col_i = i % 3;
        let row_i = i / 3;
        let x = 28.0 + (col_i as f32) * 163.0;
        let y = 66.0 + (row_i as f32) * 36.0;
        ui.push_panel(draws, x, y, 159.0, 33.0, [0.08, 0.09, 0.14, 0.90], COL_CYAN);
        let top = format!("[{}] {} ({}SP)", i + 1, sp.name(), sp.sp_cost());
        Ui2dRenderer::push_text_shadow(draws, &assets.font_small, x + 4.0, y + 4.0, 1.0, COL_GOLD, &top);
        let desc: String = sp.description().chars().take(24).collect();
        Ui2dRenderer::push_text_shadow(draws, &assets.font_small, x + 4.0, y + 18.0, 1.0, COL_CREAM, &desc);
    }

    // Bottom half: All 150 SPELLTABLES.DBS records (`y = 186..456`, 12 visible rows)
    let total = dbs.spells.spells.len();
    let page = 12usize;
    let end = (state.list_scroll + page).min(total);
    let hdr = format!(
        "SPELLTABLES.DBS ({} spells) - Showing {}-{}  [Up/Dn/Wheel]",
        total,
        state.list_scroll + 1,
        end
    );
    Ui2dRenderer::push_text_shadow(draws, &assets.font_small, 26.0, 186.0, 1.0, COL_CYAN, &hdr);

    for (row_idx, sp) in dbs.spells.spells[state.list_scroll..end].iter().enumerate() {
        let y = 204.0 + (row_idx as f32) * 20.5;
        if row_idx % 2 == 1 {
            draws.push(ui.rect(22.0, y - 2.0, 500.0, 18.0, [1.0, 1.0, 1.0, 0.03]));
        }
        let col = match sp.realm {
            SpellRealm::Fire => [1.0, 0.62, 0.42, 1.0],
            SpellRealm::Water => [0.46, 0.80, 1.0, 1.0],
            SpellRealm::Air => [0.82, 0.92, 1.0, 1.0],
            SpellRealm::Earth => [0.76, 0.88, 0.52, 1.0],
            SpellRealm::Mental => [0.90, 0.62, 0.98, 1.0],
            SpellRealm::Divine => COL_GOLD,
            SpellRealm::Unknown(_) => COL_MUTED,
        };
        let name_trunc: String = sp.name.chars().take(23).collect();
        let line = format!(
            "{:>3}  {:<24} {:<8}  {}   {:>3}   {}",
            sp.id,
            name_trunc,
            sp.realm.label(),
            sp.level,
            sp.sp_cost,
            sp.target_label()
        );
        Ui2dRenderer::push_text_shadow(draws, &assets.font_small, 26.0, y, 1.0, col, &line);
    }
}

fn build_monsters_modal<'a>(
    draws: &mut Vec<UiDrawCall<'a>>,
    ui: &'a Ui2dRenderer,
    assets: &'a RpgUiAssets,
    dbs: &RpgDatabases,
    state: &RpgUiState,
) {
    ui.push_panel(draws, 16.0, 36.0, 512.0, 428.0, COL_PANEL_DARK, COL_GOLD);
    let total = dbs.monsters.monsters.len();
    let end = (state.list_scroll + BROWSER_PAGE_ROWS).min(total);
    let hdr = format!(
        "MONSTERS.DBS ({} foes | {} NPCs | {} Facts) - {}-{} [O close]",
        total,
        dbs.npcs.npcs.len(),
        dbs.facts.facts.len(),
        state.list_scroll + 1,
        end
    );
    Ui2dRenderer::push_text_shadow(draws, &assets.font_small, 26.0, 46.0, 1.0, COL_GOLD, &hdr);
    Ui2dRenderer::push_text_shadow(
        draws,
        &assets.font_small,
        26.0,
        66.0,
        1.0,
        COL_CYAN,
        "ID  MONSTER NAME         LVL  HP   AC    XP     3D MODEL (.MLS)",
    );

    for (row_idx, m) in dbs.monsters.monsters[state.list_scroll..end].iter().enumerate() {
        let y = 86.0 + (row_idx as f32) * 20.0;
        if row_idx % 2 == 1 {
            draws.push(ui.rect(22.0, y - 2.0, 500.0, 18.0, [1.0, 1.0, 1.0, 0.03]));
        }
        let name_trunc: String = m.name.chars().take(19).collect();
        let mls_trunc: String = m.model_stem.chars().take(16).collect();
        let line = format!(
            "{:>3} {:<20} {:>2} {:>4}  {:>2} {:>6}  {}",
            m.id, name_trunc, m.level, m.hp, m.armor_class, m.xp_value, mls_trunc
        );
        Ui2dRenderer::push_text_shadow(draws, &assets.font_small, 26.0, y, 1.0, COL_CREAM, &line);
    }
}

fn build_help_modal<'a>(
    draws: &mut Vec<UiDrawCall<'a>>,
    ui: &'a Ui2dRenderer,
    assets: &'a RpgUiAssets,
) {
    ui.push_panel(draws, 46.0, 56.0, 456.0, 368.0, COL_PANEL_DARK, COL_GOLD);
    Ui2dRenderer::push_text_shadow(
        draws,
        &assets.font_large,
        62.0,
        66.0,
        1.0,
        COL_GOLD,
        "WIZRUSTY8 CONTROLS (Press H to close)",
    );
    let help_lines = [
        "W/A/S/D + Drag      Walk / Strafe / Look (G Walk<->Fly, N Landmark)",
        "Esc                 Pause Menu & Audio/Video/Gameplay Settings",
        "[ / ]               Cycle all 34 levels   |   M Mute | F6 Time-of-Day",
        "",
        "--- COMBAT, FORMATION, ALCHEMY & 3D INTERACTABLES ---",
        "Y (or G in Combat)  5-Zone Party Formation Wheel (Front/L/R/Ctr/Rear)",
        "K (or walk close)   Live 3D Combat (A Atk | S/D Spells | F Spc | Enter)",
        "E / X               7-Slot Equipment & Pack / Alchemy Mixing Bench",
        "F                   Interact (3D Swinging Doors, Chests, Portals, NPCs)",
        "Z / L               Skills & Level-Up Sheet / Quest Journal & Trophies",
        "",
        "--- AUTOMAP, SHOPS, DIALOGUE, SPELLBOOK & SAVES ---",
        "Tab / V             Toggle Corner Minimap / Full Automap (Wheel Zoom)",
        "J (or S in Talk)    Merchant Buy/Sell Shop (13 NPC.DBS merchants)",
        "T / R (in Talk)     .NSF NPC Dialogue / Recruit iconic RPCs",
        "B / R (in 3D)       Utility Spellbook (1-9 Cast) / Make Camp & Rest",
        "U / F5 / F8 / F9    Search Mode (Secrets) | Quicksave / Save Mgr / Load",
    ];
    for (i, line) in help_lines.iter().enumerate() {
        let col = if line.starts_with("---") {
            COL_GOLD
        } else {
            COL_CREAM
        };
        Ui2dRenderer::push_text_shadow(
            draws,
            &assets.font_small,
            62.0,
            96.0 + (i as f32) * 17.5,
            1.0,
            col,
            line,
        );
    }
}
