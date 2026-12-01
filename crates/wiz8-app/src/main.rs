mod gameplay_ui;
mod map_shop_ui;
mod rpg_ui;
mod settings_ui;

use clap::Parser;
use gameplay_ui::{
    build_alchemy_modal, build_camp_modal, build_campaign_victory_modal, build_combat_modal,
    build_dialogue_modal, build_formation_modal, build_inventory_modal, build_lockpick_modal,
    build_quest_journal_modal, build_save_manager_modal, build_skills_levelup_modal,
    hit_test_camp_modal, push_floating_popups_and_flash, push_world_prompts, DialogueSession,
    FloatingPopup,
};
use glam::Vec3;
use map_shop_ui::{
    build_automap_modal, build_shop_modal, build_world_map_modal, hit_test_world_map,
    push_corner_minimap, ShopMode, ShopUiState, DOMINUS_REGIONS, SHOP_PAGE_ROWS,
};
use rpg_ui::{
    build_party_creation_draws, build_world_overlay_draws, push_classic_hud_widgets,
    push_search_mode_badge, RpgDatabases, RpgUiAssets, RpgUiState, WorldOverlay, BROWSER_PAGE_ROWS,
};
use settings_ui::{
    build_pause_menu_modal, build_settings_modal, hit_test_action_dock, hit_test_pause_menu,
    hit_test_settings, push_action_dock, push_water_overlay, SettingsClick, UserSettings,
    PAUSE_MENU_ITEMS, SETTINGS_ROW_COUNT,
};
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::window::{Window, WindowId};
use wiz8_audio::{ambient_for_level, music_for_level, AudioEngine, SfxKind, VoiceCue};
use wiz8_formats::fact_db::FactDb;
use wiz8_formats::font::BitmapFont;
use wiz8_formats::items_db::ItemsDb;
use wiz8_formats::levels_db::LevelsDb;
use wiz8_formats::mon::parse_mon;
use wiz8_formats::monsters_db::MonstersDb;
use wiz8_formats::npc_db::NpcDb;
use wiz8_formats::nsf::NsfScript;
use wiz8_formats::pvl::PvlLevel;
use wiz8_formats::spells_db::SpellsDb;
use wiz8_formats::sti::StiImage;
use wiz8_formats::strings::StringTable;
use wiz8_formats::wpt::WptGraph;
use wiz8_render::collision::{EYE_HEIGHT, GRAVITY, JUMP_VELOCITY, MAX_STEP_UP, PLAYER_RADIUS};
use wiz8_render::ui2d::{GpuSprite, Ui2dRenderer, UiDrawCall, VIRTUAL_HEIGHT, VIRTUAL_WIDTH};
use wiz8_render::world3d::{FlyCamera, GpuLevelScene, InteractableKind, World3dRenderer};
use wiz8_rules::{
    assemble_gadget, cast_utility_spell, coat_equipped_weapon, execute_camp_rest,
    find_boss_by_label, find_nsf_quest_reward, find_rpc_for_nsf, mix_alchemy_recipe, ActiveBuffs,
    AlchemyRecipe, AttributeKind, CampDuration, CombatEnemy, CombatOutcome, CombatSpell,
    CombatState, EnemyAbility, EnemyRange, Faction, FactionLedger, FormationZone, GadgetBlueprint,
    InventoryItem, LockpickOutcome, LockpickState, Party, PlannedAction, QuestJournal,
    SaveSlotMeta, SaveSnapshot, SkillKind, UtilitySpell, WeaponCoat, ZoneSafety,
};
use wiz8_vfs::Wiz8Vfs;

#[derive(Parser, Debug)]
#[command(
    name = "wizardry8-redo",
    about = "WizRusty8 — Clean-room Rust engine for Wizardry 8 (Milestone 4: Combat, Spells, Inventory, .NSF Dialogue, Loot & Save/Load)"
)]
struct Cli {
    /// Path to your local Wizardry 8 installation (contains Data/, Levels/, Patches/).
    /// Falls back to WIZ8_DATA_DIR env var or E:\GOG Games\Wizardry 8.
    #[arg(long)]
    data_dir: Option<PathBuf>,

    /// Optional level filter to jump straight into 3D exploration (e.g. MONASTERY1, ARNIKA2, TRYNNIE1).
    #[arg(long)]
    level: Option<String>,

    /// Start directly in the interactive Party Creation screen.
    #[arg(long)]
    party_creation: bool,

    /// List all 34 discovered Wizardry 8 levels and exit.
    #[arg(long)]
    list_levels: bool,

    /// Verify all core assets, 34 PVL levels, 35 WPT waypoints, .MON models, .DBS databases, and .NSF scripts headlessly.
    #[arg(long)]
    headless_check: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AppScreen {
    MainMenu,
    PartyCreation,
    World3d,
}

#[derive(Debug, Clone)]
enum NearbyTarget {
    Chest { idx: usize, name: String, locked: bool },
    Door { idx: usize, name: String, locked: bool, required_key: Option<String> },
    Switch { idx: usize, name: String, position: Vec3 },
    ZonePortal { name: String, target_level: String },
    SecretStash { idx: usize, name: String },
    Npc { label: String, npc_script: Option<String> },
    Enemy { idx: usize, label: String, mon_key: String },
}

struct MainMenuAssets {
    bg: GpuSprite,
    panel: GpuSprite,
    btn_normal: Vec<GpuSprite>,
    btn_highlight: Vec<GpuSprite>,
    btn_depressed: Vec<GpuSprite>,
}

const MENU_BTN_X: f32 = 147.0;
const MENU_BTN_Y0: f32 = 186.0;
const MENU_BTN_STEP_Y: f32 = 38.0;
const MENU_BTN_W: f32 = 346.0;
const MENU_BTN_H: f32 = 44.0;
const QUICKSAVE_PATH: &str = "saves/quicksave.w8s";

struct GpuState {
    window: Arc<Window>,
    surface: wgpu::Surface<'static>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    config: wgpu::SurfaceConfiguration,
    ui: Ui2dRenderer,
    world: World3dRenderer,
    menu: MainMenuAssets,
    rpg_ui: RpgUiAssets,
    scene: Option<GpuLevelScene>,
}

struct Wiz8App {
    vfs: Wiz8Vfs,
    audio: AudioEngine,
    dbs: RpgDatabases,
    nsf_keys: Vec<String>,
    party: Party,
    ui_state: RpgUiState,
    settings: UserSettings,
    settings_open_on_main_menu: bool,
    pause_row: usize,
    settings_row: usize,
    camp_row: usize,
    search_mode: bool,
    hovered_dock_btn: Option<usize>,
    show_minimap: bool,
    automap_zoom: f32,
    shop_state: ShopUiState,
    journal: QuestJournal,
    factions: FactionLedger,
    asked_topics: HashSet<String>,
    discovered_zones: HashSet<String>,
    world_map_row: usize,
    active_buffs: ActiveBuffs,
    save_slots: Vec<SaveSlotMeta>,
    selected_save_slot: usize,
    selected_alchemy_idx: usize,
    workshop_tab: usize,
    floating_popups: Vec<FloatingPopup>,
    screen_flash: Option<([f32; 3], f32)>,
    lockpick: Option<(usize, LockpickState)>,
    skills_row: usize,
    combat: Option<CombatState>,
    combat_camera_target: Option<Vec3>,
    combat_cooldown_until: Instant,
    dialogue: Option<DialogueSession>,
    selected_bp_idx: usize,
    defeated_actors: HashSet<String>,
    opened_chests: HashSet<String>,
    toast: Option<(String, Instant)>,
    rng_counter: u64,
    level_keys: Vec<String>,
    current_level_idx: usize,
    current_landmark_idx: usize,
    initial_level: Option<String>,
    start_party_creation: bool,
    screen: AppScreen,
    walk_mode: bool,
    gpu: Option<GpuState>,
    camera: FlyCamera,
    step_dist_accum: f32,
    step_counter: usize,
    head_bob_phase: f32,
    head_bob_offset: f32,
    prev_grounded: bool,
    keys_down: HashSet<KeyCode>,
    hovered_btn: Option<usize>,
    pressed_btn: Option<usize>,
    mouse_dragging: bool,
    last_mouse: Option<(f64, f64)>,
    start_time: Instant,
    last_frame: Instant,
}

impl Wiz8App {
    fn new(vfs: Wiz8Vfs, initial_level: Option<String>, start_party_creation: bool) -> Self {
        let level_keys = vfs.list("Levels/", Some(".PVL"));
        let nsf_keys = vfs.list("Data/NPC SCRIPTS/", Some(".NSF"));
        let default_idx = level_keys
            .iter()
            .position(|k| k.contains("MONASTERY1"))
            .unwrap_or(0);
        let dbs = RpgDatabases::load(&vfs);
        let settings = UserSettings::load();
        let mut audio = AudioEngine::new();
        audio.set_volumes(
            settings.master_volume,
            settings.music_volume,
            settings.sfx_volume,
            settings.ambient_volume,
        );
        let show_minimap = settings.show_minimap;
        let now = Instant::now();
        Self {
            vfs,
            audio,
            dbs,
            nsf_keys,
            party: Party::default_starter(),
            ui_state: RpgUiState::default(),
            settings,
            settings_open_on_main_menu: false,
            pause_row: 0,
            settings_row: 0,
            camp_row: 1,
            search_mode: false,
            hovered_dock_btn: None,
            show_minimap,
            automap_zoom: 1.0,
            shop_state: ShopUiState::default(),
            journal: QuestJournal::new(),
            factions: FactionLedger::new(),
            asked_topics: HashSet::new(),
            discovered_zones: HashSet::from(["MONASTERY1".to_string()]),
            world_map_row: 0,
            active_buffs: ActiveBuffs::default(),
            save_slots: SaveSnapshot::list_slots(),
            selected_save_slot: 0,
            selected_alchemy_idx: 0,
            workshop_tab: 0,
            floating_popups: Vec::new(),
            screen_flash: None,
            lockpick: None,
            skills_row: 0,
            combat: None,
            combat_camera_target: None,
            combat_cooldown_until: now,
            dialogue: None,
            selected_bp_idx: 0,
            defeated_actors: HashSet::new(),
            opened_chests: HashSet::new(),
            toast: None,
            rng_counter: 1,
            level_keys,
            current_level_idx: default_idx,
            current_landmark_idx: 0,
            initial_level,
            start_party_creation,
            screen: AppScreen::MainMenu,
            walk_mode: true,
            gpu: None,
            camera: FlyCamera::new([0.0, 400.0, 0.0]),
            step_dist_accum: 0.0,
            step_counter: 0,
            head_bob_phase: 0.0,
            head_bob_offset: 0.0,
            prev_grounded: true,
            keys_down: HashSet::new(),
            hovered_btn: Some(0),
            pressed_btn: None,
            mouse_dragging: false,
            last_mouse: None,
            start_time: now,
            last_frame: now,
        }
    }

    fn show_toast(&mut self, msg: impl Into<String>) {
        self.toast = Some((msg.into(), Instant::now() + Duration::from_secs(4)));
    }

    fn spawn_popup(&mut self, text: impl Into<String>, x: f32, y: f32, color: [f32; 4]) {
        if self.floating_popups.len() >= 10 {
            self.floating_popups.remove(0);
        }
        self.floating_popups.push(FloatingPopup {
            text: text.into(),
            x,
            y,
            color,
            life: 1.5,
            max_life: 1.5,
        });
    }

    fn trigger_flash(&mut self, rgb: [f32; 3], intensity: f32) {
        self.screen_flash = Some((rgb, intensity.clamp(0.0, 0.30)));
    }

    fn active_toast(&self) -> Option<&str> {
        self.toast.as_ref().and_then(|(msg, until)| {
            if Instant::now() < *until {
                Some(msg.as_str())
            } else {
                None
            }
        })
    }

    fn update_window_title(&self) {
        let Some(gpu) = &self.gpu else {
            return;
        };
        match self.screen {
            AppScreen::MainMenu => {
                gpu.window.set_title(
                    "WizRusty8 — Main Menu — New Game (Party Creation) | Load Quicksave | Press C",
                );
            }
            AppScreen::PartyCreation => {
                gpu.window.set_title(
                    "WizRusty8 — Party Creation — 1-6 Hero | R Race | X Gender | F Class | T Portrait | Enter Start",
                );
            }
            AppScreen::World3d => {
                if let Some(scene) = &gpu.scene {
                    let mode = if self.walk_mode { "WALK" } else { "FLY" };
                    let landmark_label = scene
                        .landmarks
                        .get(self.current_landmark_idx)
                        .map(|(n, _)| n.as_str())
                        .unwrap_or("Spawn");
                    gpu.window.set_title(&format!(
                        "WizRusty8 [{mode}] — {} [{}/{}] — {} — F Act | K Fight | T Talk | E Inv | R Rest | F5/F9 Save",
                        scene.name,
                        self.current_level_idx + 1,
                        self.level_keys.len(),
                        landmark_label,
                    ));
                }
            }
        }
    }

    fn load_level_by_idx(&mut self, idx: usize) {
        if self.level_keys.is_empty() {
            return;
        }
        let idx = idx % self.level_keys.len();
        self.current_level_idx = idx;
        self.current_landmark_idx = 0;
        let key = self.level_keys[idx].clone();
        self.discovered_zones.insert(key.to_ascii_uppercase());
        log::info!(
            "Loading level [{}/{}]: {}",
            idx + 1,
            self.level_keys.len(),
            key
        );
        match self
            .vfs
            .read(&key)
            .map_err(|e| e.to_string())
            .and_then(|bytes| PvlLevel::parse(&bytes).map_err(|e| e.to_string()))
        {
            Ok(pvl) => {
                if let Some(gpu) = &mut self.gpu {
                    let mut scene =
                        gpu.world
                            .upload_level(&gpu.device, &gpu.queue, &self.vfs, &key, &pvl);
                    // Re-apply persistent defeated/opened state for this level
                    for (mi, mon) in scene.monsters.iter_mut().enumerate() {
                        let aid = format!("{key}:{mi}");
                        if self.defeated_actors.contains(&aid) {
                            mon.alive = false;
                        }
                    }
                    for ch in &mut scene.interactables {
                        if self.opened_chests.contains(&ch.id) {
                            ch.opened = true;
                            ch.open_progress = 1.0;
                        }
                    }
                    self.camera = FlyCamera::new(scene.spawn_pos);
                    self.camera.yaw = scene.spawn_yaw;
                    self.step_dist_accum = 0.0;
                    gpu.scene = Some(scene);
                }
                self.screen = AppScreen::World3d;
                self.ui_state.overlay = WorldOverlay::None;
                self.combat = None;
                self.dialogue = None;
                self.lockpick = None;
                if key.to_ascii_uppercase().contains("ASCENSION") {
                    self.journal.set_fact(34, "FACT_ASTRAL_POSSESS");
                }
                self.update_window_title();
                self.audio.play_music_from_vfs(&self.vfs, music_for_level(&key));
                self.audio
                    .play_ambient_from_vfs(&self.vfs, ambient_for_level(&key));
            }
            Err(e) => {
                log::error!("Failed to load level {key}: {e}");
            }
        }
    }

    fn load_level_matching(&mut self, query: &str) {
        let q = query.to_ascii_uppercase();
        if let Some(idx) = self.level_keys.iter().position(|k| k.contains(&q)) {
            self.load_level_by_idx(idx);
        } else {
            self.load_level_by_idx(self.current_level_idx);
        }
    }

    fn cycle_landmark(&mut self) {
        let next_pos = self.gpu.as_ref().and_then(|gpu| {
            let scene = gpu.scene.as_ref()?;
            if scene.landmarks.is_empty() {
                return None;
            }
            let next_idx = (self.current_landmark_idx + 1) % scene.landmarks.len();
            Some((next_idx, scene.landmarks[next_idx].1))
        });
        if let Some((next_idx, pos)) = next_pos {
            self.current_landmark_idx = next_idx;
            self.camera.position = Vec3::from_array(pos);
            self.camera.velocity_y = 0.0;
            self.audio.play_sfx(&self.vfs, SfxKind::DoorOpen);
            self.update_window_title();
        }
    }

    fn enter_main_menu(&mut self) {
        self.screen = AppScreen::MainMenu;
        self.mouse_dragging = false;
        self.audio.stop_ambient();
        self.update_window_title();
        self.audio
            .play_music_from_vfs(&self.vfs, "Data/Music/Main Menu Theme.mp3");
    }

    fn item_from_db_id(&self, id: usize) -> Option<InventoryItem> {
        let rec = self.dbs.items.get(id)?;
        Some(InventoryItem {
            item_id: rec.id,
            name: rec.name.clone(),
            category: rec.category,
            range: rec.range,
            initiative: rec.initiative,
            to_hit: rec.to_hit,
            min_damage: rec.min_damage,
            max_damage: rec.max_damage,
            armor_class: rec.armor_class,
            price: rec.price,
            weight_tenths: rec.weight_tenths,
        })
    }

    fn enter_party_creation(&mut self) {
        self.screen = AppScreen::PartyCreation;
        self.mouse_dragging = false;
        self.audio.play_sfx(&self.vfs, SfxKind::UiClick);
        self.update_window_title();
    }

    fn activate_menu_button(&mut self, idx: usize, event_loop: &ActiveEventLoop) {
        self.audio.play_sfx(&self.vfs, SfxKind::UiClick);
        match idx {
            0 => self.enter_party_creation(),
            1 => {
                if PathBuf::from(QUICKSAVE_PATH).is_file() {
                    self.quickload();
                } else {
                    self.load_level_matching("ARNIKA2");
                }
            }
            2 => self.load_level_matching("TRYNNIE1"),
            3 => {
                self.settings_open_on_main_menu = true;
                self.settings_row = 0;
                self.audio.play_sfx(&self.vfs, SfxKind::MenuSwoosh);
            }
            4 => self.load_level_matching("ASCENSION"),
            5 => event_loop.exit(),
            _ => {}
        }
    }

    fn apply_settings(&mut self) {
        self.audio.set_volumes(
            self.settings.master_volume,
            self.settings.music_volume,
            self.settings.sfx_volume,
            self.settings.ambient_volume,
        );
        self.camera.fov_y_radians = self.settings.fov_deg.to_radians();
        self.show_minimap = self.settings.show_minimap;
        if let Some(gpu) = self.gpu.as_mut() {
            gpu.ui.set_theme(self.settings.ui_theme);
            if let Some(scene) = gpu.scene.as_mut() {
                scene.fog_enabled = self.settings.fog_enabled;
            }
        }
        self.settings.save();
    }

    fn activate_pause_menu_item(&mut self, idx: usize, event_loop: &ActiveEventLoop) {
        match idx {
            0 => {
                self.ui_state.overlay = WorldOverlay::None;
                self.audio.play_sfx(&self.vfs, SfxKind::MenuSwoosh);
            }
            1 => {
                self.save_slots = SaveSnapshot::list_slots();
                self.ui_state.overlay = WorldOverlay::SaveManager;
                self.audio.play_sfx(&self.vfs, SfxKind::UiClick);
            }
            2 => {
                self.settings_row = 0;
                self.ui_state.overlay = WorldOverlay::Settings;
                self.audio.play_sfx(&self.vfs, SfxKind::UiClick);
            }
            3 => {
                self.ui_state.overlay = WorldOverlay::Help;
                self.audio.play_sfx(&self.vfs, SfxKind::UiClick);
            }
            4 => {
                self.ui_state.overlay = WorldOverlay::None;
                self.audio.play_sfx(&self.vfs, SfxKind::MenuSwoosh);
                self.enter_main_menu();
            }
            5 => event_loop.exit(),
            _ => {}
        }
    }

    fn activate_action_dock_button(&mut self, idx: usize) {
        match idx {
            0 => {
                self.ui_state.toggle_overlay(WorldOverlay::Inventory);
                self.audio.play_sfx(&self.vfs, SfxKind::MenuSwoosh);
            }
            1 => {
                self.ui_state.toggle_overlay(WorldOverlay::Spells);
                self.audio.play_sfx(&self.vfs, SfxKind::MenuSwoosh);
            }
            2 => {
                self.ui_state.toggle_overlay(WorldOverlay::Automap);
                self.audio.play_sfx(&self.vfs, SfxKind::MenuSwoosh);
            }
            3 => {
                self.ui_state.toggle_overlay(WorldOverlay::Formation);
                self.audio.play_sfx(&self.vfs, SfxKind::MenuSwoosh);
            }
            4 => {
                self.ui_state.toggle_overlay(WorldOverlay::Quests);
                self.audio.play_sfx(&self.vfs, SfxKind::JournalEntry);
            }
            5 => {
                self.ui_state.toggle_overlay(WorldOverlay::Alchemy);
                self.audio.play_sfx(&self.vfs, SfxKind::MenuSwoosh);
            }
            6 => {
                self.ui_state.toggle_overlay(WorldOverlay::Skills);
                self.audio.play_sfx(&self.vfs, SfxKind::MenuSwoosh);
            }
            7 => {
                self.camp_row = 1;
                self.ui_state.toggle_overlay(WorldOverlay::Camp);
                self.audio.play_sfx(&self.vfs, SfxKind::MenuSwoosh);
            }
            8 => {
                self.save_slots = SaveSnapshot::list_slots();
                self.ui_state.toggle_overlay(WorldOverlay::SaveManager);
                self.audio.play_sfx(&self.vfs, SfxKind::MenuSwoosh);
            }
            9 => {
                self.pause_row = 0;
                self.ui_state.overlay = WorldOverlay::PauseMenu;
                self.audio.play_sfx(&self.vfs, SfxKind::MenuSwoosh);
            }
            _ => {}
        }
    }

    fn perform_camp_rest(&mut self, dur: CampDuration) {
        self.rng_counter = self.rng_counter.wrapping_add(53);
        let lvl_key = self
            .level_keys
            .get(self.current_level_idx)
            .cloned()
            .unwrap_or_default();
        let safety = ZoneSafety::for_level(&lvl_key);
        let (cur_hour, nearest_dist) = self
            .gpu
            .as_ref()
            .and_then(|g| g.scene.as_ref())
            .map(|s| {
                let d = s
                    .monsters
                    .iter()
                    .filter(|m| m.alive && !m.is_npc)
                    .map(|m| self.camera.position.distance(m.position))
                    .min_by(|a, b| a.total_cmp(b));
                (s.sky_time_hours, d)
            })
            .unwrap_or((10.5, None));

        let res = execute_camp_rest(
            &mut self.party,
            &mut self.active_buffs,
            cur_hour,
            dur,
            safety,
            nearest_dist,
            self.rng_counter,
        );
        if let Some(scene) = self.gpu.as_mut().and_then(|g| g.scene.as_mut()) {
            scene.sky_time_hours = (scene.sky_time_hours + res.hours_passed).rem_euclid(24.0);
        }
        self.ui_state.overlay = WorldOverlay::None;
        if res.ambushed {
            self.audio.play_sfx(&self.vfs, SfxKind::ErrorBeep);
            self.show_toast(res.message);
            self.start_nearest_combat();
        } else {
            self.audio.play_sfx(&self.vfs, SfxKind::EndTurnChime);
            self.show_toast(res.message);
        }
    }

    fn pick_real_loot_item(&mut self) -> InventoryItem {
        self.rng_counter = self.rng_counter.wrapping_add(17);
        // Pick an authentic weapon, armor, accessory, instrument, gadget, bomb, potion, powder, or scroll from ITEMS.DBS
        let candidates: Vec<&wiz8_formats::items_db::ItemRecord> = self
            .dbs
            .items
            .items
            .iter()
            .filter(|it| {
                !it.name.is_empty()
                    && (it.category <= 3
                        || (5..=16).contains(&it.category)
                        || it.category == 18
                        || it.category == 20)
                    && it.armor_class >= 0
                    && it.price >= 15
                    && it.price <= 2800
            })
            .collect();
        if let Some(rec) = candidates.get((self.rng_counter as usize * 31) % candidates.len().max(1))
        {
            let mut item = InventoryItem {
                item_id: rec.id,
                name: rec.name.clone(),
                category: rec.category,
                range: rec.range,
                initiative: rec.initiative,
                to_hit: rec.to_hit,
                min_damage: rec.min_damage,
                max_damage: rec.max_damage,
                armor_class: rec.armor_class,
                price: rec.price,
                weight_tenths: rec.weight_tenths,
            };
            // Rare loot (`price >= 350`) has ~50% chance to drop Unidentified for Artifacts appraisal!
            if item.price >= 350 && self.rng_counter % 2 == 0 {
                item.mark_unidentified();
            }
            item
        } else {
            InventoryItem {
                item_id: 335,
                name: "Potion of Light Heal".to_string(),
                category: 16,
                range: 2,
                initiative: 0,
                to_hit: 0,
                min_damage: 0,
                max_damage: 0,
                armor_class: 0,
                price: 100,
                weight_tenths: 5,
            }
        }
    }

    fn find_nearby_target(&self) -> Option<(NearbyTarget, f32)> {
        let scene = self.gpu.as_ref()?.scene.as_ref()?;
        let cam = self.camera.position;
        let max_dist = if self.active_buffs.is_detect_secrets_active() {
            4200.0f32
        } else {
            2400.0f32
        }; // ~4.8m (8.4m with Detect Secrets!)
        let mut best: Option<(NearbyTarget, f32)> = None;

        for (i, ch) in scene.interactables.iter().enumerate() {
            if ch.opened && !matches!(ch.kind, InteractableKind::ZonePortal { .. }) {
                continue;
            }
            let d = cam.distance(ch.position);
            if d < max_dist && best.as_ref().map(|(_, bd)| d < *bd).unwrap_or(true) {
                let tgt = match &ch.kind {
                    InteractableKind::Chest { locked } => NearbyTarget::Chest {
                        idx: i,
                        name: ch.name.clone(),
                        locked: *locked,
                    },
                    InteractableKind::Door { locked } => NearbyTarget::Door {
                        idx: i,
                        name: ch.name.clone(),
                        locked: *locked,
                        required_key: ch.required_key.clone(),
                    },
                    InteractableKind::Switch => NearbyTarget::Switch {
                        idx: i,
                        name: ch.name.clone(),
                        position: ch.position,
                    },
                    InteractableKind::ZonePortal { target_level } => NearbyTarget::ZonePortal {
                        name: ch.name.clone(),
                        target_level: target_level.clone(),
                    },
                    InteractableKind::SecretStash { discovered } => {
                        if !*discovered {
                            continue;
                        }
                        NearbyTarget::SecretStash {
                            idx: i,
                            name: ch.name.clone(),
                        }
                    }
                };
                best = Some((tgt, d));
            }
        }
        for (i, mon) in scene.monsters.iter().enumerate() {
            if !mon.alive {
                continue;
            }
            let d = cam.distance(mon.position);
            if d < max_dist && best.as_ref().map(|(_, bd)| d < *bd).unwrap_or(true) {
                let target = if mon.is_npc {
                    NearbyTarget::Npc {
                        label: mon.label.clone(),
                        npc_script: mon.npc_script.clone(),
                    }
                } else {
                    NearbyTarget::Enemy {
                        idx: i,
                        label: mon.label.clone(),
                        mon_key: mon.mon_key.clone(),
                    }
                };
                best = Some((target, d));
            }
        }
        best
    }

    fn proximity_prompt_text(&self) -> Option<String> {
        if self.ui_state.overlay != WorldOverlay::None {
            return None;
        }
        let (target, dist) = self.find_nearby_target()?;
        let meters = dist / 500.0;
        Some(match target {
            NearbyTarget::Chest { name, locked, .. } => {
                if locked {
                    format!("[F] Pick Lock on {name} ({meters:.1}m)")
                } else {
                    format!("[F] Open {name} ({meters:.1}m)")
                }
            }
            NearbyTarget::Door {
                name,
                locked,
                required_key,
                ..
            } => {
                if locked {
                    if let Some(k) = required_key {
                        if self.party.has_key(&k) {
                            format!("[F] Unlock {name} with {k} ({meters:.1}m)")
                        } else {
                            format!("[F] Pick Lock: {name} (or {k}, {meters:.1}m)")
                        }
                    } else {
                        format!("[F] Pick Locked Door: {name} ({meters:.1}m)")
                    }
                } else {
                    format!("[F] Open Door: {name} ({meters:.1}m)")
                }
            }
            NearbyTarget::Switch { name, .. } => {
                format!("[F] Pull Switch: {name} ({meters:.1}m)")
            }
            NearbyTarget::ZonePortal { name, .. } => {
                format!("[F] Enter {name} ({meters:.1}m)")
            }
            NearbyTarget::SecretStash { name, .. } => {
                format!("[F] Loot Secret: {name} ({meters:.1}m)")
            }
            NearbyTarget::Npc { label, .. } => {
                format!("[F] Talk to NPC ({label}, {meters:.1}m)")
            }
            NearbyTarget::Enemy { label, .. } => {
                format!("[F] Engage Hostile ({label}, {meters:.1}m)")
            }
        })
    }

    fn interact_nearby(&mut self) {
        let Some((target, _)) = self.find_nearby_target() else {
            self.show_toast("Nothing nearby to interact with. Press [K] Fight, [T] Talk, or [N] Landmark.");
            return;
        };
        match target {
            NearbyTarget::Chest { idx, name, locked } => {
                if locked {
                    self.start_lockpick_for(idx, &name, false);
                } else {
                    self.loot_chest_by_idx(idx, &name, false);
                }
            }
            NearbyTarget::Door {
                idx,
                name,
                locked,
                required_key,
            } => {
                if locked {
                    if let Some(key_name) = required_key.filter(|k| self.party.has_key(k)) {
                        self.open_door_by_idx(idx, &name);
                        self.show_toast(format!("Used {key_name} to unlock & open {name}!"));
                    } else {
                        self.start_lockpick_for(idx, &name, true);
                    }
                } else {
                    self.open_door_by_idx(idx, &name);
                }
            }
            NearbyTarget::Switch {
                idx,
                name,
                position,
            } => {
                let mut linked_door: Option<(String, String)> = None;
                if let Some(scene) = self.gpu.as_mut().and_then(|g| g.scene.as_mut()) {
                    if let Some(sw) = scene.interactables.get_mut(idx) {
                        sw.opened = true;
                        self.opened_chests.insert(sw.id.clone());
                    }
                    linked_door = scene.open_nearest_locked_door(position);
                }
                self.audio.play_sfx(&self.vfs, SfxKind::LeverPull);
                self.journal
                    .set_fact(9002, "WIZ8_MONASTERY_LOCK_OPENED");
                if let Some((door_id, door_name)) = linked_door {
                    self.opened_chests.insert(door_id);
                    self.audio.play_sfx(&self.vfs, SfxKind::DoorOpen);
                    self.show_toast(format!(
                        "Pulled {name}! Linked door '{door_name}' swings open!"
                    ));
                } else {
                    self.show_toast(format!("Pulled {name}! A distant mechanism clicks open."));
                }
            }
            NearbyTarget::ZonePortal { name, target_level } => {
                self.audio.play_sfx(&self.vfs, SfxKind::DoorOpen);
                self.load_level_matching(&target_level);
                self.show_toast(format!("Traveled through {name}!"));
            }
            NearbyTarget::SecretStash { idx, name } => {
                self.rng_counter = self.rng_counter.wrapping_add(41);
                let bonus_gold = 35u32 + ((self.rng_counter % 65) as u32);
                self.party.gold += bonus_gold;
                let item = self.pick_real_loot_item();
                let item_name = item.name.clone();
                self.party.backpack.push(item);
                for h in &mut self.party.members {
                    if h.hp > 0 {
                        h.xp += 30;
                    }
                }
                if let Some(ch) = self
                    .gpu
                    .as_mut()
                    .and_then(|g| g.scene.as_mut())
                    .and_then(|s| s.interactables.get_mut(idx))
                {
                    ch.opened = true;
                    ch.open_progress = 1.0;
                    self.opened_chests.insert(ch.id.clone());
                }
                self.audio.play_sfx(&self.vfs, SfxKind::ChestOpen);
                self.show_toast(format!(
                    "Secret '{name}' looted! +{bonus_gold}g, {item_name} & +30 XP!"
                ));
            }
            NearbyTarget::Npc { npc_script, .. } => {
                if let Some(script_name) = npc_script {
                    let upper = script_name.to_ascii_uppercase();
                    if let Some(idx) = self
                        .nsf_keys
                        .iter()
                        .position(|k| k.to_ascii_uppercase().ends_with(&upper))
                    {
                        self.open_dialogue_by_index(idx);
                        return;
                    }
                }
                self.open_zone_npc_dialogue();
            }
            NearbyTarget::Enemy {
                idx,
                label,
                mon_key,
            } => {
                self.start_combat_with_actor(Some(idx), &label, &mon_key);
            }
        }
    }

    fn start_lockpick_for(&mut self, prop_idx: usize, name: &str, is_door: bool) {
        self.rng_counter = self.rng_counter.wrapping_add(43);
        let id = self
            .gpu
            .as_ref()
            .and_then(|g| g.scene.as_ref())
            .and_then(|s| s.interactables.get(prop_idx))
            .map(|p| p.id.clone())
            .unwrap_or_else(|| name.to_string());
        let seed = self.rng_counter ^ (self.start_time.elapsed().as_nanos() as u64);
        let state = LockpickState::start(id, name, is_door, &self.party, seed);
        self.lockpick = Some((prop_idx, state));
        self.ui_state.overlay = WorldOverlay::Lockpick;
        self.audio.play_sfx(&self.vfs, SfxKind::UiClick);
    }

    fn loot_chest_by_idx(&mut self, idx: usize, name: &str, bonus_locked: bool) {
        let loot = self.pick_real_loot_item();
        let gold_bonus = (if bonus_locked { 85 } else { 35 }) + ((self.rng_counter as u32 * 19) % 90);
        if let Some(scene) = self.gpu.as_mut().and_then(|g| g.scene.as_mut()) {
            if let Some(ch) = scene.interactables.get_mut(idx) {
                ch.opened = true;
                self.opened_chests.insert(ch.id.clone());
            }
        }
        self.party.gold += gold_bonus;
        let loot_name = loot.name.clone();
        self.party.backpack.push(loot);
        let mut found_wheel_key = false;
        if name.to_ascii_lowercase().contains("starter") {
            self.journal
                .set_fact(9001, "WIZ8_MONASTERY_STARTER_LOOTED");
            if !self.party.has_key("Wheel Key") {
                if let Some(key_item) = self.item_from_db_id(588) {
                    self.party.backpack.push(key_item);
                    found_wheel_key = true;
                }
            }
        }
        if bonus_locked {
            self.journal.set_fact(9002, "WIZ8_MONASTERY_LOCK_OPENED");
            if name.to_ascii_lowercase().contains("safe")
                || name.to_ascii_lowercase().contains("vault")
            {
                self.journal
                    .set_fact(36, "FACT_ARNIKA_BANK_VAULT_OPEN");
            }
        }
        self.audio.play_sfx(&self.vfs, SfxKind::ChestOpen);
        if found_wheel_key {
            self.show_toast(format!(
                "Opened {name}! Found {loot_name}, Wheel Key & +{gold_bonus} Gold!"
            ));
        } else {
            self.show_toast(format!(
                "Opened {name}! Found {loot_name} & +{gold_bonus} Gold!"
            ));
        }
    }

    fn open_door_by_idx(&mut self, idx: usize, name: &str) {
        if let Some(scene) = self.gpu.as_mut().and_then(|g| g.scene.as_mut()) {
            if let Some(prop) = scene.interactables.get_mut(idx) {
                prop.opened = true;
                self.opened_chests.insert(prop.id.clone());
            }
        }
        self.journal.set_fact(9002, "WIZ8_MONASTERY_LOCK_OPENED");
        if name.to_ascii_lowercase().contains("safe")
            || name.to_ascii_lowercase().contains("vault")
        {
            self.journal
                .set_fact(36, "FACT_ARNIKA_BANK_VAULT_OPEN");
        }
        self.audio.play_sfx(&self.vfs, SfxKind::DoorOpen);
        self.show_toast(format!("Unlocked & opened {name}!"));
    }

    fn finish_lockpick_overlay(&mut self) {
        if let Some((prop_idx, state)) = self.lockpick.take() {
            if state.outcome == LockpickOutcome::Unlocked {
                if state.is_door {
                    self.open_door_by_idx(prop_idx, &state.target_name);
                } else {
                    self.loot_chest_by_idx(prop_idx, &state.target_name, true);
                }
            }
        }
        self.ui_state.overlay = WorldOverlay::None;
    }

    fn recruit_active_dialogue_rpc(&mut self) {
        let Some(dlg) = &self.dialogue else {
            return;
        };
        let Some(rpc) = find_rpc_for_nsf(&dlg.script.npc_key) else {
            return;
        };
        if self.party.members.iter().any(|m| m.name == rpc.name) {
            self.show_toast(format!("{} is already in your party!", rpc.name));
            return;
        }
        let hero = rpc.instantiate();
        if self.party.members.len() >= 6 {
            self.party.members[5] = hero;
        } else {
            self.party.members.push(hero);
        }
        self.journal.set_fact(rpc.fact_id, rpc.fact_name);
        if rpc.fact_id == 195 {
            self.journal.set_fact(193, "FACT_VI_RESCUED");
        }
        self.audio.play_sfx(&self.vfs, SfxKind::LevelUp);
        self.show_toast(rpc.join_quote);
    }

    fn open_dialogue_by_index(&mut self, idx: usize) {
        if self.nsf_keys.is_empty() {
            return;
        }
        let idx = idx % self.nsf_keys.len();
        let key = self.nsf_keys[idx].clone();
        if let Ok(bytes) = self.vfs.read(&key) {
            if let Ok(script) = NsfScript::parse(&key, &bytes) {
                // Real .NSF quest scripting & FACT.DBS reward hooks!
                if let Some(rew) = find_nsf_quest_reward(&key) {
                    if self.journal.set_fact(rew.fact_id, rew.fact_name) {
                        self.party.gold += rew.gold;
                        for h in &mut self.party.members {
                            if h.hp > 0 {
                                h.award_xp(rew.xp_each);
                            }
                        }
                        if let Some(item_id) = rew.reward_item_id {
                            if let Some(it) = self.item_from_db_id(item_id) {
                                if !self.party.has_key(&it.name) {
                                    self.party.backpack.push(it);
                                }
                            }
                        }
                        self.audio.play_sfx(&self.vfs, SfxKind::LevelUp);
                        self.show_toast(rew.message);
                    }
                }
                self.dialogue = Some(DialogueSession::from_script(script, idx));
                self.ui_state.overlay = WorldOverlay::Dialogue;
                self.audio.play_sfx(&self.vfs, SfxKind::UiClick);
            }
        }
    }

    fn open_zone_shop(&mut self) {
        let merchants = self.dbs.npcs.merchants();
        if merchants.is_empty() {
            return;
        }
        let lvl = self
            .level_keys
            .get(self.current_level_idx)
            .map(|s| s.to_ascii_uppercase())
            .unwrap_or_default();
        let pref = if lvl.contains("ARNIKA") {
            "He'Li"
        } else if lvl.contains("RAPAX") {
            "Antone"
        } else if lvl.contains("TRYNNIE") {
            "Braffit"
        } else if lvl.contains("SWAMP") {
            "Crock"
        } else if lvl.contains("CAMP") {
            "Sgt. Kunar"
        } else {
            "Anna"
        };
        if let Some(idx) = merchants
            .iter()
            .position(|m| m.name.eq_ignore_ascii_case(pref))
        {
            self.shop_state.merchant_idx = idx;
        }
        self.shop_state.mode = ShopMode::Buy;
        self.shop_state.reset_cursor();
        self.ui_state.overlay = WorldOverlay::Shop;
        self.audio.play_sfx(&self.vfs, SfxKind::UiClick);
    }

    fn shop_list_len(&self) -> usize {
        match self.shop_state.mode {
            ShopMode::Buy => {
                let merchants = self.dbs.npcs.merchants();
                merchants
                    .get(self.shop_state.merchant_idx % merchants.len().max(1))
                    .map(|m| m.shop_items.len())
                    .unwrap_or(0)
            }
            ShopMode::Sell => self.party.backpack.len(),
        }
    }

    fn current_zone_faction(&self) -> Faction {
        let lvl = self
            .level_keys
            .get(self.current_level_idx)
            .map(|s| s.as_str())
            .unwrap_or("");
        Faction::for_level(lvl)
    }

    fn execute_shop_trade(&mut self) {
        let zone_faction = self.current_zone_faction();
        match self.shop_state.mode {
            ShopMode::Buy => {
                let merchants = self.dbs.npcs.merchants();
                let Some(m) = merchants.get(self.shop_state.merchant_idx % merchants.len().max(1))
                else {
                    return;
                };
                let Some(entry) = m.shop_items.get(self.shop_state.selected_row) else {
                    return;
                };
                let Some(rec) = self.dbs.items.get(entry.item_id as usize) else {
                    return;
                };
                let price = self.factions.buy_price(rec.price, zone_faction);
                if self.party.gold < price {
                    self.audio.play_sfx(&self.vfs, SfxKind::ErrorBeep);
                    self.show_toast(format!("Not enough Gold for {} ({price}g needed)!", rec.name));
                    return;
                }
                self.party.gold -= price;
                let bought_name = rec.name.clone();
                self.party.backpack.push(InventoryItem {
                    item_id: rec.id,
                    name: rec.name.clone(),
                    category: rec.category,
                    range: rec.range,
                    initiative: rec.initiative,
                    to_hit: rec.to_hit,
                    min_damage: rec.min_damage,
                    max_damage: rec.max_damage,
                    armor_class: rec.armor_class,
                    price: rec.price,
                    weight_tenths: rec.weight_tenths,
                });
                let (sc, st) = self.factions.adjust(zone_faction, 2);
                self.audio.play_sfx(&self.vfs, SfxKind::CashTrade);
                self.show_toast(format!(
                    "Bought {bought_name} for {price}g! ({} {:+}, {})",
                    zone_faction.name(),
                    sc,
                    st.label()
                ));
            }
            ShopMode::Sell => {
                if self.shop_state.selected_row >= self.party.backpack.len() {
                    return;
                }
                let item = self.party.backpack.remove(self.shop_state.selected_row);
                let gain = self.factions.sell_price(item.price, zone_faction);
                self.party.gold += gain;
                let total = self.party.backpack.len();
                self.shop_state.move_selection(0, total);
                self.audio.play_sfx(&self.vfs, SfxKind::CashTrade);
                self.show_toast(format!("Sold {} for +{gain}g!", item.name));
            }
        }
    }

    fn open_zone_npc_dialogue(&mut self) {
        let lvl = self
            .level_keys
            .get(self.current_level_idx)
            .map(|s| s.to_ascii_uppercase())
            .unwrap_or_default();
        let preferred = if lvl.contains("MONASTERY") {
            "NPC_VI.NSF"
        } else if lvl.contains("ARNIKA") {
            "NPC_MYLES.NSF"
        } else if lvl.contains("TRYNNIE") {
            "NPC_BURZ.NSF"
        } else if lvl.contains("RAPAX") {
            "NPC_ANTONE.NSF"
        } else if lvl.contains("CAMP") {
            "NPC_SAXX.NSF"
        } else {
            "NPC_SPARKLE.NSF"
        };
        let idx = self
            .nsf_keys
            .iter()
            .position(|k| k.to_ascii_uppercase().ends_with(preferred))
            .unwrap_or(0);
        self.open_dialogue_by_index(idx);
    }

    fn start_nearest_combat(&mut self) {
        let found = self.gpu.as_ref().and_then(|g| g.scene.as_ref()).and_then(|scene| {
            let cam = self.camera.position;
            scene
                .monsters
                .iter()
                .enumerate()
                .filter(|(_, m)| m.alive && !m.is_npc)
                .min_by(|(_, a), (_, b)| {
                    cam.distance(a.position)
                        .partial_cmp(&cam.distance(b.position))
                        .unwrap_or(std::cmp::Ordering::Equal)
                })
                .map(|(i, m)| (i, m.label.clone(), m.mon_key.clone()))
        });
        if let Some((idx, label, mon_key)) = found {
            self.start_combat_with_actor(Some(idx), &label, &mon_key);
        } else {
            // Spawn a roaming zone encounter from MONSTERS.DBS even if all local actors are cleared!
            let fallback_idx = (self.current_level_idx * 7 + self.rng_counter as usize)
                % self.dbs.monsters.monsters.len().max(1);
            let name = self
                .dbs
                .monsters
                .monsters
                .get(fallback_idx)
                .map(|m| m.name.clone())
                .filter(|n| !n.is_empty())
                .unwrap_or_else(|| "Pustulant Slime".to_string());
            self.start_combat_with_actor(None, &name, "ROAMING");
        }
    }

    fn start_combat_with_actor(&mut self, actor_idx: Option<usize>, label: &str, mon_key: &str) {
        self.rng_counter = self.rng_counter.wrapping_add(101);

        // Compute real 3D distance to actor so distant engages start at MID / FAR range!
        let (actor_pos, start_range) = actor_idx
            .and_then(|ai| {
                self.gpu
                    .as_ref()
                    .and_then(|g| g.scene.as_ref())
                    .and_then(|s| s.monsters.get(ai))
                    .map(|m| m.position)
            })
            .map(|pos| {
                let d = self.camera.position.distance(pos);
                let rng = if d < 1200.0 {
                    EnemyRange::Close
                } else if d < 2500.0 {
                    EnemyRange::Mid
                } else {
                    EnemyRange::Far
                };
                (Some(pos), rng)
            })
            .unwrap_or((None, EnemyRange::Close));

        // Frame the live 3D enemy right in the open center viewport!
        self.combat_camera_target = actor_pos.map(|p| p + Vec3::new(0.0, 440.0, 0.0));

        // Check if this is one of Wizardry 8's 5 Iconic Named Boss Guardians!
        if let Some(boss) = find_boss_by_label(label) {
            let boss_enemy = CombatEnemy {
                name: boss.name.to_string(),
                scene_actor_idx: actor_idx,
                level: boss.level,
                hp: boss.hp,
                max_hp: boss.hp,
                armor_class: boss.ac,
                min_dmg: boss.min_dmg,
                max_dmg: boss.max_dmg,
                attack_rating: boss.attack_rating,
                swings: boss.swings,
                speed: boss.speed,
                xp_reward: boss.xp_reward,
                gold_reward: boss.gold_reward,
                range: start_range,
                ability: boss.ability,
                status: None,
            };
            let mut loot_pool: Vec<InventoryItem> = boss
                .legendary_item_ids
                .iter()
                .filter_map(|&id| self.item_from_db_id(id))
                .collect();
            if loot_pool.is_empty() {
                loot_pool.push(self.pick_real_loot_item());
            }
            let seed = self.rng_counter ^ (self.start_time.elapsed().as_nanos() as u64);
            let mut state = CombatState::start(&self.party, vec![boss_enemy], loot_pool, seed);
            state.boss_title = Some(boss.title.to_string());
            state.boss_fact = Some((boss.fact_id, boss.fact_name));
            state.is_final_boss = boss.is_final_boss;
            state.push_log(format!("BOSS ENCOUNTER: {}!", boss.title));
            self.combat = Some(state);
            self.ui_state.overlay = WorldOverlay::Combat;
            self.audio.play_sfx(&self.vfs, SfxKind::SwordSwing);
            return;
        }

        // Look up authentic MONSTERS.DBS stats by model stem!
        let db_rec = self.dbs.monsters.find_by_model_stem(mon_key).cloned();
        let (base_name, level, hp, ac, dmin, dmax, atk_rating, swings, speed, xp, gold, ability) =
            if let Some(m) = db_rec {
                // Blend authentic MONSTERS.DBS HP + bonus dice so early roaches/spiders feel punchy
                let eff_hp = (m.hp as i32 + (m.level as i32) * 4).clamp(14, 240);
                let eff_ac = (m.armor_class as i32).clamp(7, 22);
                let eff_min = (m.min_damage as i32).clamp(2, 12);
                let eff_max = (m.max_damage as i32).max(eff_min + 2).min(24);
                let eff_xp = (m.xp_value / 2).clamp(120, 4500);
                let eff_gold = (m.level as u32 * 12 + 15).min(220);
                let ab = EnemyAbility::infer(&m.name, &m.model_stem);
                (
                    m.name,
                    m.level,
                    eff_hp,
                    eff_ac,
                    eff_min,
                    eff_max,
                    m.attack_rating as i32,
                    m.swings.clamp(1, 3),
                    m.speed.clamp(25, 85) as i32,
                    eff_xp,
                    eff_gold,
                    ab,
                )
            } else {
                let ab = EnemyAbility::infer(label, mon_key);
                (
                    label.to_string(),
                    3,
                    28,
                    10,
                    3,
                    7,
                    12,
                    1,
                    40,
                    220,
                    35,
                    ab,
                )
            };

        let mut enemies = vec![CombatEnemy {
            name: base_name.clone(),
            scene_actor_idx: actor_idx,
            level,
            hp,
            max_hp: hp,
            armor_class: ac,
            min_dmg: dmin,
            max_dmg: dmax,
            attack_rating: atk_rating,
            swings,
            speed,
            xp_reward: xp,
            gold_reward: gold,
            range: start_range,
            ability,
            status: None,
        }];
        // Authentic Wizardry 8 mixed pack skirmish (2–3 foes, with back-row SpellCaster/Ranged support!)
        let pack_extra = if hp >= 90 { 1 } else { 2 };
        for k in 0..pack_extra {
            let is_backline_caster = k == 1;
            let comp_name = if is_backline_caster {
                format!("{base_name} Shaman")
            } else {
                format!("{base_name} B")
            };
            let comp_hp = (hp * 3 / 4).max(10);
            let comp_range = if is_backline_caster {
                if start_range == EnemyRange::Close {
                    EnemyRange::Mid
                } else {
                    EnemyRange::Far
                }
            } else {
                start_range
            };
            let comp_ability = if is_backline_caster {
                Some(EnemyAbility::SpellCaster)
            } else {
                ability
            };
            enemies.push(CombatEnemy {
                name: comp_name,
                scene_actor_idx: None,
                level: level.saturating_sub(1).max(1),
                hp: comp_hp,
                max_hp: comp_hp,
                armor_class: ac.saturating_sub(1).max(6),
                min_dmg: dmin,
                max_dmg: dmax.saturating_sub(1).max(dmin),
                attack_rating: atk_rating.saturating_sub(2).max(6),
                swings: 1,
                speed: speed.saturating_sub(5).max(20),
                xp_reward: xp * 3 / 4,
                gold_reward: gold / 2,
                range: comp_range,
                ability: comp_ability,
                status: None,
            });
        }

        // Generate 2–3 real ITEMS.DBS spoils for the Post-Battle Loot Panel!
        let mut loot_pool = vec![self.pick_real_loot_item(), self.pick_real_loot_item()];
        if self.rng_counter % 2 == 0 {
            loot_pool.push(self.pick_real_loot_item());
        }
        let seed = self.rng_counter ^ (self.start_time.elapsed().as_nanos() as u64);
        self.combat = Some(CombatState::start(&self.party, enemies, loot_pool, seed));
        self.ui_state.overlay = WorldOverlay::Combat;
        self.audio.play_sfx(&self.vfs, SfxKind::SwordSwing);
        let bark_slot = (self.rng_counter as usize) % self.party.members.len().max(1);
        self.audio.play_voice_bark(&self.vfs, bark_slot, VoiceCue::CombatStart);
        self.spawn_popup("BATTLE!", 224.0, 170.0, rpg_ui::COL_GOLD);
    }

    fn execute_combat_round(&mut self) {
        let outcome = self.combat.as_ref().map(|c| c.outcome);
        if outcome != Some(CombatOutcome::Ongoing) {
            self.finish_combat_overlay();
            return;
        }
        let party_hp_before: i32 = self.party.members.iter().map(|m| m.hp).sum();
        let mut popup_events: Vec<(String, f32, f32, [f32; 4])> = Vec::new();
        let mut flash_event: Option<([f32; 3], f32)> = None;
        let mut voice_event: Option<(usize, VoiceCue)> = None;

        if let Some(c) = &mut self.combat {
            let prev_hp: Vec<i32> = c.enemies.iter().map(|e| e.hp).collect();
            let fx = c.execute_round(&mut self.party);
            let mut total_enemy_dmg = 0i32;
            // Drive live multi-clip .MLS 3D monster animations (Die / Hit + Crimson Flash / Attack)!
            if let Some(scene) = self.gpu.as_mut().and_then(|g| g.scene.as_mut()) {
                for (i, e) in c.enemies.iter().enumerate() {
                    let before = prev_hp.get(i).copied().unwrap_or(e.hp);
                    if e.hp < before {
                        total_enemy_dmg += before - e.hp;
                    }
                    if let Some(ai) = e.scene_actor_idx {
                        if let Some(mon) = scene.monsters.get_mut(ai) {
                            if e.hp == 0 && before > 0 {
                                mon.trigger_die();
                            } else if e.hp < before {
                                mon.trigger_hit();
                            } else if e.is_alive() {
                                mon.trigger_attack();
                            }
                        }
                    }
                }
            }
            if total_enemy_dmg > 0 {
                let is_big = total_enemy_dmg >= 22;
                let lbl = if is_big {
                    format!("CRIT -{total_enemy_dmg}!")
                } else {
                    format!("-{total_enemy_dmg}")
                };
                popup_events.push((
                    lbl,
                    236.0,
                    188.0,
                    if is_big { rpg_ui::COL_GOLD } else { rpg_ui::COL_CREAM },
                ));
                if is_big {
                    voice_event = Some((self.ui_state.selected_slot, VoiceCue::AttackCrit));
                }
            }
            // Launch glowing 3D spell projectile orb(s) in the live 3D arena (3-orb fan burst for AoE spells!)
            if let Some(vfx_col) = fx.spell_vfx_color {
                let start = self.camera.position
                    + self.camera.forward() * 220.0
                    - Vec3::new(0.0, 140.0, 0.0);
                let right = self.camera.right();
                let target_actor = c
                    .enemies
                    .get(c.selected_target)
                    .and_then(|e| e.scene_actor_idx);
                if let Some(scene) = self.gpu.as_mut().and_then(|g| g.scene.as_mut()) {
                    let end = target_actor
                        .and_then(|ai| scene.monsters.get(ai))
                        .map(|m| m.position + Vec3::new(0.0, 480.0, 0.0))
                        .unwrap_or(start + self.camera.forward() * 2400.0);
                    scene.spawn_spell_projectile(start, end, vfx_col);
                    if fx.spell_is_aoe {
                        scene.spawn_spell_projectile(start, end + right * 420.0, vfx_col);
                        scene.spawn_spell_projectile(start, end - right * 420.0, vfx_col);
                        flash_event = Some((vfx_col, 0.20));
                    }
                }
            }
            // Launch incoming 3D enemy caster spell orb back toward the party!
            if let Some(e_col) = fx.enemy_spell_vfx {
                let target_end = self.camera.position
                    + self.camera.forward() * 260.0
                    - Vec3::new(0.0, 110.0, 0.0);
                let caster_actor = c.enemies.iter().find_map(|e| e.scene_actor_idx);
                if let Some(scene) = self.gpu.as_mut().and_then(|g| g.scene.as_mut()) {
                    let start = caster_actor
                        .and_then(|ai| scene.monsters.get(ai))
                        .map(|m| m.position + Vec3::new(0.0, 520.0, 0.0))
                        .unwrap_or(self.camera.position + self.camera.forward() * 2200.0);
                    scene.spawn_spell_projectile(start, target_end, e_col);
                }
            }
            let party_hp_after: i32 = self.party.members.iter().map(|m| m.hp).sum();
            if party_hp_after < party_hp_before {
                let taken = party_hp_before - party_hp_after;
                flash_event = Some(([0.92, 0.14, 0.12], 0.24));
                popup_events.push((format!("PARTY -{taken}"), 210.0, 224.0, rpg_ui::COL_RED));
                if let Some((low_i, _)) = self
                    .party
                    .members
                    .iter()
                    .enumerate()
                    .find(|(_, m)| m.hp > 0 && m.hp * 100 / m.max_hp.max(1) <= 35)
                {
                    voice_event = Some((low_i, VoiceCue::LowHp));
                }
            }
            if matches!(c.outcome, CombatOutcome::Victory { .. }) {
                popup_events.push(("VICTORY!".to_string(), 220.0, 152.0, rpg_ui::COL_GREEN));
                voice_event = Some((0, VoiceCue::Victory));
            }
            if fx.leveled_up {
                popup_events.push(("LEVEL UP!".to_string(), 218.0, 130.0, rpg_ui::COL_GOLD));
                voice_event = Some((self.ui_state.selected_slot, VoiceCue::LevelUp));
                self.audio.play_sfx(&self.vfs, SfxKind::LevelUp);
            } else if fx.magic_sfx {
                self.audio.play_sfx(&self.vfs, SfxKind::MagicCast);
            } else if fx.weapon_sfx {
                self.audio.play_sfx(&self.vfs, SfxKind::WeaponHit);
            }
        }
        for (txt, x, y, col) in popup_events {
            self.spawn_popup(txt, x, y, col);
        }
        if let Some((rgb, a)) = flash_event {
            self.trigger_flash(rgb, a);
        }
        if let Some((slot, cue)) = voice_event {
            self.audio.play_voice_bark(&self.vfs, slot, cue);
        }
    }

    fn finish_combat_overlay(&mut self) {
        self.combat_camera_target = None;
        if let Some(mut combat) = self.combat.take() {
            match combat.outcome {
                CombatOutcome::Victory { .. } => {
                    let taken = combat.take_all_loot(&mut self.party);
                    let level_key = self
                        .level_keys
                        .get(self.current_level_idx)
                        .cloned()
                        .unwrap_or_default();
                    for e in &combat.enemies {
                        if let Some(actor_idx) = e.scene_actor_idx {
                            if let Some(scene) = self.gpu.as_mut().and_then(|g| g.scene.as_mut()) {
                                if let Some(m) = scene.monsters.get_mut(actor_idx) {
                                    m.alive = false;
                                }
                            }
                            self.defeated_actors.insert(format!("{level_key}:{actor_idx}"));
                        }
                    }
                    if let Some((bf_id, bf_name)) = combat.boss_fact {
                        self.journal.set_fact(bf_id, bf_name);
                        let zf = Faction::for_level(&level_key);
                        self.factions.adjust(zf, 15);
                        self.spawn_popup("BOSS VANQUISHED!", 176.0, 150.0, rpg_ui::COL_GOLD);
                        self.audio.play_sfx(&self.vfs, SfxKind::LevelUp);
                        self.audio.play_voice_bark(&self.vfs, 0, VoiceCue::Victory);
                    }
                    let all_bosses_slain = [9101u32, 9102, 9103, 9104, 9105]
                        .iter()
                        .all(|&fid| self.journal.has_fact(fid));
                    if combat.is_final_boss || all_bosses_slain {
                        self.journal.set_fact(34, "FACT_ASTRAL_POSSESS");
                        self.ui_state.overlay = WorldOverlay::CampaignVictory;
                        self.show_toast("ASCENSION COMPLETE! You have conquered the Cosmic Circle!");
                        return;
                    }
                    if taken > 0 {
                        self.audio.play_sfx(&self.vfs, SfxKind::ChestOpen);
                        self.show_toast(format!(
                            "Victory! Claimed {taken} loot item(s) — open [E] to equip!"
                        ));
                    } else {
                        self.show_toast("Victory! Press [E] to equip spoils or [Z] to level up.");
                    }
                }
                CombatOutcome::Defeat => {
                    self.party.rest_party();
                    self.combat_cooldown_until = Instant::now() + Duration::from_secs(5);
                    self.show_toast("Party rallied and rested back to full health.");
                }
                CombatOutcome::Fled => {
                    self.combat_cooldown_until = Instant::now() + Duration::from_secs(4);
                    self.show_toast("Escaped safely from combat (4s grace to disengage).");
                }
                CombatOutcome::Ongoing => {}
            }
        }
        self.ui_state.overlay = WorldOverlay::None;
    }

    fn save_to_path(&mut self, path: &PathBuf, label: &str) {
        let level_key = self
            .level_keys
            .get(self.current_level_idx)
            .cloned()
            .unwrap_or_else(|| "LEVELS/MONASTERY/MONASTERY1.PVL".to_string());
        let sky_time_hours = self
            .gpu
            .as_ref()
            .and_then(|g| g.scene.as_ref())
            .map(|s| s.sky_time_hours)
            .unwrap_or(10.5);
        let snap = SaveSnapshot {
            level_key,
            camera_pos: self.camera.position.to_array(),
            camera_yaw: self.camera.yaw,
            camera_pitch: self.camera.pitch,
            walk_mode: self.walk_mode,
            party: self.party.clone(),
            defeated_actors: self.defeated_actors.clone(),
            opened_chests: self.opened_chests.clone(),
            active_facts: self.journal.active_facts.clone(),
            faction_scores: self.factions.to_array(),
            discovered_zones: self.discovered_zones.clone(),
            sky_time_hours,
        };
        match snap.write_to_file(path) {
            Ok(()) => {
                self.save_slots = SaveSnapshot::list_slots();
                self.audio.play_sfx(&self.vfs, SfxKind::UiClick);
                self.show_toast(format!("Saved to {label}!"));
            }
            Err(e) => {
                self.show_toast(format!("Save failed: {e}"));
            }
        }
    }

    fn load_from_path(&mut self, path: &PathBuf, label: &str) {
        match SaveSnapshot::read_from_file(path) {
            Ok(snap) => {
                self.party = snap.party;
                self.defeated_actors = snap.defeated_actors;
                self.opened_chests = snap.opened_chests;
                self.journal.active_facts = snap.active_facts;
                self.factions = FactionLedger::from_array(snap.faction_scores);
                if !snap.discovered_zones.is_empty() {
                    self.discovered_zones = snap.discovered_zones;
                }
                self.walk_mode = snap.walk_mode;
                self.load_level_matching(&snap.level_key);
                if let Some(scene) = self.gpu.as_mut().and_then(|g| g.scene.as_mut()) {
                    scene.sky_time_hours = snap.sky_time_hours;
                }
                self.camera.position = Vec3::from_array(snap.camera_pos);
                self.camera.yaw = snap.camera_yaw;
                self.camera.pitch = snap.camera_pitch;
                self.camera.velocity_y = 0.0;
                self.audio.play_sfx(&self.vfs, SfxKind::UiClick);
                self.show_toast(format!("Loaded {label}!"));
            }
            Err(e) => {
                self.show_toast(format!("Load failed ({label}): {e}"));
            }
        }
    }

    fn quicksave(&mut self) {
        let p = PathBuf::from(QUICKSAVE_PATH);
        self.save_to_path(&p, QUICKSAVE_PATH);
    }

    fn quickload(&mut self) {
        let p = PathBuf::from(QUICKSAVE_PATH);
        self.load_from_path(&p, QUICKSAVE_PATH);
    }

    fn cast_spell_from_book(&mut self, spell: UtilitySpell) {
        let res = cast_utility_spell(
            &mut self.party,
            &mut self.active_buffs,
            self.ui_state.selected_slot,
            spell,
        );
        if !res.ok {
            self.audio.play_sfx(&self.vfs, SfxKind::ErrorBeep);
            self.show_toast(res.message);
            return;
        }
        self.audio.play_sfx(&self.vfs, SfxKind::UtilitySpell);
        if res.trigger_knock_knock {
            let unlocked = self
                .gpu
                .as_mut()
                .and_then(|g| g.scene.as_mut())
                .and_then(|s| s.open_nearest_locked_door(self.camera.position));
            if let Some((door_id, door_name)) = unlocked {
                self.opened_chests.insert(door_id);
                self.journal.set_fact(9002, "WIZ8_MONASTERY_LOCK_OPENED");
                self.audio.play_sfx(&self.vfs, SfxKind::DoorOpen);
                self.show_toast(format!(
                    "{} Magically unlocked '{door_name}'!",
                    res.message
                ));
            } else {
                self.show_toast(format!(
                    "{} (No locked door nearby in this zone.)",
                    res.message
                ));
            }
        } else {
            self.show_toast(res.message);
        }
    }

    fn active_browser_total(&self) -> usize {
        match self.ui_state.overlay {
            WorldOverlay::Items => self.dbs.items.items.len(),
            WorldOverlay::Spells => self.dbs.spells.spells.len(),
            WorldOverlay::Monsters => self.dbs.monsters.monsters.len(),
            _ => 0,
        }
    }

    fn update_camera(&mut self, dt: f32) {
        if self.screen != AppScreen::World3d {
            return;
        }
        // Smooth Live 3D Combat Camera: frame the active 3D monster right in the open center viewport!
        if self.ui_state.overlay == WorldOverlay::Combat {
            if let Some(target_pos) = self.combat_camera_target {
                let to = target_pos - self.camera.position;
                let horiz = (to.x * to.x + to.z * to.z).sqrt().max(1.0);
                // FlyCamera forward = (yaw.sin()*pitch.cos(), pitch.sin(), -yaw.cos()*pitch.cos())
                let desired_yaw = to.x.atan2(-to.z);
                let desired_pitch = (to.y / horiz).atan().clamp(-0.55, 0.45);
                let mut dyaw = desired_yaw - self.camera.yaw;
                while dyaw > std::f32::consts::PI {
                    dyaw -= std::f32::consts::TAU;
                }
                while dyaw < -std::f32::consts::PI {
                    dyaw += std::f32::consts::TAU;
                }
                let blend = (dt * 6.5).min(1.0);
                self.camera.yaw += dyaw * blend;
                self.camera.pitch += (desired_pitch - self.camera.pitch) * blend;
            }
            return;
        }
        if self.ui_state.overlay != WorldOverlay::None {
            return;
        }
        let turn_speed = 1.8 * dt;
        if self.keys_down.contains(&KeyCode::ArrowLeft) {
            self.camera.yaw -= turn_speed;
        }
        if self.keys_down.contains(&KeyCode::ArrowRight) {
            self.camera.yaw += turn_speed;
        }
        if self.keys_down.contains(&KeyCode::ArrowUp) {
            self.camera.pitch = (self.camera.pitch + turn_speed).clamp(-1.45, 1.45);
        }
        if self.keys_down.contains(&KeyCode::ArrowDown) {
            self.camera.pitch = (self.camera.pitch - turn_speed).clamp(-1.45, 1.45);
        }

        let mult = if self.keys_down.contains(&KeyCode::ShiftLeft)
            || self.keys_down.contains(&KeyCode::ShiftRight)
        {
            if self.walk_mode { 2.2 } else { 4.0 }
        } else {
            1.0
        };
        let speed = self.camera.speed * mult * dt;

        if self.walk_mode {
            let fwd = self.camera.forward_xz();
            let right = self.camera.right();
            let mut move_xz = Vec3::ZERO;
            if self.keys_down.contains(&KeyCode::KeyW) {
                move_xz += fwd;
            }
            if self.keys_down.contains(&KeyCode::KeyS) {
                move_xz -= fwd;
            }
            if self.keys_down.contains(&KeyCode::KeyD) {
                move_xz += right;
            }
            if self.keys_down.contains(&KeyCode::KeyA) {
                move_xz -= right;
            }
            if move_xz.length_squared() > 1e-4 {
                move_xz = move_xz.normalize() * speed;
            }

            if let Some(scene) = self.gpu.as_ref().and_then(|g| g.scene.as_ref()) {
                let feet = Vec3::new(
                    self.camera.position.x,
                    self.camera.position.y - EYE_HEIGHT,
                    self.camera.position.z,
                );
                let in_water = scene.is_wading(feet) || scene.is_underwater(self.camera.position);
                if in_water {
                    move_xz *= 0.78;
                }
                if self.search_mode {
                    move_xz *= 0.72;
                }
                let desired_feet = feet + move_xz;
                let mut resolved = scene
                    .collider
                    .slide_horizontal(feet, desired_feet, PLAYER_RADIUS);
                resolved = scene.slide_against_closed_doors(feet, resolved, PLAYER_RADIUS);

                let prev_vy = self.camera.velocity_y;
                self.camera.velocity_y -= GRAVITY * dt;
                resolved.y += self.camera.velocity_y * dt;

                const MAX_STEP_DOWN: f32 = 280.0; // ~0.56 m downhill slope / stair stickiness
                if let Some(floor_y) =
                    scene
                        .collider
                        .ground_height_at(resolved.x, resolved.z, feet.y + MAX_STEP_UP)
                {
                    let stick_downhill = self.prev_grounded
                        && prev_vy <= 0.0
                        && resolved.y > floor_y
                        && (feet.y - floor_y) <= MAX_STEP_DOWN;
                    if resolved.y <= floor_y || stick_downhill {
                        // Smooth stair & slope interpolation when stepping up or walking downhill
                        let step_delta = floor_y - feet.y;
                        if self.prev_grounded && step_delta.abs() > 2.0 && step_delta.abs() <= MAX_STEP_UP {
                            let blend = (dt * 20.0).min(1.0);
                            resolved.y = feet.y + step_delta * blend;
                        } else {
                            resolved.y = floor_y;
                        }
                        if !self.prev_grounded && prev_vy < -1800.0 {
                            self.audio.play_sfx(&self.vfs, SfxKind::FallImpact);
                        }
                        self.camera.velocity_y = 0.0;
                        self.camera.grounded = true;
                    } else {
                        self.camera.grounded = false;
                    }
                } else {
                    self.camera.grounded = false;
                }
                self.prev_grounded = self.camera.grounded;

                let moved_horiz = Vec3::new(resolved.x - feet.x, 0.0, resolved.z - feet.z).length();
                self.camera.position = Vec3::new(resolved.x, resolved.y + EYE_HEIGHT, resolved.z);
                if self.camera.grounded && moved_horiz > 1.0 {
                    self.step_dist_accum += moved_horiz;
                    if self.settings.head_bob {
                        self.head_bob_phase += moved_horiz * 0.0066;
                        self.head_bob_offset = self.head_bob_phase.sin() * 14.0;
                    } else {
                        self.head_bob_offset *= (1.0 - dt * 10.0).max(0.0);
                    }
                    if self.step_dist_accum >= 950.0 {
                        self.step_dist_accum = 0.0;
                        let lvl_key = self
                            .level_keys
                            .get(self.current_level_idx)
                            .map(|s| s.as_str())
                            .unwrap_or("");
                        self.audio
                            .play_footstep(&self.vfs, lvl_key, self.step_counter, in_water);
                        self.step_counter = self.step_counter.wrapping_add(1);
                    }
                } else {
                    self.head_bob_offset *= (1.0 - dt * 10.0).max(0.0);
                }
            }

            // Search Mode [U] or Detect Secrets buff automatically reveals hidden Secret Stashes nearby!
            if self.search_mode || self.active_buffs.is_detect_secrets_active() {
                let search_radius = if self.active_buffs.is_detect_secrets_active() {
                    4200.0
                } else {
                    2600.0
                };
                let found = self
                    .gpu
                    .as_mut()
                    .and_then(|g| g.scene.as_mut())
                    .map(|s| s.discover_secrets_near(self.camera.position, search_radius))
                    .unwrap_or_default();
                if let Some(first_name) = found.first() {
                    self.audio.play_sfx(&self.vfs, SfxKind::JournalEntry);
                    self.audio.play_voice_bark(&self.vfs, 2, VoiceCue::SecretFound);
                    self.spawn_popup("SECRET FOUND!", 196.0, 175.0, rpg_ui::COL_GOLD);
                    self.show_toast(format!(
                        "Secret discovered: {first_name}! Approach and press [F] to loot!"
                    ));
                }
            }

            // Proximity auto-encounter when walking right into a patrolling hostile 3D creature!
            if Instant::now() >= self.combat_cooldown_until {
                let aggro = self
                    .gpu
                    .as_ref()
                    .and_then(|g| g.scene.as_ref())
                    .and_then(|scene| {
                        let cam = self.camera.position;
                        scene
                            .monsters
                            .iter()
                            .enumerate()
                            .filter(|(_, m)| m.alive && !m.is_npc)
                            .find(|(_, m)| cam.distance(m.position) < 850.0)
                            .map(|(i, m)| (i, m.label.clone(), m.mon_key.clone()))
                    });
                if let Some((idx, label, mon_key)) = aggro {
                    self.start_combat_with_actor(Some(idx), &label, &mon_key);
                }
            }
        } else {
            let fwd = self.camera.forward();
            let right = self.camera.right();
            if self.keys_down.contains(&KeyCode::KeyW) {
                self.camera.position += fwd * speed;
            }
            if self.keys_down.contains(&KeyCode::KeyS) {
                self.camera.position -= fwd * speed;
            }
            if self.keys_down.contains(&KeyCode::KeyD) {
                self.camera.position += right * speed;
            }
            if self.keys_down.contains(&KeyCode::KeyA) {
                self.camera.position -= right * speed;
            }
            if self.keys_down.contains(&KeyCode::Space) {
                self.camera.position.y += speed;
            }
            if self.keys_down.contains(&KeyCode::KeyQ)
                || self.keys_down.contains(&KeyCode::ControlLeft)
            {
                self.camera.position.y -= speed;
            }
        }
    }

    fn render_frame(&mut self) {
        let now = Instant::now();
        let dt = (now - self.last_frame).as_secs_f32().clamp(0.0, 0.1);
        let anim_time = (now - self.start_time).as_secs_f32();
        self.last_frame = now;
        self.update_camera(dt);

        let prompt = self.proximity_prompt_text();
        let highlighted_prop = if self.ui_state.overlay == WorldOverlay::None {
            self.find_nearby_target().and_then(|(t, _)| match t {
                NearbyTarget::Chest { idx, .. }
                | NearbyTarget::Door { idx, .. }
                | NearbyTarget::Switch { idx, .. } => Some(idx),
                _ => None,
            })
        } else {
            None
        };
        let toast_str = self.active_toast().map(|s| s.to_string());
        self.camera.fov_y_radians = self.settings.fov_deg.to_radians();

        let Some(gpu) = &mut self.gpu else {
            return;
        };

        let output = match gpu.surface.get_current_texture() {
            Ok(t) => t,
            Err(wgpu::SurfaceError::Lost | wgpu::SurfaceError::Outdated) => {
                gpu.surface.configure(&gpu.device, &gpu.config);
                return;
            }
            Err(e) => {
                log::warn!("Surface error: {e}");
                return;
            }
        };
        let view = output
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        let mut encoder = gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("frame_encoder"),
            });

        match self.screen {
            AppScreen::MainMenu => {
                let mut draws = Vec::with_capacity(16);
                draws.push(UiDrawCall::sprite(
                    &gpu.menu.bg,
                    0.0,
                    0.0,
                    VIRTUAL_WIDTH,
                    VIRTUAL_HEIGHT,
                ));
                draws.push(UiDrawCall::sprite(
                    &gpu.menu.panel,
                    (VIRTUAL_WIDTH - gpu.menu.panel.width as f32) * 0.5,
                    175.0,
                    gpu.menu.panel.width as f32,
                    gpu.menu.panel.height as f32,
                ));
                let btn_count = gpu.menu.btn_normal.len();
                for i in 0..btn_count {
                    let sprite = if self.pressed_btn == Some(i) {
                        &gpu.menu.btn_depressed[i]
                    } else if self.hovered_btn == Some(i) {
                        &gpu.menu.btn_highlight[i]
                    } else {
                        &gpu.menu.btn_normal[i]
                    };
                    draws.push(UiDrawCall::sprite(
                        sprite,
                        MENU_BTN_X,
                        MENU_BTN_Y0 + (i as f32) * MENU_BTN_STEP_Y,
                        MENU_BTN_W,
                        MENU_BTN_H,
                    ));
                }
                Ui2dRenderer::push_text_shadow(
                    &mut draws,
                    &gpu.rpg_ui.font_small,
                    24.0,
                    456.0,
                    1.0,
                    rpg_ui::COL_GOLD,
                    "WizRusty8 v1.0 | Complete Clean-Room Wizardry 8 Engine (34 Levels, Live 3D & Full RPG)",
                );
                if self.settings_open_on_main_menu {
                    build_settings_modal(
                        &mut draws,
                        &gpu.ui,
                        &gpu.rpg_ui,
                        &self.settings,
                        self.settings_row,
                        self.audio.is_muted(),
                        true,
                    );
                }
                gpu.ui.render(
                    &gpu.device,
                    &mut encoder,
                    &view,
                    gpu.config.width,
                    gpu.config.height,
                    &draws,
                );
            }
            AppScreen::PartyCreation => {
                let draws =
                    build_party_creation_draws(&gpu.ui, &gpu.rpg_ui, &self.party, &self.ui_state);
                gpu.ui.render(
                    &gpu.device,
                    &mut encoder,
                    &view,
                    gpu.config.width,
                    gpu.config.height,
                    &draws,
                );
            }
            AppScreen::World3d => {
                self.active_buffs.tick(dt);
                for p in &mut self.floating_popups {
                    p.life -= dt;
                }
                self.floating_popups.retain(|p| p.life > 0.0);
                if let Some((_, alpha)) = &mut self.screen_flash {
                    *alpha -= dt * 0.85;
                    if *alpha <= 0.0 {
                        self.screen_flash = None;
                    }
                }
                let mut level_name = String::from("World");
                let mut is_underwater = false;
                let mut is_wading = false;
                if let Some(scene) = &mut gpu.scene {
                    level_name = scene.name.clone();
                    scene.party_light_spell = self.active_buffs.is_light_active();
                    scene.fog_enabled = self.settings.fog_enabled;
                    scene.highlighted_prop_idx = highlighted_prop;
                    if scene.is_outdoor && self.settings.day_night_cycle {
                        scene.sky_time_hours = (scene.sky_time_hours + dt * 0.04).rem_euclid(24.0);
                    }
                    if self.ui_state.overlay == WorldOverlay::None
                        || self.ui_state.overlay == WorldOverlay::Combat
                    {
                        scene.update_actors_and_vfx(self.camera.position, dt);
                    }
                    let mut render_cam = FlyCamera {
                        position: self.camera.position,
                        yaw: self.camera.yaw,
                        pitch: self.camera.pitch,
                        fov_y_radians: self.camera.fov_y_radians,
                        speed: self.camera.speed,
                        velocity_y: self.camera.velocity_y,
                        grounded: self.camera.grounded,
                    };
                    if self.walk_mode && self.ui_state.overlay == WorldOverlay::None {
                        render_cam.position.y += self.head_bob_offset;
                    }
                    is_underwater = scene.is_underwater(render_cam.position);
                    let feet_pos = Vec3::new(
                        self.camera.position.x,
                        self.camera.position.y - EYE_HEIGHT,
                        self.camera.position.z,
                    );
                    is_wading = !is_underwater && scene.is_wading(feet_pos);
                    gpu.world.render(
                        &gpu.queue,
                        &mut encoder,
                        &view,
                        &render_cam,
                        scene,
                        anim_time,
                    );
                }
                let mut overlay_draws = build_world_overlay_draws(
                    &gpu.ui,
                    &gpu.rpg_ui,
                    &self.dbs,
                    &self.party,
                    &self.ui_state,
                    &level_name,
                    self.walk_mode,
                );
                match self.ui_state.overlay {
                    WorldOverlay::Inventory => {
                        build_inventory_modal(
                            &mut overlay_draws,
                            &gpu.ui,
                            &gpu.rpg_ui,
                            &self.party,
                            &self.ui_state,
                            self.selected_bp_idx,
                        );
                    }
                    WorldOverlay::Formation => {
                        build_formation_modal(
                            &mut overlay_draws,
                            &gpu.ui,
                            &gpu.rpg_ui,
                            &self.party,
                            self.ui_state.selected_slot,
                        );
                    }
                    WorldOverlay::Dialogue => {
                        if let Some(dlg) = &self.dialogue {
                            build_dialogue_modal(
                                &mut overlay_draws,
                                &gpu.ui,
                                &gpu.rpg_ui,
                                dlg,
                                &self.factions,
                                self.nsf_keys.len(),
                            );
                        }
                    }
                    WorldOverlay::Shop => {
                        let zf = Faction::for_level(&level_name);
                        build_shop_modal(
                            &mut overlay_draws,
                            &gpu.ui,
                            &gpu.rpg_ui,
                            &self.dbs,
                            &self.party,
                            &self.shop_state,
                            &self.factions,
                            zf,
                        );
                    }
                    WorldOverlay::Automap => {
                        if let Some(scene) = &gpu.scene {
                            build_automap_modal(
                                &mut overlay_draws,
                                &gpu.ui,
                                &gpu.rpg_ui,
                                scene,
                                &self.camera,
                                self.automap_zoom,
                            );
                        }
                    }
                    WorldOverlay::WorldMap => {
                        build_world_map_modal(
                            &mut overlay_draws,
                            &gpu.ui,
                            &gpu.rpg_ui,
                            &level_name,
                            &self.discovered_zones,
                            &self.journal,
                            &self.factions,
                            self.world_map_row,
                        );
                    }
                    WorldOverlay::Quests => {
                        build_quest_journal_modal(
                            &mut overlay_draws,
                            &gpu.ui,
                            &gpu.rpg_ui,
                            &self.journal,
                            &self.factions,
                        );
                    }
                    WorldOverlay::Skills => {
                        build_skills_levelup_modal(
                            &mut overlay_draws,
                            &gpu.ui,
                            &gpu.rpg_ui,
                            &self.party,
                            self.ui_state.selected_slot,
                            self.skills_row,
                        );
                    }
                    WorldOverlay::Lockpick => {
                        if let Some((_, lock)) = &self.lockpick {
                            build_lockpick_modal(
                                &mut overlay_draws,
                                &gpu.ui,
                                &gpu.rpg_ui,
                                &self.party,
                                lock,
                            );
                        }
                    }
                    WorldOverlay::Combat => {
                        if let Some(combat) = &self.combat {
                            build_combat_modal(
                                &mut overlay_draws,
                                &gpu.ui,
                                &gpu.rpg_ui,
                                &self.party,
                                combat,
                            );
                        }
                    }
                    WorldOverlay::SaveManager => {
                        build_save_manager_modal(
                            &mut overlay_draws,
                            &gpu.ui,
                            &gpu.rpg_ui,
                            &self.save_slots,
                            self.selected_save_slot,
                        );
                    }
                    WorldOverlay::Alchemy => {
                        build_alchemy_modal(
                            &mut overlay_draws,
                            &gpu.ui,
                            &gpu.rpg_ui,
                            &self.party,
                            self.selected_alchemy_idx,
                            self.workshop_tab,
                            self.ui_state.selected_slot,
                        );
                    }
                    WorldOverlay::Camp => {
                        let lvl_key = self
                            .level_keys
                            .get(self.current_level_idx)
                            .map(|s| s.as_str())
                            .unwrap_or("");
                        let safety = ZoneSafety::for_level(lvl_key);
                        let (time_lbl, nearest_dist) = gpu
                            .scene
                            .as_ref()
                            .map(|s| {
                                let d = s
                                    .monsters
                                    .iter()
                                    .filter(|m| m.alive && !m.is_npc)
                                    .map(|m| self.camera.position.distance(m.position))
                                    .min_by(|a, b| a.total_cmp(b));
                                (s.time_of_day_label(), d)
                            })
                            .unwrap_or(("Day", None));
                        build_camp_modal(
                            &mut overlay_draws,
                            &gpu.ui,
                            &gpu.rpg_ui,
                            &self.party,
                            safety,
                            time_lbl,
                            nearest_dist,
                            self.camp_row,
                        );
                    }
                    WorldOverlay::CampaignVictory => {
                        build_campaign_victory_modal(
                            &mut overlay_draws,
                            &gpu.ui,
                            &gpu.rpg_ui,
                            &self.party,
                            &self.journal,
                        );
                    }
                    WorldOverlay::PauseMenu => {
                        build_pause_menu_modal(
                            &mut overlay_draws,
                            &gpu.ui,
                            &gpu.rpg_ui,
                            self.pause_row,
                            &level_name,
                        );
                    }
                    WorldOverlay::Settings => {
                        build_settings_modal(
                            &mut overlay_draws,
                            &gpu.ui,
                            &gpu.rpg_ui,
                            &self.settings,
                            self.settings_row,
                            self.audio.is_muted(),
                            false,
                        );
                    }
                    WorldOverlay::None => {
                        if self.ui_state.show_hud {
                            if is_underwater || is_wading {
                                push_water_overlay(
                                    &mut overlay_draws,
                                    &gpu.ui,
                                    &gpu.rpg_ui,
                                    is_underwater,
                                    is_wading,
                                );
                            }
                            if self.search_mode {
                                push_search_mode_badge(
                                    &mut overlay_draws,
                                    &gpu.ui,
                                    &gpu.rpg_ui,
                                );
                            }
                            if let Some(scene) = &gpu.scene {
                                let nearest_enemy_dist = scene
                                    .monsters
                                    .iter()
                                    .filter(|m| m.alive && !m.is_npc)
                                    .map(|m| self.camera.position.distance(m.position))
                                    .min_by(|a, b| a.total_cmp(b));
                                push_classic_hud_widgets(
                                    &mut overlay_draws,
                                    &gpu.ui,
                                    &gpu.rpg_ui,
                                    self.camera.yaw,
                                    nearest_enemy_dist,
                                    scene.time_of_day_label(),
                                    &self.active_buffs,
                                );
                                if self.show_minimap {
                                    push_corner_minimap(
                                        &mut overlay_draws,
                                        &gpu.ui,
                                        &gpu.rpg_ui,
                                        scene,
                                        &self.camera,
                                    );
                                }
                            }
                            if self.settings.show_action_bar {
                                push_action_dock(
                                    &mut overlay_draws,
                                    &gpu.ui,
                                    &gpu.rpg_ui,
                                    self.hovered_dock_btn,
                                );
                            }
                        }
                    }
                    _ => {}
                }
                push_floating_popups_and_flash(
                    &mut overlay_draws,
                    &gpu.ui,
                    &gpu.rpg_ui,
                    &self.floating_popups,
                    self.screen_flash,
                );
                push_world_prompts(
                    &mut overlay_draws,
                    &gpu.ui,
                    &gpu.rpg_ui,
                    prompt.as_deref(),
                    toast_str.as_deref(),
                );
                gpu.ui.render_overlay(
                    &gpu.device,
                    &mut encoder,
                    &view,
                    gpu.config.width,
                    gpu.config.height,
                    &overlay_draws,
                );
            }
        }

        gpu.queue.submit(std::iter::once(encoder.finish()));
        output.present();
        gpu.window.request_redraw();
    }
}

fn load_sti_sprites(
    vfs: &Wiz8Vfs,
    ui: &Ui2dRenderer,
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    path: &str,
) -> Vec<GpuSprite> {
    let bytes = vfs
        .read(path)
        .unwrap_or_else(|e| panic!("missing required STI '{path}': {e}"));
    let sti = StiImage::parse(&bytes)
        .unwrap_or_else(|e| panic!("failed to decode STI '{path}': {e}"));
    sti.frames
        .iter()
        .enumerate()
        .map(|(i, f)| ui.upload_frame(device, queue, &format!("{path}#{i}"), f))
        .collect()
}

fn slot_from_digit_key(code: KeyCode) -> Option<usize> {
    match code {
        KeyCode::Digit1 => Some(0),
        KeyCode::Digit2 => Some(1),
        KeyCode::Digit3 => Some(2),
        KeyCode::Digit4 => Some(3),
        KeyCode::Digit5 => Some(4),
        KeyCode::Digit6 => Some(5),
        _ => None,
    }
}

impl ApplicationHandler for Wiz8App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.gpu.is_some() {
            return;
        }
        let attrs = Window::default_attributes()
            .with_title("WizRusty8 — Loading...")
            .with_inner_size(LogicalSize::new(1280.0, 960.0));
        let window = Arc::new(
            event_loop
                .create_window(attrs)
                .expect("create main window"),
        );

        let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor::default());
        let surface = instance
            .create_surface(window.clone())
            .expect("create wgpu surface");
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: Some(&surface),
            force_fallback_adapter: false,
        }))
        .expect("find compatible GPU adapter");

        let (device, queue) = pollster::block_on(adapter.request_device(
            &wgpu::DeviceDescriptor {
                label: Some("wiz8_device"),
                ..Default::default()
            },
            None,
        ))
        .expect("request wgpu device");

        let size = window.inner_size();
        let caps = surface.get_capabilities(&adapter);
        let format = caps
            .formats
            .iter()
            .copied()
            .find(|f| f.is_srgb())
            .unwrap_or(caps.formats[0]);
        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            width: size.width.max(1),
            height: size.height.max(1),
            present_mode: wgpu::PresentMode::AutoVsync,
            alpha_mode: caps.alpha_modes[0],
            view_formats: vec![],
            desired_maximum_frame_latency: 2,
        };
        surface.configure(&device, &config);

        let mut ui = Ui2dRenderer::new(&device, &queue, format);
        ui.set_theme(self.settings.ui_theme);
        if let Ok(bytes) = self.vfs.read("Data/DIALOGS/DIALOGBACKGROUND_DARK.STI") {
            if let Ok(sti) = StiImage::parse(&bytes) {
                if let Some(frame) = sti.frames.first() {
                    ui.set_classic_panel_bg(&device, &queue, frame);
                }
            }
        }
        let world = World3dRenderer::new(&device, format, config.width, config.height);

        let bg = load_sti_sprites(&self.vfs, &ui, &device, &queue, "Data/Options/INTRO_BG_MENU.STI")
            .remove(0);
        let panel = load_sti_sprites(&self.vfs, &ui, &device, &queue, "Data/Options/INTRO_MENU.STI")
            .remove(0);
        let btn_normal = load_sti_sprites(
            &self.vfs,
            &ui,
            &device,
            &queue,
            "Data/Options/INTROTEXT_NORMAL.STI",
        );
        let btn_highlight = load_sti_sprites(
            &self.vfs,
            &ui,
            &device,
            &queue,
            "Data/Options/INTROTEXT_HIGHLIGHT.STI",
        );
        let btn_depressed = load_sti_sprites(
            &self.vfs,
            &ui,
            &device,
            &queue,
            "Data/Options/INTROTEXT_DEPRESSED.STI",
        );
        let rpg_ui = RpgUiAssets::load(&self.vfs, &ui, &device, &queue);

        self.gpu = Some(GpuState {
            window: window.clone(),
            surface,
            device,
            queue,
            config,
            ui,
            world,
            menu: MainMenuAssets {
                bg,
                panel,
                btn_normal,
                btn_highlight,
                btn_depressed,
            },
            rpg_ui,
            scene: None,
        });

        if self.start_party_creation {
            self.enter_party_creation();
            self.audio
                .play_music_from_vfs(&self.vfs, "Data/Music/Main Menu Theme.mp3");
        } else if let Some(level_arg) = self.initial_level.clone() {
            self.load_level_matching(&level_arg);
        } else {
            self.enter_main_menu();
        }
        window.request_redraw();
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        _window_id: WindowId,
        event: WindowEvent,
    ) {
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(new_size) => {
                if let Some(gpu) = &mut self.gpu {
                    if new_size.width > 0 && new_size.height > 0 {
                        gpu.config.width = new_size.width;
                        gpu.config.height = new_size.height;
                        gpu.surface.configure(&gpu.device, &gpu.config);
                        gpu.world.resize(&gpu.device, new_size.width, new_size.height);
                    }
                }
            }
            WindowEvent::KeyboardInput { event, .. } => {
                if let PhysicalKey::Code(code) = event.physical_key {
                    match event.state {
                        ElementState::Pressed => {
                            let fresh = self.keys_down.insert(code);
                            if code == KeyCode::KeyM && fresh {
                                self.audio.toggle_mute();
                                return;
                            }
                            match self.screen {
                                AppScreen::MainMenu => {
                                    if self.settings_open_on_main_menu {
                                        match code {
                                            KeyCode::Escape if fresh => {
                                                self.settings_open_on_main_menu = false;
                                                self.apply_settings();
                                                self.audio.play_sfx(&self.vfs, SfxKind::MenuSwoosh);
                                            }
                                            KeyCode::ArrowDown => {
                                                self.settings_row =
                                                    (self.settings_row + 1) % SETTINGS_ROW_COUNT;
                                            }
                                            KeyCode::ArrowUp => {
                                                self.settings_row =
                                                    (self.settings_row + SETTINGS_ROW_COUNT - 1)
                                                        % SETTINGS_ROW_COUNT;
                                            }
                                            KeyCode::ArrowLeft | KeyCode::Minus => {
                                                self.settings.adjust_row(self.settings_row, -1);
                                                self.apply_settings();
                                                self.audio.play_sfx(&self.vfs, SfxKind::UiClick);
                                            }
                                            KeyCode::ArrowRight
                                            | KeyCode::Equal
                                            | KeyCode::Enter
                                            | KeyCode::Space => {
                                                self.settings.adjust_row(self.settings_row, 1);
                                                self.apply_settings();
                                                self.audio.play_sfx(&self.vfs, SfxKind::UiClick);
                                            }
                                            _ => {}
                                        }
                                        return;
                                    }
                                    match code {
                                        KeyCode::Escape if fresh => event_loop.exit(),
                                        KeyCode::KeyC if fresh => self.enter_party_creation(),
                                        KeyCode::ArrowDown => {
                                            let next = self.hovered_btn.map(|i| (i + 1) % 6).unwrap_or(0);
                                            self.hovered_btn = Some(next);
                                        }
                                        KeyCode::ArrowUp => {
                                            let prev = self.hovered_btn.map(|i| (i + 5) % 6).unwrap_or(0);
                                            self.hovered_btn = Some(prev);
                                        }
                                        KeyCode::Enter | KeyCode::Space if fresh => {
                                            let btn = self.hovered_btn.unwrap_or(0);
                                            self.activate_menu_button(btn, event_loop);
                                        }
                                        _ => {}
                                    }
                                }
                                AppScreen::PartyCreation => {
                                    if let Some(slot) = slot_from_digit_key(code) {
                                        if slot < self.party.members.len() {
                                            self.ui_state.selected_slot = slot;
                                            self.audio.play_sfx(&self.vfs, SfxKind::UiClick);
                                        }
                                        return;
                                    }
                                    match code {
                                        KeyCode::Escape if fresh => self.enter_main_menu(),
                                        KeyCode::Enter if fresh => {
                                            self.load_level_matching("MONASTERY1");
                                        }
                                        KeyCode::ArrowUp => {
                                            let n = AttributeKind::ALL.len();
                                            self.ui_state.selected_attr =
                                                (self.ui_state.selected_attr + n - 1) % n;
                                        }
                                        KeyCode::ArrowDown => {
                                            let n = AttributeKind::ALL.len();
                                            self.ui_state.selected_attr =
                                                (self.ui_state.selected_attr + 1) % n;
                                        }
                                        KeyCode::ArrowRight | KeyCode::Equal => {
                                            if let Some(hero) =
                                                self.party.members.get_mut(self.ui_state.selected_slot)
                                            {
                                                let kind =
                                                    AttributeKind::ALL[self.ui_state.selected_attr];
                                                hero.adjust_attribute(kind, 1);
                                            }
                                        }
                                        KeyCode::ArrowLeft | KeyCode::Minus => {
                                            if let Some(hero) =
                                                self.party.members.get_mut(self.ui_state.selected_slot)
                                            {
                                                let kind =
                                                    AttributeKind::ALL[self.ui_state.selected_attr];
                                                hero.adjust_attribute(kind, -1);
                                            }
                                        }
                                        KeyCode::KeyR if fresh => {
                                            if let Some(hero) =
                                                self.party.members.get_mut(self.ui_state.selected_slot)
                                            {
                                                let next_race = hero.race.next();
                                                hero.set_race_and_gender(next_race, hero.gender);
                                                self.audio.play_sfx(&self.vfs, SfxKind::UiClick);
                                            }
                                        }
                                        KeyCode::KeyX if fresh => {
                                            if let Some(hero) =
                                                self.party.members.get_mut(self.ui_state.selected_slot)
                                            {
                                                let next_gender = hero.gender.toggle();
                                                hero.set_race_and_gender(hero.race, next_gender);
                                                self.audio.play_sfx(&self.vfs, SfxKind::UiClick);
                                            }
                                        }
                                        KeyCode::KeyF if fresh => {
                                            if let Some(hero) =
                                                self.party.members.get_mut(self.ui_state.selected_slot)
                                            {
                                                let next_prof = hero.profession.next();
                                                hero.set_profession(next_prof);
                                                self.audio.play_sfx(&self.vfs, SfxKind::UiClick);
                                            }
                                        }
                                        KeyCode::KeyT if fresh => {
                                            if let Some(hero) =
                                                self.party.members.get_mut(self.ui_state.selected_slot)
                                            {
                                                hero.portrait_variant =
                                                    hero.portrait_variant.wrapping_add(1);
                                                self.audio.play_sfx(&self.vfs, SfxKind::UiClick);
                                            }
                                        }
                                        _ => {}
                                    }
                                }
                                AppScreen::World3d => {
                                    // 1. Active Combat modal captures input
                                    if self.ui_state.overlay == WorldOverlay::Combat {
                                        if let Some(slot) = slot_from_digit_key(code) {
                                            if let Some(c) = &mut self.combat {
                                                if slot < self.party.members.len() {
                                                    c.active_hero = slot;
                                                }
                                            }
                                            return;
                                        }
                                        match code {
                                            KeyCode::Tab if fresh => {
                                                if let Some(c) = &mut self.combat {
                                                    c.cycle_target();
                                                }
                                            }
                                            KeyCode::KeyA if fresh => {
                                                if let Some(c) = &mut self.combat {
                                                    let t = c.selected_target;
                                                    c.set_hero_action(
                                                        &self.party,
                                                        PlannedAction::Attack { target: t },
                                                    );
                                                }
                                            }
                                            KeyCode::KeyS if fresh => {
                                                if let Some(c) = &mut self.combat {
                                                    if let Some(h) = self.party.members.get(c.active_hero) {
                                                        if h.max_sp > 0 {
                                                            let cur = match c.planned.get(c.active_hero) {
                                                                Some(PlannedAction::CastSpell { spell, .. })
                                                                    if spell.is_offensive() =>
                                                                {
                                                                    Some(*spell)
                                                                }
                                                                _ => None,
                                                            };
                                                            let next_sp = match cur {
                                                                Some(s) => CombatSpell::next_offensive(Some(s)),
                                                                None => CombatSpell::default_offensive_for(
                                                                    h.profession.spell_school(),
                                                                )
                                                                .unwrap_or(CombatSpell::EnergyBlast),
                                                            };
                                                            let t = c.selected_target;
                                                            let pl = c.power_level;
                                                            c.set_hero_spell_stay(PlannedAction::CastSpell {
                                                                spell: next_sp,
                                                                power: pl,
                                                                target: t,
                                                            });
                                                            self.audio.play_sfx(&self.vfs, SfxKind::UiClick);
                                                        }
                                                    }
                                                }
                                            }
                                            KeyCode::KeyD if fresh => {
                                                if let Some(c) = &mut self.combat {
                                                    if let Some(h) = self.party.members.get(c.active_hero) {
                                                        if h.max_sp > 0 {
                                                            let cur = match c.planned.get(c.active_hero) {
                                                                Some(PlannedAction::CastSpell { spell, .. })
                                                                    if !spell.is_offensive() =>
                                                                {
                                                                    Some(*spell)
                                                                }
                                                                _ => None,
                                                            };
                                                            let next_sp = match cur {
                                                                Some(s) => CombatSpell::next_support(Some(s)),
                                                                None => CombatSpell::default_support_for(
                                                                    h.profession.spell_school(),
                                                                )
                                                                .unwrap_or(CombatSpell::HealWounds),
                                                            };
                                                            let pl = c.power_level;
                                                            c.set_hero_spell_stay(PlannedAction::CastSpell {
                                                                spell: next_sp,
                                                                power: pl,
                                                                target: 0,
                                                            });
                                                            self.audio.play_sfx(&self.vfs, SfxKind::UiClick);
                                                        }
                                                    }
                                                }
                                            }
                                            KeyCode::Equal | KeyCode::ArrowRight if fresh => {
                                                if let Some(c) = &mut self.combat {
                                                    c.adjust_power_level(1);
                                                }
                                            }
                                            KeyCode::Minus | KeyCode::ArrowLeft if fresh => {
                                                if let Some(c) = &mut self.combat {
                                                    c.adjust_power_level(-1);
                                                }
                                            }
                                            KeyCode::KeyV if fresh => {
                                                if let Some(c) = &mut self.combat {
                                                    c.set_hero_action(&self.party, PlannedAction::Defend);
                                                }
                                            }
                                            KeyCode::KeyF if fresh => {
                                                if let Some(c) = &mut self.combat {
                                                    let t = c.selected_target;
                                                    c.set_hero_action(
                                                        &self.party,
                                                        PlannedAction::UseSpecial { target: t },
                                                    );
                                                    self.audio.play_sfx(&self.vfs, SfxKind::UiClick);
                                                }
                                            }
                                            KeyCode::KeyQ if fresh => {
                                                if let Some(c) = &mut self.combat {
                                                    c.set_hero_action(&self.party, PlannedAction::UsePotion);
                                                }
                                            }
                                            KeyCode::KeyL if fresh => {
                                                if let Some(c) = &mut self.combat {
                                                    c.set_hero_action(&self.party, PlannedAction::Flee);
                                                }
                                            }
                                            KeyCode::KeyY | KeyCode::KeyG if fresh => {
                                                if let Some(c) = &self.combat {
                                                    self.ui_state.selected_slot = c.active_hero;
                                                }
                                                self.ui_state.overlay = WorldOverlay::Formation;
                                                self.audio.play_sfx(&self.vfs, SfxKind::UiClick);
                                            }
                                            KeyCode::KeyT if fresh => {
                                                let is_victory = matches!(
                                                    self.combat.as_ref().map(|c| c.outcome),
                                                    Some(CombatOutcome::Victory { .. })
                                                );
                                                if is_victory {
                                                    self.finish_combat_overlay();
                                                }
                                            }
                                            KeyCode::Enter | KeyCode::Space if fresh => {
                                                self.execute_combat_round();
                                            }
                                            KeyCode::Escape if fresh => {
                                                let done = self
                                                    .combat
                                                    .as_ref()
                                                    .map(|c| c.outcome != CombatOutcome::Ongoing)
                                                    .unwrap_or(true);
                                                if done {
                                                    self.finish_combat_overlay();
                                                }
                                            }
                                            _ => {}
                                        }
                                        return;
                                    }

                                    // 1b. Active 5-Zone Formation Wheel modal (`Y` or `G` in Combat)
                                    if self.ui_state.overlay == WorldOverlay::Formation {
                                        if let Some(slot) = slot_from_digit_key(code) {
                                            if slot < self.party.members.len() {
                                                self.ui_state.selected_slot = slot;
                                                if let Some(c) = &mut self.combat {
                                                    c.active_hero = slot;
                                                }
                                                self.audio.play_sfx(&self.vfs, SfxKind::UiClick);
                                            }
                                            return;
                                        }
                                        let set_zone = match code {
                                            KeyCode::KeyW | KeyCode::ArrowUp if fresh => Some(FormationZone::Front),
                                            KeyCode::KeyA | KeyCode::ArrowLeft if fresh => Some(FormationZone::Left),
                                            KeyCode::KeyD | KeyCode::ArrowRight if fresh => Some(FormationZone::Right),
                                            KeyCode::KeyS if fresh => Some(FormationZone::Center),
                                            KeyCode::KeyX | KeyCode::ArrowDown if fresh => Some(FormationZone::Rear),
                                            _ => None,
                                        };
                                        if let Some(z) = set_zone {
                                            if let Some(h) = self.party.members.get_mut(self.ui_state.selected_slot) {
                                                h.formation = z;
                                                let msg = format!("{} moved to {} zone!", h.name, z.label());
                                                self.audio.play_sfx(&self.vfs, SfxKind::UiClick);
                                                self.show_toast(msg);
                                            }
                                        } else if matches!(code, KeyCode::Escape | KeyCode::KeyY | KeyCode::KeyG) && fresh {
                                            self.ui_state.overlay = if self.combat.is_some() {
                                                WorldOverlay::Combat
                                            } else {
                                                WorldOverlay::None
                                            };
                                            self.audio.play_sfx(&self.vfs, SfxKind::UiClick);
                                        }
                                        return;
                                    }

                                    // 2. Active NPC Dialogue modal
                                    if self.ui_state.overlay == WorldOverlay::Dialogue {
                                        match code {
                                            KeyCode::Escape | KeyCode::KeyT if fresh => {
                                                self.ui_state.overlay = WorldOverlay::None;
                                            }
                                            KeyCode::KeyS if fresh => {
                                                self.open_zone_shop();
                                            }
                                            KeyCode::KeyR if fresh => {
                                                self.recruit_active_dialogue_rpc();
                                            }
                                            KeyCode::ArrowUp => {
                                                if let Some(d) = &mut self.dialogue {
                                                    d.move_topic(-1);
                                                }
                                            }
                                            KeyCode::ArrowDown => {
                                                if let Some(d) = &mut self.dialogue {
                                                    d.move_topic(1);
                                                }
                                            }
                                            KeyCode::Enter | KeyCode::Space if fresh => {
                                                let rep_event = if let Some(d) = &mut self.dialogue {
                                                    d.ask_selected_topic();
                                                    let tkey = format!("{}:{}", d.script.npc_key, d.selected_topic);
                                                    Some((tkey, Faction::for_npc_key(&d.script.npc_key)))
                                                } else {
                                                    None
                                                };
                                                if let Some((tkey, fac)) = rep_event {
                                                    if self.asked_topics.insert(tkey) {
                                                        let (sc, st) = self.factions.adjust(fac, 5);
                                                        self.audio.play_sfx(&self.vfs, SfxKind::JournalEntry);
                                                        self.show_toast(format!(
                                                            "{} standing improved: {:+} ({})!",
                                                            fac.name(),
                                                            sc,
                                                            st.label()
                                                        ));
                                                    } else {
                                                        self.audio.play_sfx(&self.vfs, SfxKind::UiClick);
                                                    }
                                                }
                                            }
                                            KeyCode::ArrowRight if fresh => {
                                                if let Some(d) = &self.dialogue {
                                                    let next = d.npc_list_idx + 1;
                                                    self.open_dialogue_by_index(next);
                                                }
                                            }
                                            KeyCode::ArrowLeft if fresh => {
                                                if let Some(d) = &self.dialogue {
                                                    let len = self.nsf_keys.len().max(1);
                                                    let prev = (d.npc_list_idx + len - 1) % len;
                                                    self.open_dialogue_by_index(prev);
                                                }
                                            }
                                            _ => {}
                                        }
                                        return;
                                    }

                                    // 2b. Active Merchant Buy/Sell Shop modal
                                    if self.ui_state.overlay == WorldOverlay::Shop {
                                        let m_count = self.dbs.npcs.merchants().len().max(1);
                                        let total = self.shop_list_len();
                                        match code {
                                            KeyCode::Escape | KeyCode::KeyJ if fresh => {
                                                self.ui_state.overlay = WorldOverlay::None;
                                            }
                                            KeyCode::KeyA if fresh => {
                                                // Merchant Paid Appraisal (`[A]` in Shop): appraises selected or first unidentified backpack item!
                                                let target_idx = if self.shop_state.mode == ShopMode::Sell
                                                    && self.shop_state.selected_row < self.party.backpack.len()
                                                    && !self.party.backpack[self.shop_state.selected_row].is_identified()
                                                {
                                                    Some(self.shop_state.selected_row)
                                                } else {
                                                    self.party.backpack.iter().position(|it| !it.is_identified())
                                                };
                                                if let Some(bi) = target_idx {
                                                    match self.party.merchant_appraise_item(bi) {
                                                        Ok(msg) => {
                                                            self.audio.play_sfx(&self.vfs, SfxKind::CashTrade);
                                                            self.show_toast(msg);
                                                        }
                                                        Err(err) => {
                                                            self.audio.play_sfx(&self.vfs, SfxKind::ErrorBeep);
                                                            self.show_toast(err);
                                                        }
                                                    }
                                                } else {
                                                    self.show_toast("All backpack items are already identified!");
                                                }
                                            }
                                            KeyCode::Tab if fresh => {
                                                self.shop_state.mode = match self.shop_state.mode {
                                                    ShopMode::Buy => ShopMode::Sell,
                                                    ShopMode::Sell => ShopMode::Buy,
                                                };
                                                self.shop_state.reset_cursor();
                                                self.audio.play_sfx(&self.vfs, SfxKind::UiClick);
                                            }
                                            KeyCode::ArrowRight if fresh => {
                                                self.shop_state.merchant_idx =
                                                    (self.shop_state.merchant_idx + 1) % m_count;
                                                self.shop_state.reset_cursor();
                                                self.audio.play_sfx(&self.vfs, SfxKind::UiClick);
                                            }
                                            KeyCode::ArrowLeft if fresh => {
                                                self.shop_state.merchant_idx =
                                                    (self.shop_state.merchant_idx + m_count - 1) % m_count;
                                                self.shop_state.reset_cursor();
                                                self.audio.play_sfx(&self.vfs, SfxKind::UiClick);
                                            }
                                            KeyCode::ArrowDown => {
                                                self.shop_state.move_selection(1, total);
                                            }
                                            KeyCode::ArrowUp => {
                                                self.shop_state.move_selection(-1, total);
                                            }
                                            KeyCode::PageDown => {
                                                self.shop_state
                                                    .move_selection(SHOP_PAGE_ROWS as isize, total);
                                            }
                                            KeyCode::PageUp => {
                                                self.shop_state
                                                    .move_selection(-(SHOP_PAGE_ROWS as isize), total);
                                            }
                                            KeyCode::Enter if fresh => {
                                                self.execute_shop_trade();
                                            }
                                            _ => {}
                                        }
                                        return;
                                    }

                                    // 2c. Active Full-Screen Automap modal (zoom + toggleable)
                                    if self.ui_state.overlay == WorldOverlay::Automap {
                                        match code {
                                            KeyCode::Escape | KeyCode::KeyV if fresh => {
                                                self.ui_state.overlay = WorldOverlay::None;
                                            }
                                            KeyCode::Tab if fresh => {
                                                self.show_minimap = !self.show_minimap;
                                                self.show_toast(if self.show_minimap {
                                                    "Corner Minimap: ON"
                                                } else {
                                                    "Corner Minimap: OFF"
                                                });
                                            }
                                            KeyCode::Equal | KeyCode::PageUp => {
                                                self.automap_zoom =
                                                    (self.automap_zoom + 0.25).clamp(1.0, 4.0);
                                            }
                                            KeyCode::Minus | KeyCode::PageDown => {
                                                self.automap_zoom =
                                                    (self.automap_zoom - 0.25).clamp(1.0, 4.0);
                                            }
                                            _ => {}
                                        }
                                        return;
                                    }

                                    // 2d. Active Locks & Traps Tumbler Mini-Game
                                    if self.ui_state.overlay == WorldOverlay::Lockpick {
                                        if let Some(pin) = slot_from_digit_key(code) {
                                            if let Some((_, lock)) = &mut self.lockpick {
                                                let ok = lock.pick_pin(pin, &mut self.party);
                                                if lock.outcome == LockpickOutcome::Unlocked {
                                                    self.audio.play_sfx(&self.vfs, SfxKind::LockSuccess);
                                                } else if ok {
                                                    self.audio.play_sfx(&self.vfs, SfxKind::LockPin);
                                                } else {
                                                    self.audio.play_sfx(&self.vfs, SfxKind::LockFail);
                                                }
                                            }
                                            return;
                                        }
                                        match code {
                                            KeyCode::Escape if fresh => {
                                                self.lockpick = None;
                                                self.ui_state.overlay = WorldOverlay::None;
                                            }
                                            KeyCode::KeyI if fresh => {
                                                if let Some((_, lock)) = &mut self.lockpick {
                                                    let ok = lock.inspect_trap(&self.party);
                                                    self.audio.play_sfx(
                                                        &self.vfs,
                                                        if ok { SfxKind::JournalEntry } else { SfxKind::UiClick },
                                                    );
                                                }
                                            }
                                            KeyCode::KeyD if fresh => {
                                                let mut alarm = false;
                                                if let Some((_, lock)) = &mut self.lockpick {
                                                    let ok = lock.disarm_trap(&mut self.party);
                                                    alarm = lock.alarm_triggered;
                                                    self.audio.play_sfx(
                                                        &self.vfs,
                                                        if ok {
                                                            SfxKind::LockPin
                                                        } else {
                                                            SfxKind::WeaponHit
                                                        },
                                                    );
                                                }
                                                if alarm {
                                                    self.lockpick = None;
                                                    self.ui_state.overlay = WorldOverlay::None;
                                                    self.show_toast("ALARM TRAP! Nearby foes rush into ambush!");
                                                    self.start_nearest_combat();
                                                }
                                            }
                                            KeyCode::KeyX if fresh => {
                                                let mut alarm = false;
                                                if let Some((_, lock)) = &mut self.lockpick {
                                                    let ok = lock.force_lock(&mut self.party);
                                                    alarm = lock.alarm_triggered;
                                                    self.audio.play_sfx(
                                                        &self.vfs,
                                                        if ok {
                                                            SfxKind::ForceSuccess
                                                        } else {
                                                            SfxKind::ForceFail
                                                        },
                                                    );
                                                }
                                                if alarm {
                                                    self.lockpick = None;
                                                    self.ui_state.overlay = WorldOverlay::None;
                                                    self.show_toast("ALARM TRAP! Nearby foes rush into ambush!");
                                                    self.start_nearest_combat();
                                                }
                                            }
                                            KeyCode::Enter | KeyCode::Space if fresh => {
                                                let unlocked = self
                                                    .lockpick
                                                    .as_ref()
                                                    .map(|(_, l)| l.outcome == LockpickOutcome::Unlocked)
                                                    .unwrap_or(false);
                                                if unlocked {
                                                    self.finish_lockpick_overlay();
                                                }
                                            }
                                            _ => {}
                                        }
                                        return;
                                    }

                                    // 2d-b. Active Camp & Rest modal (`R` key)
                                    if self.ui_state.overlay == WorldOverlay::Camp {
                                        let total = CampDuration::ALL.len();
                                        if let Some(slot) = slot_from_digit_key(code) {
                                            if fresh && slot < total {
                                                self.camp_row = slot;
                                                self.perform_camp_rest(CampDuration::ALL[slot]);
                                            }
                                            return;
                                        }
                                        match code {
                                            KeyCode::Escape | KeyCode::KeyR if fresh => {
                                                self.ui_state.overlay = WorldOverlay::None;
                                                self.audio.play_sfx(&self.vfs, SfxKind::MenuSwoosh);
                                            }
                                            KeyCode::ArrowDown => {
                                                self.camp_row = (self.camp_row + 1) % total;
                                                self.audio.play_sfx(&self.vfs, SfxKind::UiClick);
                                            }
                                            KeyCode::ArrowUp => {
                                                self.camp_row = (self.camp_row + total - 1) % total;
                                                self.audio.play_sfx(&self.vfs, SfxKind::UiClick);
                                            }
                                            KeyCode::Enter | KeyCode::Space if fresh => {
                                                let dur = CampDuration::ALL[self.camp_row % total];
                                                self.perform_camp_rest(dur);
                                            }
                                            _ => {}
                                        }
                                        return;
                                    }

                                    // 2e. Active Skills & Level-Up Sheet
                                    if self.ui_state.overlay == WorldOverlay::Skills {
                                        if let Some(slot) = slot_from_digit_key(code) {
                                            if slot < self.party.members.len() {
                                                self.ui_state.selected_slot = slot;
                                            }
                                            return;
                                        }
                                        let total_rows = AttributeKind::ALL.len() + SkillKind::ALL.len();
                                        match code {
                                            KeyCode::Escape | KeyCode::KeyZ if fresh => {
                                                self.ui_state.overlay = WorldOverlay::None;
                                            }
                                            KeyCode::KeyC if fresh => {
                                                if let Some(h) = self
                                                    .party
                                                    .members
                                                    .get_mut(self.ui_state.selected_slot)
                                                {
                                                    let eligible = h.eligible_class_switches();
                                                    if let Some(&next_p) = eligible.first() {
                                                        match h.switch_profession(next_p) {
                                                            Ok(msg) => {
                                                                self.audio.play_sfx(&self.vfs, SfxKind::LevelUp);
                                                                self.show_toast(msg);
                                                            }
                                                            Err(err) => {
                                                                self.audio.play_sfx(&self.vfs, SfxKind::ErrorBeep);
                                                                self.show_toast(err);
                                                            }
                                                        }
                                                    } else {
                                                        self.audio.play_sfx(&self.vfs, SfxKind::ErrorBeep);
                                                        self.show_toast(
                                                            "No other eligible classes yet — invest Attribute Points!",
                                                        );
                                                    }
                                                }
                                            }
                                            KeyCode::ArrowDown => {
                                                self.skills_row = (self.skills_row + 1) % total_rows;
                                            }
                                            KeyCode::ArrowUp => {
                                                self.skills_row =
                                                    (self.skills_row + total_rows - 1) % total_rows;
                                            }
                                            KeyCode::ArrowRight | KeyCode::Equal | KeyCode::Enter
                                                if fresh =>
                                            {
                                                if let Some(hero) =
                                                    self.party.members.get_mut(self.ui_state.selected_slot)
                                                {
                                                    let ok = if self.skills_row < AttributeKind::ALL.len() {
                                                        hero.adjust_attribute(
                                                            AttributeKind::ALL[self.skills_row],
                                                            1,
                                                        )
                                                    } else {
                                                        hero.spend_skill_point(
                                                            SkillKind::ALL[self.skills_row - 7],
                                                        )
                                                    };
                                                    if ok {
                                                        self.audio.play_sfx(&self.vfs, SfxKind::UiClick);
                                                    }
                                                }
                                            }
                                            _ => {}
                                        }
                                        return;
                                    }

                                    // 3. Active Inventory & Equipment modal
                                    if self.ui_state.overlay == WorldOverlay::Inventory {
                                        if let Some(slot) = slot_from_digit_key(code) {
                                            if slot < self.party.members.len() {
                                                self.ui_state.selected_slot = slot;
                                            }
                                            return;
                                        }
                                        match code {
                                            KeyCode::Escape | KeyCode::KeyE if fresh => {
                                                self.ui_state.overlay = WorldOverlay::None;
                                            }
                                            KeyCode::ArrowDown => {
                                                if !self.party.backpack.is_empty() {
                                                    self.selected_bp_idx = (self.selected_bp_idx + 1)
                                                        .min(self.party.backpack.len() - 1);
                                                }
                                            }
                                            KeyCode::ArrowUp => {
                                                self.selected_bp_idx =
                                                    self.selected_bp_idx.saturating_sub(1);
                                            }
                                            KeyCode::KeyI if fresh => {
                                                match self.party.identify_backpack_item(
                                                    self.ui_state.selected_slot,
                                                    self.selected_bp_idx,
                                                ) {
                                                    Ok(msg) => {
                                                        self.audio.play_sfx(&self.vfs, SfxKind::UtilitySpell);
                                                        self.show_toast(msg);
                                                    }
                                                    Err(err) => {
                                                        self.audio.play_sfx(&self.vfs, SfxKind::ErrorBeep);
                                                        self.show_toast(err);
                                                    }
                                                }
                                            }
                                            KeyCode::Enter if fresh => {
                                                if let Some(msg) = self
                                                    .party
                                                    .use_or_equip_backpack_item(
                                                        self.ui_state.selected_slot,
                                                        self.selected_bp_idx,
                                                    )
                                                {
                                                    if !self.party.backpack.is_empty() {
                                                        self.selected_bp_idx = self
                                                            .selected_bp_idx
                                                            .min(self.party.backpack.len() - 1);
                                                    } else {
                                                        self.selected_bp_idx = 0;
                                                    }
                                                    self.audio.play_sfx(&self.vfs, SfxKind::UiClick);
                                                    self.show_toast(msg);
                                                }
                                            }
                                            _ => {}
                                        }
                                        return;
                                    }

                                    // 3b. Active 8-Slot Save/Load Manager (`F8`)
                                    if self.ui_state.overlay == WorldOverlay::SaveManager {
                                        let total = self.save_slots.len().max(1);
                                        match code {
                                            KeyCode::Escape | KeyCode::F8 if fresh => {
                                                self.ui_state.overlay = WorldOverlay::None;
                                            }
                                            KeyCode::ArrowDown => {
                                                self.selected_save_slot =
                                                    (self.selected_save_slot + 1) % total;
                                            }
                                            KeyCode::ArrowUp => {
                                                self.selected_save_slot =
                                                    (self.selected_save_slot + total - 1) % total;
                                            }
                                            KeyCode::KeyS if fresh => {
                                                let slot_num = self.selected_save_slot + 1;
                                                let path = SaveSnapshot::slot_path(slot_num);
                                                self.save_to_path(&path, &format!("Slot {slot_num}"));
                                            }
                                            KeyCode::KeyL | KeyCode::Enter if fresh => {
                                                let slot_num = self.selected_save_slot + 1;
                                                let exists = self
                                                    .save_slots
                                                    .get(self.selected_save_slot)
                                                    .map(|m| m.exists)
                                                    .unwrap_or(false);
                                                if exists {
                                                    let path = SaveSnapshot::slot_path(slot_num);
                                                    self.load_from_path(&path, &format!("Slot {slot_num}"));
                                                } else {
                                                    self.show_toast(format!("Slot {slot_num} is empty!"));
                                                }
                                            }
                                            _ => {}
                                        }
                                        return;
                                    }

                                    // 3c. Active Spellbook (`B`) — Keys 1-9 cast out-of-combat Utility Spells!
                                    if self.ui_state.overlay == WorldOverlay::Spells {
                                        let cast_idx = match code {
                                            KeyCode::Digit1 => Some(0),
                                            KeyCode::Digit2 => Some(1),
                                            KeyCode::Digit3 => Some(2),
                                            KeyCode::Digit4 => Some(3),
                                            KeyCode::Digit5 => Some(4),
                                            KeyCode::Digit6 => Some(5),
                                            KeyCode::Digit7 => Some(6),
                                            KeyCode::Digit8 => Some(7),
                                            KeyCode::Digit9 => Some(8),
                                            _ => None,
                                        };
                                        if let Some(si) = cast_idx.filter(|_| fresh) {
                                            if let Some(&sp) = UtilitySpell::ALL.get(si) {
                                                self.cast_spell_from_book(sp);
                                            }
                                            return;
                                        }
                                    }

                                    // 3d. Active Workshop Modal (`X`): Tab 0=Alchemy, Tab 1=Engineering & Coating, Tab 2=Hub Stash
                                    if self.ui_state.overlay == WorldOverlay::Alchemy {
                                        let total = match self.workshop_tab {
                                            0 => AlchemyRecipe::ALL.len(),
                                            1 => GadgetBlueprint::ALL.len() + WeaponCoat::ALL.len(),
                                            _ => self.party.stash.len().max(1),
                                        };
                                        if let Some(slot) = slot_from_digit_key(code) {
                                            if fresh {
                                                if self.workshop_tab == 1 && slot < self.party.members.len() {
                                                    self.ui_state.selected_slot = slot;
                                                    self.audio.play_sfx(&self.vfs, SfxKind::UiClick);
                                                } else if self.workshop_tab == 0 && slot < AlchemyRecipe::ALL.len() {
                                                    self.selected_alchemy_idx = slot;
                                                    match mix_alchemy_recipe(&mut self.party, AlchemyRecipe::ALL[slot]) {
                                                        Ok(msg) => {
                                                            self.audio.play_sfx(&self.vfs, SfxKind::AlchemyBrew);
                                                            self.show_toast(msg);
                                                        }
                                                        Err(err) => {
                                                            self.audio.play_sfx(&self.vfs, SfxKind::ErrorBeep);
                                                            self.show_toast(err);
                                                        }
                                                    }
                                                }
                                            }
                                            return;
                                        }
                                        match code {
                                            KeyCode::Escape | KeyCode::KeyX if fresh => {
                                                self.ui_state.overlay = WorldOverlay::None;
                                            }
                                            KeyCode::Tab if fresh => {
                                                self.workshop_tab = (self.workshop_tab + 1) % 3;
                                                self.selected_alchemy_idx = 0;
                                                self.audio.play_sfx(&self.vfs, SfxKind::UiClick);
                                            }
                                            KeyCode::ArrowDown => {
                                                self.selected_alchemy_idx =
                                                    (self.selected_alchemy_idx + 1) % total;
                                            }
                                            KeyCode::ArrowUp => {
                                                self.selected_alchemy_idx =
                                                    (self.selected_alchemy_idx + total - 1) % total;
                                            }
                                            KeyCode::KeyD if fresh && self.workshop_tab == 2 => {
                                                if let Some(msg) = self.party.deposit_to_stash(0) {
                                                    self.audio.play_sfx(&self.vfs, SfxKind::UiClick);
                                                    self.show_toast(msg);
                                                } else {
                                                    self.audio.play_sfx(&self.vfs, SfxKind::ErrorBeep);
                                                    self.show_toast("Backpack is empty!");
                                                }
                                            }
                                            KeyCode::Enter | KeyCode::Space if fresh => match self.workshop_tab {
                                                0 => {
                                                    let r = AlchemyRecipe::ALL[self.selected_alchemy_idx % AlchemyRecipe::ALL.len()];
                                                    match mix_alchemy_recipe(&mut self.party, r) {
                                                        Ok(msg) => {
                                                            self.audio.play_sfx(&self.vfs, SfxKind::AlchemyBrew);
                                                            self.show_toast(msg);
                                                        }
                                                        Err(err) => {
                                                            self.audio.play_sfx(&self.vfs, SfxKind::ErrorBeep);
                                                            self.show_toast(err);
                                                        }
                                                    }
                                                }
                                                1 => {
                                                    let n_bp = GadgetBlueprint::ALL.len();
                                                    let res = if self.selected_alchemy_idx < n_bp {
                                                        assemble_gadget(&mut self.party, GadgetBlueprint::ALL[self.selected_alchemy_idx])
                                                    } else {
                                                        let ci = (self.selected_alchemy_idx - n_bp) % WeaponCoat::ALL.len();
                                                        coat_equipped_weapon(&mut self.party, self.ui_state.selected_slot, WeaponCoat::ALL[ci])
                                                    };
                                                    match res {
                                                        Ok(msg) => {
                                                            self.audio.play_sfx(&self.vfs, SfxKind::AlchemyBrew);
                                                            self.show_toast(msg);
                                                        }
                                                        Err(err) => {
                                                            self.audio.play_sfx(&self.vfs, SfxKind::ErrorBeep);
                                                            self.show_toast(err);
                                                        }
                                                    }
                                                }
                                                _ => {
                                                    if let Some(msg) = self.party.withdraw_from_stash(self.selected_alchemy_idx) {
                                                        if !self.party.stash.is_empty() {
                                                            self.selected_alchemy_idx = self.selected_alchemy_idx.min(self.party.stash.len() - 1);
                                                        } else {
                                                            self.selected_alchemy_idx = 0;
                                                        }
                                                        self.audio.play_sfx(&self.vfs, SfxKind::UiClick);
                                                        self.show_toast(msg);
                                                    }
                                                }
                                            },
                                            _ => {}
                                        }
                                        return;
                                    }

                                    // 3e. Cosmic Circle Campaign Victory modal
                                    if self.ui_state.overlay == WorldOverlay::CampaignVictory {
                                        if matches!(code, KeyCode::Enter | KeyCode::Space | KeyCode::Escape) && fresh {
                                            self.ui_state.overlay = WorldOverlay::None;
                                        }
                                        return;
                                    }

                                    // 3f. In-Game Pause Menu (`Esc`)
                                    if self.ui_state.overlay == WorldOverlay::PauseMenu {
                                        let total = PAUSE_MENU_ITEMS.len();
                                        match code {
                                            KeyCode::Escape if fresh => {
                                                self.ui_state.overlay = WorldOverlay::None;
                                                self.audio.play_sfx(&self.vfs, SfxKind::MenuSwoosh);
                                            }
                                            KeyCode::ArrowDown => {
                                                self.pause_row = (self.pause_row + 1) % total;
                                                self.audio.play_sfx(&self.vfs, SfxKind::UiClick);
                                            }
                                            KeyCode::ArrowUp => {
                                                self.pause_row =
                                                    (self.pause_row + total - 1) % total;
                                                self.audio.play_sfx(&self.vfs, SfxKind::UiClick);
                                            }
                                            KeyCode::Enter | KeyCode::Space if fresh => {
                                                let idx = self.pause_row;
                                                self.activate_pause_menu_item(idx, event_loop);
                                            }
                                            _ => {}
                                        }
                                        return;
                                    }

                                    // 3g. Audio, Video & Gameplay Settings Menu
                                    if self.ui_state.overlay == WorldOverlay::Settings {
                                        match code {
                                            KeyCode::Escape if fresh => {
                                                self.apply_settings();
                                                self.ui_state.overlay = WorldOverlay::PauseMenu;
                                                self.audio.play_sfx(&self.vfs, SfxKind::MenuSwoosh);
                                            }
                                            KeyCode::ArrowDown => {
                                                self.settings_row =
                                                    (self.settings_row + 1) % SETTINGS_ROW_COUNT;
                                            }
                                            KeyCode::ArrowUp => {
                                                self.settings_row =
                                                    (self.settings_row + SETTINGS_ROW_COUNT - 1)
                                                        % SETTINGS_ROW_COUNT;
                                            }
                                            KeyCode::ArrowLeft | KeyCode::Minus => {
                                                self.settings.adjust_row(self.settings_row, -1);
                                                self.apply_settings();
                                                self.audio.play_sfx(&self.vfs, SfxKind::UiClick);
                                            }
                                            KeyCode::ArrowRight
                                            | KeyCode::Equal
                                            | KeyCode::Enter
                                            | KeyCode::Space => {
                                                self.settings.adjust_row(self.settings_row, 1);
                                                self.apply_settings();
                                                self.audio.play_sfx(&self.vfs, SfxKind::UiClick);
                                            }
                                            _ => {}
                                        }
                                        return;
                                    }

                                    if let Some(slot) = slot_from_digit_key(code) {
                                        if slot < self.party.members.len() {
                                            self.ui_state.selected_slot = slot;
                                        }
                                        return;
                                    }

                                    // 3h. Dominus World Map & Fast-Travel (`F7`)
                                    if self.ui_state.overlay == WorldOverlay::WorldMap {
                                        let total = DOMINUS_REGIONS.len();
                                        match code {
                                            KeyCode::Escape | KeyCode::F7 if fresh => {
                                                self.ui_state.overlay = WorldOverlay::None;
                                                self.audio.play_sfx(&self.vfs, SfxKind::MenuSwoosh);
                                            }
                                            KeyCode::ArrowDown => {
                                                self.world_map_row = (self.world_map_row + 1) % total;
                                                self.audio.play_sfx(&self.vfs, SfxKind::UiClick);
                                            }
                                            KeyCode::ArrowUp => {
                                                self.world_map_row =
                                                    (self.world_map_row + total - 1) % total;
                                                self.audio.play_sfx(&self.vfs, SfxKind::UiClick);
                                            }
                                            KeyCode::ArrowRight | KeyCode::ArrowLeft => {
                                                self.world_map_row = (self.world_map_row + 6) % total;
                                                self.audio.play_sfx(&self.vfs, SfxKind::UiClick);
                                            }
                                            KeyCode::Enter | KeyCode::Space if fresh => {
                                                let r = &DOMINUS_REGIONS[self.world_map_row % total];
                                                let r_name = r.name;
                                                let query = r.level_query;
                                                self.ui_state.overlay = WorldOverlay::None;
                                                self.load_level_matching(query);
                                                self.audio.play_sfx(&self.vfs, SfxKind::UtilitySpell);
                                                self.show_toast(format!("Fast-traveled to {r_name}!"));
                                            }
                                            _ => {}
                                        }
                                        return;
                                    }

                                    // 4. DB browser scroll keys
                                    if matches!(
                                        self.ui_state.overlay,
                                        WorldOverlay::Items
                                            | WorldOverlay::Spells
                                            | WorldOverlay::Monsters
                                    ) {
                                        let total = self.active_browser_total();
                                        match code {
                                            KeyCode::ArrowDown => {
                                                self.ui_state.scroll_list(1, total, BROWSER_PAGE_ROWS);
                                                return;
                                            }
                                            KeyCode::ArrowUp => {
                                                self.ui_state.scroll_list(-1, total, BROWSER_PAGE_ROWS);
                                                return;
                                            }
                                            KeyCode::PageDown => {
                                                self.ui_state.scroll_list(
                                                    BROWSER_PAGE_ROWS as isize,
                                                    total,
                                                    BROWSER_PAGE_ROWS,
                                                );
                                                return;
                                            }
                                            KeyCode::PageUp => {
                                                self.ui_state.scroll_list(
                                                    -(BROWSER_PAGE_ROWS as isize),
                                                    total,
                                                    BROWSER_PAGE_ROWS,
                                                );
                                                return;
                                            }
                                            _ => {}
                                        }
                                    }

                                    // 5. General 3D world hotkeys
                                    match code {
                                        KeyCode::Escape if fresh => {
                                            if self.ui_state.overlay != WorldOverlay::None {
                                                self.ui_state.overlay = WorldOverlay::None;
                                                self.audio.play_sfx(&self.vfs, SfxKind::MenuSwoosh);
                                            } else {
                                                self.pause_row = 0;
                                                self.ui_state.overlay = WorldOverlay::PauseMenu;
                                                self.audio.play_sfx(&self.vfs, SfxKind::MenuSwoosh);
                                            }
                                        }
                                        KeyCode::F5 if fresh => self.quicksave(),
                                        KeyCode::F6 if fresh => {
                                            if let Some(scene) = self.gpu.as_mut().and_then(|g| g.scene.as_mut()) {
                                                let lbl = scene.advance_time_of_day();
                                                self.audio.play_sfx(&self.vfs, SfxKind::UiClick);
                                                self.show_toast(format!(
                                                    "Time of Day: {lbl} (3D Sky Dome & horizon lighting updated)"
                                                ));
                                            }
                                        }
                                        KeyCode::F7 if fresh => {
                                            self.ui_state.toggle_overlay(WorldOverlay::WorldMap);
                                            self.audio.play_sfx(&self.vfs, SfxKind::MenuSwoosh);
                                        }
                                        KeyCode::F8 if fresh => {
                                            self.save_slots = SaveSnapshot::list_slots();
                                            self.ui_state.toggle_overlay(WorldOverlay::SaveManager);
                                            self.audio.play_sfx(&self.vfs, SfxKind::UiClick);
                                        }
                                        KeyCode::F9 if fresh => self.quickload(),
                                        KeyCode::Tab if fresh => {
                                            self.show_minimap = !self.show_minimap;
                                            self.audio.play_sfx(&self.vfs, SfxKind::UiClick);
                                            self.show_toast(if self.show_minimap {
                                                "Corner Minimap: ON (Press V for Full Automap)"
                                            } else {
                                                "Corner Minimap: OFF (Press Tab to restore)"
                                            });
                                        }
                                        KeyCode::KeyV if fresh => {
                                            self.ui_state.toggle_overlay(WorldOverlay::Automap);
                                            self.audio.play_sfx(&self.vfs, SfxKind::UiClick);
                                        }
                                        KeyCode::KeyL if fresh => {
                                            self.ui_state.toggle_overlay(WorldOverlay::Quests);
                                            self.audio.play_sfx(&self.vfs, SfxKind::UiClick);
                                        }
                                        KeyCode::KeyZ if fresh => {
                                            self.ui_state.toggle_overlay(WorldOverlay::Skills);
                                            self.audio.play_sfx(&self.vfs, SfxKind::UiClick);
                                        }
                                        KeyCode::KeyY if fresh => {
                                            self.ui_state.toggle_overlay(WorldOverlay::Formation);
                                            self.audio.play_sfx(&self.vfs, SfxKind::UiClick);
                                        }
                                        KeyCode::KeyX if fresh => {
                                            self.ui_state.toggle_overlay(WorldOverlay::Alchemy);
                                            self.audio.play_sfx(&self.vfs, SfxKind::UiClick);
                                        }
                                        KeyCode::KeyJ if fresh => self.open_zone_shop(),
                                        KeyCode::KeyF if fresh => self.interact_nearby(),
                                        KeyCode::KeyK if fresh => self.start_nearest_combat(),
                                        KeyCode::KeyT if fresh => self.open_zone_npc_dialogue(),
                                        KeyCode::KeyE if fresh => {
                                            self.selected_bp_idx = 0;
                                            self.ui_state.toggle_overlay(WorldOverlay::Inventory);
                                            self.audio.play_sfx(&self.vfs, SfxKind::UiClick);
                                        }
                                        KeyCode::KeyR if fresh => {
                                            self.camp_row = 1;
                                            self.ui_state.toggle_overlay(WorldOverlay::Camp);
                                            self.audio.play_sfx(&self.vfs, SfxKind::MenuSwoosh);
                                        }
                                        KeyCode::KeyU if fresh => {
                                            self.search_mode = !self.search_mode;
                                            self.audio.play_sfx(&self.vfs, SfxKind::UiClick);
                                            self.show_toast(if self.search_mode {
                                                "Search Mode: ON — walking carefully to spot hidden Secret Stashes!"
                                            } else {
                                                "Search Mode: OFF — normal movement pace restored."
                                            });
                                        }
                                        KeyCode::KeyC if fresh => self.enter_party_creation(),
                                        KeyCode::KeyP if fresh => {
                                            self.ui_state.toggle_overlay(WorldOverlay::Party);
                                        }
                                        KeyCode::KeyI if fresh => {
                                            self.ui_state.toggle_overlay(WorldOverlay::Items);
                                        }
                                        KeyCode::KeyB if fresh => {
                                            self.ui_state.toggle_overlay(WorldOverlay::Spells);
                                        }
                                        KeyCode::KeyO if fresh => {
                                            self.ui_state.toggle_overlay(WorldOverlay::Monsters);
                                        }
                                        KeyCode::KeyH if fresh => {
                                            self.ui_state.toggle_overlay(WorldOverlay::Help);
                                        }
                                        KeyCode::KeyU if fresh => {
                                            self.ui_state.show_hud = !self.ui_state.show_hud;
                                        }
                                        KeyCode::KeyG if fresh => {
                                            self.walk_mode = !self.walk_mode;
                                            self.camera.velocity_y = 0.0;
                                            self.update_window_title();
                                        }
                                        KeyCode::KeyN if fresh => {
                                            self.cycle_landmark();
                                        }
                                        KeyCode::Space
                                            if fresh
                                                && self.walk_mode
                                                && self.camera.grounded
                                                && self.ui_state.overlay == WorldOverlay::None =>
                                        {
                                            self.camera.velocity_y = JUMP_VELOCITY;
                                            self.camera.grounded = false;
                                        }
                                        KeyCode::BracketRight if fresh => {
                                            let next =
                                                (self.current_level_idx + 1) % self.level_keys.len();
                                            self.load_level_by_idx(next);
                                        }
                                        KeyCode::BracketLeft if fresh => {
                                            let len = self.level_keys.len();
                                            let prev = (self.current_level_idx + len - 1) % len;
                                            self.load_level_by_idx(prev);
                                        }
                                        _ => {}
                                    }
                                }
                            }
                        }
                        ElementState::Released => {
                            self.keys_down.remove(&code);
                        }
                    }
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                if self.screen == AppScreen::MainMenu {
                    if let Some(gpu) = &self.gpu {
                        let virt = Ui2dRenderer::window_to_virtual(
                            position.x as f32,
                            position.y as f32,
                            gpu.config.width as f32,
                            gpu.config.height as f32,
                        );
                        self.hovered_btn = virt.and_then(|(vx, vy)| {
                            if vx < MENU_BTN_X || vx > MENU_BTN_X + MENU_BTN_W {
                                return None;
                            }
                            for i in 0..6 {
                                let y0 = MENU_BTN_Y0 + (i as f32) * MENU_BTN_STEP_Y;
                                if vy >= y0 && vy <= y0 + MENU_BTN_STEP_Y {
                                    return Some(i);
                                }
                            }
                            None
                        });
                    }
                } else if self.screen == AppScreen::World3d {
                    if self.mouse_dragging && self.ui_state.overlay == WorldOverlay::None {
                        if let Some((lx, ly)) = self.last_mouse {
                            let sens = 0.004 * self.settings.mouse_sensitivity;
                            let dx = (position.x - lx) as f32;
                            let dy = (position.y - ly) as f32;
                            let y_sign = if self.settings.invert_y { 1.0 } else { -1.0 };
                            self.camera.yaw += dx * sens;
                            self.camera.pitch =
                                (self.camera.pitch + dy * sens * y_sign).clamp(-1.45, 1.45);
                        }
                    } else if self.ui_state.overlay == WorldOverlay::None
                        && self.ui_state.show_hud
                        && self.settings.show_action_bar
                    {
                        self.hovered_dock_btn = self.gpu.as_ref().and_then(|gpu| {
                            Ui2dRenderer::window_to_virtual(
                                position.x as f32,
                                position.y as f32,
                                gpu.config.width as f32,
                                gpu.config.height as f32,
                            )
                            .and_then(|(vx, vy)| hit_test_action_dock(vx, vy))
                        });
                    } else {
                        self.hovered_dock_btn = None;
                    }
                }
                self.last_mouse = Some((position.x, position.y));
            }
            WindowEvent::MouseInput { state, button, .. } => {
                if self.screen == AppScreen::MainMenu && button == MouseButton::Left {
                    if self.settings_open_on_main_menu {
                        if state == ElementState::Pressed {
                            let virt = self.gpu.as_ref().zip(self.last_mouse).and_then(
                                |(gpu, (mx, my))| {
                                    Ui2dRenderer::window_to_virtual(
                                        mx as f32,
                                        my as f32,
                                        gpu.config.width as f32,
                                        gpu.config.height as f32,
                                    )
                                },
                            );
                            if let Some((vx, vy)) = virt {
                                if let Some(hit) = hit_test_settings(vx, vy, true) {
                                    match hit {
                                        SettingsClick::Adjust { row, delta } => {
                                            self.settings_row = row;
                                            self.settings.adjust_row(row, delta);
                                            self.apply_settings();
                                            self.audio.play_sfx(&self.vfs, SfxKind::UiClick);
                                        }
                                        SettingsClick::ResetDefaults => {
                                            self.settings = UserSettings::default();
                                            self.apply_settings();
                                            self.audio.play_sfx(&self.vfs, SfxKind::UiClick);
                                        }
                                        SettingsClick::Close => {
                                            self.settings_open_on_main_menu = false;
                                            self.apply_settings();
                                            self.audio.play_sfx(&self.vfs, SfxKind::MenuSwoosh);
                                        }
                                    }
                                }
                            }
                        }
                        return;
                    }
                    match state {
                        ElementState::Pressed => {
                            self.pressed_btn = self.hovered_btn;
                        }
                        ElementState::Released => {
                            if let Some(btn) = self.pressed_btn.take() {
                                if self.hovered_btn == Some(btn) {
                                    self.activate_menu_button(btn, event_loop);
                                }
                            }
                        }
                    }
                } else if self.screen == AppScreen::PartyCreation
                    && (button == MouseButton::Left || button == MouseButton::Right)
                    && state == ElementState::Pressed
                {
                    let virt = self
                        .gpu
                        .as_ref()
                        .zip(self.last_mouse)
                        .and_then(|(gpu, (mx, my))| {
                            Ui2dRenderer::window_to_virtual(
                                mx as f32,
                                my as f32,
                                gpu.config.width as f32,
                                gpu.config.height as f32,
                            )
                        });
                    if let Some((vx, vy)) = virt {
                        // Left roster cards (1..6)
                        if (18.0..=194.0).contains(&vx) && vy >= 72.0 && vy <= 420.0 {
                            let slot = ((vy - 72.0) / 58.0) as usize;
                            if slot < self.party.members.len() {
                                self.ui_state.selected_slot = slot;
                                self.audio.play_sfx(&self.vfs, SfxKind::UiClick);
                            }
                        } else if (220.0..=334.0).contains(&vx) && (58.0..=220.0).contains(&vy) {
                            // Portrait frame click cycles portrait
                            if let Some(hero) =
                                self.party.members.get_mut(self.ui_state.selected_slot)
                            {
                                hero.portrait_variant = hero.portrait_variant.wrapping_add(1);
                                self.audio.play_sfx(&self.vfs, SfxKind::UiClick);
                            }
                        } else if (346.0..=616.0).contains(&vx) && (80.0..=142.0).contains(&vy) {
                            // Race / Gender / Profession rows
                            let row = ((vy - 80.0) / 18.0) as usize;
                            if let Some(hero) =
                                self.party.members.get_mut(self.ui_state.selected_slot)
                            {
                                match row {
                                    0 => {
                                        let r = if button == MouseButton::Right {
                                            hero.race.prev()
                                        } else {
                                            hero.race.next()
                                        };
                                        hero.set_race_and_gender(r, hero.gender);
                                        self.audio.play_sfx(&self.vfs, SfxKind::UiClick);
                                    }
                                    1 => {
                                        let g = hero.gender.toggle();
                                        hero.set_race_and_gender(hero.race, g);
                                        self.audio.play_sfx(&self.vfs, SfxKind::UiClick);
                                    }
                                    2 => {
                                        let p = if button == MouseButton::Right {
                                            hero.profession.prev()
                                        } else {
                                            hero.profession.next()
                                        };
                                        hero.set_profession(p);
                                        self.audio.play_sfx(&self.vfs, SfxKind::UiClick);
                                    }
                                    _ => {}
                                }
                            }
                        } else if (224.0..=456.0).contains(&vx) && (254.0..=406.0).contains(&vy) {
                            // Attribute rows: left-click +1, right-click -1
                            let row = ((vy - 254.0) / 21.0) as usize;
                            if row < AttributeKind::ALL.len() {
                                self.ui_state.selected_attr = row;
                                let delta = if button == MouseButton::Right { -1 } else { 1 };
                                if let Some(hero) =
                                    self.party.members.get_mut(self.ui_state.selected_slot)
                                {
                                    hero.adjust_attribute(AttributeKind::ALL[row], delta);
                                }
                            }
                        }
                    }
                } else if self.screen == AppScreen::World3d
                    && (button == MouseButton::Right || button == MouseButton::Left)
                {
                    let mut handled_ui = false;
                    if button == MouseButton::Left && state == ElementState::Pressed {
                        let virt = self
                            .gpu
                            .as_ref()
                            .zip(self.last_mouse)
                            .and_then(|(gpu, (mx, my))| {
                                Ui2dRenderer::window_to_virtual(
                                    mx as f32,
                                    my as f32,
                                    gpu.config.width as f32,
                                    gpu.config.height as f32,
                                )
                            });
                        if let Some((vx, vy)) = virt {
                            // 1. Clicking right-edge 6-hero Party Sidebar selects hero
                            if self.ui_state.show_hud && vx >= 536.0 && vy >= 6.0 && vy <= 474.0 {
                                let slot = ((vy - 6.0) / 78.0) as usize;
                                if slot < self.party.members.len() {
                                    self.ui_state.selected_slot = slot;
                                    if let Some(c) = &mut self.combat {
                                        c.active_hero = slot;
                                    }
                                    self.audio.play_sfx(&self.vfs, SfxKind::UiClick);
                                    handled_ui = true;
                                }
                            } else {
                                // 2. Interactive modal row clicks
                                match self.ui_state.overlay {
                                    WorldOverlay::Inventory => {
                                        if (32.0..=512.0).contains(&vx)
                                            && (230.0..=442.0).contains(&vy)
                                        {
                                            let row = ((vy - 230.0) / 21.0) as usize;
                                            let page = 10usize;
                                            let scroll =
                                                self.selected_bp_idx.saturating_sub(page - 1);
                                            let idx = scroll + row;
                                            if idx < self.party.backpack.len() {
                                                self.selected_bp_idx = idx;
                                                if let Some(msg) = self
                                                    .party
                                                    .use_or_equip_backpack_item(
                                                        self.ui_state.selected_slot,
                                                        idx,
                                                    )
                                                {
                                                    if !self.party.backpack.is_empty() {
                                                        self.selected_bp_idx = self
                                                            .selected_bp_idx
                                                            .min(self.party.backpack.len() - 1);
                                                    } else {
                                                        self.selected_bp_idx = 0;
                                                    }
                                                    self.audio
                                                        .play_sfx(&self.vfs, SfxKind::UiClick);
                                                    self.show_toast(msg);
                                                }
                                            }
                                            handled_ui = true;
                                        }
                                    }
                                    WorldOverlay::Formation => {
                                        let clicked_zone = if (188.0..=356.0).contains(&vx)
                                            && (88.0..=160.0).contains(&vy)
                                        {
                                            Some(FormationZone::Front)
                                        } else if (26.0..=182.0).contains(&vx)
                                            && (168.0..=244.0).contains(&vy)
                                        {
                                            Some(FormationZone::Left)
                                        } else if (188.0..=356.0).contains(&vx)
                                            && (168.0..=244.0).contains(&vy)
                                        {
                                            Some(FormationZone::Center)
                                        } else if (362.0..=518.0).contains(&vx)
                                            && (168.0..=244.0).contains(&vy)
                                        {
                                            Some(FormationZone::Right)
                                        } else if (188.0..=356.0).contains(&vx)
                                            && (252.0..=324.0).contains(&vy)
                                        {
                                            Some(FormationZone::Rear)
                                        } else {
                                            None
                                        };
                                        if let Some(z) = clicked_zone {
                                            if let Some(h) = self
                                                .party
                                                .members
                                                .get_mut(self.ui_state.selected_slot)
                                            {
                                                h.formation = z;
                                                let msg =
                                                    format!("{} moved to {} zone!", h.name, z.label());
                                                self.audio.play_sfx(&self.vfs, SfxKind::UiClick);
                                                self.show_toast(msg);
                                            }
                                            handled_ui = true;
                                        }
                                    }
                                    WorldOverlay::Shop => {
                                        if (28.0..=516.0).contains(&vx)
                                            && (108.0..=406.0).contains(&vy)
                                        {
                                            let row = ((vy - 108.0) / 21.0) as usize;
                                            let idx = self.shop_state.scroll + row;
                                            if idx < self.shop_list_len() {
                                                self.shop_state.selected_row = idx;
                                                self.execute_shop_trade();
                                            }
                                            handled_ui = true;
                                        }
                                    }
                                    WorldOverlay::Dialogue => {
                                        if (32.0..=512.0).contains(&vx)
                                            && (256.0..=444.0).contains(&vy)
                                        {
                                            let row = ((vy - 256.0) / 18.5) as usize;
                                            if let Some(d) = &mut self.dialogue {
                                                let idx = d.topic_scroll + row;
                                                if idx < d.script.topics.len() {
                                                    d.selected_topic = idx;
                                                    d.ask_selected_topic();
                                                    let tkey = format!("{}:{idx}", d.script.npc_key);
                                                    let fac = Faction::for_npc_key(&d.script.npc_key);
                                                    if self.asked_topics.insert(tkey) {
                                                        let (sc, st) = self.factions.adjust(fac, 5);
                                                        self.audio.play_sfx(&self.vfs, SfxKind::JournalEntry);
                                                        self.show_toast(format!(
                                                            "{} standing improved: {:+} ({})!",
                                                            fac.name(),
                                                            sc,
                                                            st.label()
                                                        ));
                                                    } else {
                                                        self.audio.play_sfx(&self.vfs, SfxKind::UiClick);
                                                    }
                                                }
                                            }
                                            handled_ui = true;
                                        }
                                    }
                                    WorldOverlay::Skills => {
                                        if (28.0..=244.0).contains(&vx)
                                            && (156.0..=342.0).contains(&vy)
                                        {
                                            let row = ((vy - 156.0) / 26.0) as usize;
                                            if row < AttributeKind::ALL.len() {
                                                self.skills_row = row;
                                                if let Some(h) = self
                                                    .party
                                                    .members
                                                    .get_mut(self.ui_state.selected_slot)
                                                {
                                                    if h.adjust_attribute(AttributeKind::ALL[row], 1)
                                                    {
                                                        self.audio
                                                            .play_sfx(&self.vfs, SfxKind::UiClick);
                                                    }
                                                }
                                            }
                                            handled_ui = true;
                                        } else if (260.0..=516.0).contains(&vx)
                                            && (156.0..=368.0).contains(&vy)
                                        {
                                            let row = ((vy - 156.0) / 26.0) as usize;
                                            if row < SkillKind::ALL.len() {
                                                self.skills_row = 7 + row;
                                                if let Some(h) = self
                                                    .party
                                                    .members
                                                    .get_mut(self.ui_state.selected_slot)
                                                {
                                                    if h.spend_skill_point(SkillKind::ALL[row]) {
                                                        self.audio
                                                            .play_sfx(&self.vfs, SfxKind::UiClick);
                                                    }
                                                }
                                            }
                                            handled_ui = true;
                                        } else if (24.0..=520.0).contains(&vx)
                                            && (428.0..=454.0).contains(&vy)
                                        {
                                            if let Some(h) = self
                                                .party
                                                .members
                                                .get_mut(self.ui_state.selected_slot)
                                            {
                                                if let Some(&next_p) = h.eligible_class_switches().first() {
                                                    match h.switch_profession(next_p) {
                                                        Ok(msg) => {
                                                            self.audio.play_sfx(&self.vfs, SfxKind::LevelUp);
                                                            self.show_toast(msg);
                                                        }
                                                        Err(err) => {
                                                            self.audio.play_sfx(&self.vfs, SfxKind::ErrorBeep);
                                                            self.show_toast(err);
                                                        }
                                                    }
                                                }
                                            }
                                            handled_ui = true;
                                        }
                                    }
                                    WorldOverlay::Lockpick => {
                                        // Clicking directly on a brass tumbler pin picks it!
                                        if (80.0..=464.0).contains(&vx)
                                            && (164.0..=288.0).contains(&vy)
                                        {
                                            let mut alarm = false;
                                            if let Some((_, lock)) = &mut self.lockpick {
                                                let n = lock.pins_set.len().max(1);
                                                let spacing = 360.0 / (n as f32);
                                                let pin = ((vx - 92.0) / spacing)
                                                    .floor()
                                                    .clamp(0.0, (n - 1) as f32)
                                                    as usize;
                                                let ok = lock.pick_pin(pin, &mut self.party);
                                                alarm = lock.alarm_triggered;
                                                if lock.outcome == LockpickOutcome::Unlocked {
                                                    self.audio
                                                        .play_sfx(&self.vfs, SfxKind::LockSuccess);
                                                } else if ok {
                                                    self.audio
                                                        .play_sfx(&self.vfs, SfxKind::LockPin);
                                                } else {
                                                    self.audio
                                                        .play_sfx(&self.vfs, SfxKind::LockFail);
                                                }
                                            }
                                            if alarm {
                                                self.lockpick = None;
                                                self.ui_state.overlay = WorldOverlay::None;
                                                self.show_toast("ALARM TRAP! Nearby foes rush into ambush!");
                                                self.start_nearest_combat();
                                            }
                                            handled_ui = true;
                                        } else if (354.0..=380.0).contains(&vy) {
                                            let unlocked = self
                                                .lockpick
                                                .as_ref()
                                                .map(|(_, l)| l.outcome == LockpickOutcome::Unlocked)
                                                .unwrap_or(false);
                                            if unlocked && (136.0..=408.0).contains(&vx) {
                                                self.finish_lockpick_overlay();
                                                handled_ui = true;
                                            } else if (72.0..=168.0).contains(&vx) {
                                                if let Some((_, lock)) = &mut self.lockpick {
                                                    let ok = lock.inspect_trap(&self.party);
                                                    self.audio.play_sfx(
                                                        &self.vfs,
                                                        if ok { SfxKind::JournalEntry } else { SfxKind::UiClick },
                                                    );
                                                }
                                                handled_ui = true;
                                            } else if (174.0..=270.0).contains(&vx) {
                                                let mut alarm = false;
                                                if let Some((_, lock)) = &mut self.lockpick {
                                                    let ok = lock.disarm_trap(&mut self.party);
                                                    alarm = lock.alarm_triggered;
                                                    self.audio.play_sfx(
                                                        &self.vfs,
                                                        if ok { SfxKind::LockPin } else { SfxKind::WeaponHit },
                                                    );
                                                }
                                                if alarm {
                                                    self.lockpick = None;
                                                    self.ui_state.overlay = WorldOverlay::None;
                                                    self.show_toast("ALARM TRAP! Nearby foes rush into ambush!");
                                                    self.start_nearest_combat();
                                                }
                                                handled_ui = true;
                                            } else if (276.0..=372.0).contains(&vx) {
                                                let mut alarm = false;
                                                if let Some((_, lock)) = &mut self.lockpick {
                                                    let ok = lock.force_lock(&mut self.party);
                                                    alarm = lock.alarm_triggered;
                                                    self.audio.play_sfx(
                                                        &self.vfs,
                                                        if ok { SfxKind::ForceSuccess } else { SfxKind::ForceFail },
                                                    );
                                                }
                                                if alarm {
                                                    self.lockpick = None;
                                                    self.ui_state.overlay = WorldOverlay::None;
                                                    self.show_toast("ALARM TRAP! Nearby foes rush into ambush!");
                                                    self.start_nearest_combat();
                                                }
                                                handled_ui = true;
                                            } else if (378.0..=472.0).contains(&vx) {
                                                self.lockpick = None;
                                                self.ui_state.overlay = WorldOverlay::None;
                                                self.audio.play_sfx(&self.vfs, SfxKind::MenuSwoosh);
                                                handled_ui = true;
                                            }
                                        }
                                    }
                                    WorldOverlay::Camp => {
                                        if let Some(choice) = hit_test_camp_modal(vx, vy) {
                                            match choice {
                                                Some(dur) => self.perform_camp_rest(dur),
                                                None => {
                                                    self.ui_state.overlay = WorldOverlay::None;
                                                    self.audio.play_sfx(&self.vfs, SfxKind::MenuSwoosh);
                                                }
                                            }
                                            handled_ui = true;
                                        }
                                    }
                                    WorldOverlay::Combat => {
                                        let is_victory = matches!(
                                            self.combat.as_ref().map(|c| c.outcome),
                                            Some(CombatOutcome::Victory { .. })
                                        );
                                        if is_victory
                                            && (140.0..=392.0).contains(&vx)
                                            && (226.0..=248.0).contains(&vy)
                                        {
                                            self.finish_combat_overlay();
                                            handled_ui = true;
                                        } else if is_victory
                                            && (56.0..=476.0).contains(&vx)
                                            && (140.0..=220.0).contains(&vy)
                                        {
                                            let row = ((vy - 140.0) / 20.0) as usize;
                                            if let Some(c) = &mut self.combat {
                                                if let Some(name) = c.take_loot_item(row, &mut self.party) {
                                                    self.audio.play_sfx(&self.vfs, SfxKind::ChestOpen);
                                                    self.show_toast(format!("Claimed {name} into backpack!"));
                                                }
                                            }
                                            handled_ui = true;
                                        } else if (12.0..=522.0).contains(&vx)
                                            && (47.0..=76.0).contains(&vy)
                                        {
                                            // Top 3 Enemy Target Cards
                                            let card = ((vx - 12.0) / 170.0) as usize;
                                            if let Some(c) = &mut self.combat {
                                                if card < c.enemies.len() && c.enemies[card].is_alive() {
                                                    c.selected_target = card;
                                                    self.audio.play_sfx(&self.vfs, SfxKind::UiClick);
                                                }
                                            }
                                            handled_ui = true;
                                        } else if (12.0..=342.0).contains(&vx)
                                            && (284.0..=434.0).contains(&vy)
                                        {
                                            // Left 6 Hero Order Rows
                                            let row = ((vy - 284.0) / 24.5) as usize;
                                            if let Some(c) = &mut self.combat {
                                                if row < self.party.members.len() {
                                                    c.active_hero = row;
                                                    self.ui_state.selected_slot = row;
                                                    self.audio.play_sfx(&self.vfs, SfxKind::UiClick);
                                                }
                                            }
                                            handled_ui = true;
                                        } else if (12.0..=342.0).contains(&vx)
                                            && (442.0..=466.0).contains(&vy)
                                        {
                                            // Bottom 7 Clickable Action Buttons (`A:Atk S:Spl D:Hel F:Spc V:Def Q:Pot ENT:GO`)
                                            if vx < 57.0 {
                                                if let Some(c) = &mut self.combat {
                                                    let t = c.selected_target;
                                                    c.set_hero_action(&self.party, PlannedAction::Attack { target: t });
                                                    self.audio.play_sfx(&self.vfs, SfxKind::UiClick);
                                                }
                                            } else if vx < 104.0 {
                                                if let Some(c) = &mut self.combat {
                                                    if let Some(h) = self.party.members.get(c.active_hero) {
                                                        if h.max_sp > 0 {
                                                            let cur = match c.planned.get(c.active_hero) {
                                                                Some(PlannedAction::CastSpell { spell, .. }) if spell.is_offensive() => Some(*spell),
                                                                _ => None,
                                                            };
                                                            let next_sp = match cur {
                                                                Some(s) => CombatSpell::next_offensive(Some(s)),
                                                                None => CombatSpell::default_offensive_for(h.profession.spell_school()).unwrap_or(CombatSpell::EnergyBlast),
                                                            };
                                                            let t = c.selected_target;
                                                            let pl = c.power_level;
                                                            c.set_hero_spell_stay(PlannedAction::CastSpell { spell: next_sp, power: pl, target: t });
                                                            self.audio.play_sfx(&self.vfs, SfxKind::UiClick);
                                                        }
                                                    }
                                                }
                                            } else if vx < 151.0 {
                                                if let Some(c) = &mut self.combat {
                                                    if let Some(h) = self.party.members.get(c.active_hero) {
                                                        if h.max_sp > 0 {
                                                            let cur = match c.planned.get(c.active_hero) {
                                                                Some(PlannedAction::CastSpell { spell, .. }) if !spell.is_offensive() => Some(*spell),
                                                                _ => None,
                                                            };
                                                            let next_sp = match cur {
                                                                Some(s) => CombatSpell::next_support(Some(s)),
                                                                None => CombatSpell::default_support_for(h.profession.spell_school()).unwrap_or(CombatSpell::HealWounds),
                                                            };
                                                            let pl = c.power_level;
                                                            c.set_hero_spell_stay(PlannedAction::CastSpell { spell: next_sp, power: pl, target: 0 });
                                                            self.audio.play_sfx(&self.vfs, SfxKind::UiClick);
                                                        }
                                                    }
                                                }
                                            } else if vx < 199.0 {
                                                if let Some(c) = &mut self.combat {
                                                    let t = c.selected_target;
                                                    c.set_hero_action(&self.party, PlannedAction::UseSpecial { target: t });
                                                    self.audio.play_sfx(&self.vfs, SfxKind::UiClick);
                                                }
                                            } else if vx < 245.0 {
                                                if let Some(c) = &mut self.combat {
                                                    c.set_hero_action(&self.party, PlannedAction::Defend);
                                                    self.audio.play_sfx(&self.vfs, SfxKind::UiClick);
                                                }
                                            } else if vx < 291.0 {
                                                if let Some(c) = &mut self.combat {
                                                    c.set_hero_action(&self.party, PlannedAction::UsePotion);
                                                    self.audio.play_sfx(&self.vfs, SfxKind::UiClick);
                                                }
                                            } else {
                                                self.execute_combat_round();
                                            }
                                            handled_ui = true;
                                        } else if (350.0..=516.0).contains(&vx)
                                            && (285.0..=353.0).contains(&vy)
                                        {
                                            // Interactive 5-Zone Formation Mini-Wheel right inside Combat!
                                            let clicked_z = if (404.0..=462.0).contains(&vx) && (285.0..=306.0).contains(&vy) {
                                                Some(FormationZone::Front)
                                            } else if (350.0..=402.0).contains(&vx) && (308.0..=329.0).contains(&vy) {
                                                Some(FormationZone::Left)
                                            } else if (404.0..=462.0).contains(&vx) && (308.0..=329.0).contains(&vy) {
                                                Some(FormationZone::Center)
                                            } else if (464.0..=516.0).contains(&vx) && (308.0..=329.0).contains(&vy) {
                                                Some(FormationZone::Right)
                                            } else if (404.0..=462.0).contains(&vx) && (331.0..=352.0).contains(&vy) {
                                                Some(FormationZone::Rear)
                                            } else {
                                                None
                                            };
                                            if let Some(z) = clicked_z {
                                                let active_h = self.combat.as_ref().map(|c| c.active_hero).unwrap_or(0);
                                                if let Some(h) = self.party.members.get_mut(active_h) {
                                                    h.formation = z;
                                                    let msg = format!("{} shifted to {} zone!", h.name, z.label());
                                                    self.audio.play_sfx(&self.vfs, SfxKind::UiClick);
                                                    self.show_toast(msg);
                                                }
                                            }
                                            handled_ui = true;
                                        }
                                    }
                                    WorldOverlay::Spells => {
                                        if (28.0..=516.0).contains(&vx)
                                            && (66.0..=174.0).contains(&vy)
                                        {
                                            let col_i = ((vx - 28.0) / 163.0) as usize;
                                            let row_i = ((vy - 66.0) / 36.0) as usize;
                                            let idx = row_i * 3 + col_i.min(2);
                                            if let Some(&sp) = UtilitySpell::ALL.get(idx) {
                                                self.cast_spell_from_book(sp);
                                            }
                                            handled_ui = true;
                                        }
                                    }
                                    WorldOverlay::Alchemy => {
                                        // Clickable 3 Workshop Tab Pills (`y = 60..80`)
                                        if (60.0..=80.0).contains(&vy) && (24.0..=516.0).contains(&vx) {
                                            let ti = ((vx - 24.0) / 166.0) as usize;
                                            if ti < 3 {
                                                self.workshop_tab = ti;
                                                self.selected_alchemy_idx = 0;
                                                self.audio.play_sfx(&self.vfs, SfxKind::UiClick);
                                            }
                                            handled_ui = true;
                                        } else if self.workshop_tab == 0
                                            && (28.0..=516.0).contains(&vx)
                                            && (86.0..=274.0).contains(&vy)
                                        {
                                            let row = ((vy - 86.0) / 31.0) as usize;
                                            if row < AlchemyRecipe::ALL.len() {
                                                self.selected_alchemy_idx = row;
                                                match mix_alchemy_recipe(&mut self.party, AlchemyRecipe::ALL[row]) {
                                                    Ok(msg) => {
                                                        self.audio.play_sfx(&self.vfs, SfxKind::AlchemyBrew);
                                                        self.show_toast(msg);
                                                    }
                                                    Err(err) => {
                                                        self.audio.play_sfx(&self.vfs, SfxKind::ErrorBeep);
                                                        self.show_toast(err);
                                                    }
                                                }
                                            }
                                            handled_ui = true;
                                        } else if self.workshop_tab == 1 && (28.0..=516.0).contains(&vx) {
                                            if (106.0..=258.0).contains(&vy) {
                                                let row = ((vy - 106.0) / 30.0) as usize;
                                                if row < GadgetBlueprint::ALL.len() {
                                                    self.selected_alchemy_idx = row;
                                                    match assemble_gadget(&mut self.party, GadgetBlueprint::ALL[row]) {
                                                        Ok(msg) => {
                                                            self.audio.play_sfx(&self.vfs, SfxKind::AlchemyBrew);
                                                            self.show_toast(msg);
                                                        }
                                                        Err(err) => {
                                                            self.audio.play_sfx(&self.vfs, SfxKind::ErrorBeep);
                                                            self.show_toast(err);
                                                        }
                                                    }
                                                }
                                                handled_ui = true;
                                            } else if (300.0..=418.0).contains(&vy) {
                                                let ci = ((vy - 300.0) / 38.0) as usize;
                                                if ci < WeaponCoat::ALL.len() {
                                                    self.selected_alchemy_idx = GadgetBlueprint::ALL.len() + ci;
                                                    match coat_equipped_weapon(&mut self.party, self.ui_state.selected_slot, WeaponCoat::ALL[ci]) {
                                                        Ok(msg) => {
                                                            self.audio.play_sfx(&self.vfs, SfxKind::AlchemyBrew);
                                                            self.show_toast(msg);
                                                        }
                                                        Err(err) => {
                                                            self.audio.play_sfx(&self.vfs, SfxKind::ErrorBeep);
                                                            self.show_toast(err);
                                                        }
                                                    }
                                                }
                                                handled_ui = true;
                                            }
                                        } else if self.workshop_tab == 2 && (28.0..=516.0).contains(&vx) {
                                            if (108.0..=256.0).contains(&vy) {
                                                let row = ((vy - 108.0) / 21.0) as usize;
                                                if let Some(msg) = self.party.withdraw_from_stash(row) {
                                                    self.audio.play_sfx(&self.vfs, SfxKind::UiClick);
                                                    self.show_toast(msg);
                                                }
                                                handled_ui = true;
                                            } else if (300.0..=448.0).contains(&vy) {
                                                let row = ((vy - 300.0) / 21.0) as usize;
                                                if let Some(msg) = self.party.deposit_to_stash(row) {
                                                    self.audio.play_sfx(&self.vfs, SfxKind::UiClick);
                                                    self.show_toast(msg);
                                                }
                                                handled_ui = true;
                                            }
                                        }
                                    }
                                    WorldOverlay::SaveManager => {
                                        if (26.0..=518.0).contains(&vx)
                                            && (92.0..=428.0).contains(&vy)
                                        {
                                            let row = ((vy - 92.0) / 42.0) as usize;
                                            if row < self.save_slots.len() {
                                                self.selected_save_slot = row;
                                                let slot_num = row + 1;
                                                if (396.0..=450.0).contains(&vx) {
                                                    let path = SaveSnapshot::slot_path(slot_num);
                                                    self.save_to_path(&path, &format!("Slot {slot_num}"));
                                                } else if (456.0..=512.0).contains(&vx) {
                                                    if self.save_slots[row].exists {
                                                        let path = SaveSnapshot::slot_path(slot_num);
                                                        self.load_from_path(&path, &format!("Slot {slot_num}"));
                                                    } else {
                                                        self.show_toast(format!("Slot {slot_num} is empty!"));
                                                    }
                                                } else {
                                                    self.audio.play_sfx(&self.vfs, SfxKind::UiClick);
                                                }
                                            }
                                            handled_ui = true;
                                        }
                                    }
                                    WorldOverlay::WorldMap => {
                                        if let Some(idx) = hit_test_world_map(vx, vy) {
                                            self.world_map_row = idx;
                                            let r = &DOMINUS_REGIONS[idx];
                                            let r_name = r.name;
                                            let query = r.level_query;
                                            self.ui_state.overlay = WorldOverlay::None;
                                            self.load_level_matching(query);
                                            self.audio.play_sfx(&self.vfs, SfxKind::UtilitySpell);
                                            self.show_toast(format!("Fast-traveled to {r_name}!"));
                                            handled_ui = true;
                                        }
                                    }
                                    WorldOverlay::PauseMenu => {
                                        if let Some(idx) = hit_test_pause_menu(vx, vy) {
                                            self.pause_row = idx;
                                            self.activate_pause_menu_item(idx, event_loop);
                                            handled_ui = true;
                                        }
                                    }
                                    WorldOverlay::Settings => {
                                        if let Some(hit) = hit_test_settings(vx, vy, false) {
                                            match hit {
                                                SettingsClick::Adjust { row, delta } => {
                                                    self.settings_row = row;
                                                    self.settings.adjust_row(row, delta);
                                                    self.apply_settings();
                                                    self.audio.play_sfx(&self.vfs, SfxKind::UiClick);
                                                }
                                                SettingsClick::ResetDefaults => {
                                                    self.settings = UserSettings::default();
                                                    self.apply_settings();
                                                    self.audio.play_sfx(&self.vfs, SfxKind::UiClick);
                                                    self.show_toast("Settings reset to defaults!");
                                                }
                                                SettingsClick::Close => {
                                                    self.apply_settings();
                                                    self.ui_state.overlay = WorldOverlay::PauseMenu;
                                                    self.audio.play_sfx(&self.vfs, SfxKind::MenuSwoosh);
                                                }
                                            }
                                            handled_ui = true;
                                        }
                                    }
                                    WorldOverlay::None => {
                                        if self.ui_state.show_hud && self.settings.show_action_bar {
                                            if let Some(idx) = hit_test_action_dock(vx, vy) {
                                                self.activate_action_dock_button(idx);
                                                handled_ui = true;
                                            }
                                        }
                                    }
                                    _ => {}
                                }
                            }
                        }
                    }
                    if !handled_ui {
                        self.mouse_dragging = state == ElementState::Pressed
                            && self.ui_state.overlay == WorldOverlay::None;
                    }
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                if self.screen == AppScreen::World3d {
                    let dy = match delta {
                        MouseScrollDelta::LineDelta(_, y) => y,
                        MouseScrollDelta::PixelDelta(p) => (p.y as f32) / 30.0,
                    };
                    let step: isize = if dy > 0.0 {
                        -2
                    } else if dy < 0.0 {
                        2
                    } else {
                        0
                    };
                    if step != 0 {
                        match self.ui_state.overlay {
                            WorldOverlay::Items
                            | WorldOverlay::Spells
                            | WorldOverlay::Monsters => {
                                let total = self.active_browser_total();
                                self.ui_state.scroll_list(step, total, BROWSER_PAGE_ROWS);
                            }
                            WorldOverlay::Shop => {
                                let total = self.shop_list_len();
                                self.shop_state.move_selection(step, total);
                            }
                            WorldOverlay::Dialogue => {
                                if let Some(d) = &mut self.dialogue {
                                    d.move_topic(step);
                                }
                            }
                            WorldOverlay::Inventory => {
                                if !self.party.backpack.is_empty() {
                                    let max_i = (self.party.backpack.len() - 1) as isize;
                                    self.selected_bp_idx =
                                        (self.selected_bp_idx as isize + step).clamp(0, max_i)
                                            as usize;
                                }
                            }
                            WorldOverlay::Automap => {
                                let dz = if dy > 0.0 { 0.25 } else { -0.25 };
                                self.automap_zoom = (self.automap_zoom + dz).clamp(1.0, 4.0);
                            }
                            _ => {}
                        }
                    }
                }
            }
            WindowEvent::RedrawRequested => {
                self.render_frame();
            }
            _ => {}
        }
    }
}

fn run_headless_check(vfs: &Wiz8Vfs) {
    println!(
        "VFS mounted: {} archives, {} indexed files",
        vfs.archive_count(),
        vfs.file_count()
    );
    let strings = StringTable::parse(&vfs.read("Data/Strings/StringData.DAT").unwrap()).unwrap();
    println!(
        "StringData.DAT: {} strings (sample[0] = {:?})",
        strings.strings.len(),
        strings.get(0)
    );
    let levels_db = LevelsDb::parse(&vfs.read("Data/Databases/LEVELS.DBS").unwrap()).unwrap();
    println!(
        "LEVELS.DBS: {} entries (sample[0] = {:?})",
        levels_db.entries.len(),
        levels_db.entries.first().map(|e| &e.display_name)
    );
    let items_db = ItemsDb::parse(&vfs.read("Data/Databases/ITEMS.DBS").unwrap()).unwrap();
    println!(
        "ITEMS.DBS: {} items (sample[0] = {:?}, {} gold)",
        items_db.items.len(),
        items_db.items.first().map(|i| &i.name),
        items_db.items.first().map(|i| i.price).unwrap_or(0)
    );
    let spells_db =
        SpellsDb::parse(&vfs.read("Data/Databases/SPELLTABLES.DBS").unwrap()).unwrap();
    println!(
        "SPELLTABLES.DBS: {} spells (version {})",
        spells_db.spells.len(),
        spells_db.version
    );
    let monsters_db =
        MonstersDb::parse(&vfs.read("Data/Databases/MONSTERS.DBS").unwrap()).unwrap();
    println!(
        "MONSTERS.DBS: {} monsters (sample[0] = {:?} -> {}.MLS)",
        monsters_db.monsters.len(),
        monsters_db.monsters.first().map(|m| &m.name),
        monsters_db
            .monsters
            .first()
            .map(|m| m.model_stem.as_str())
            .unwrap_or("")
    );
    let npc_bytes = vfs.read("Data/Databases/NPC.DBS").unwrap();
    let npcs_db = NpcDb::parse(&npc_bytes).unwrap();
    println!(
        "NPC.DBS: {} NPCs, {} merchants with shop stock ({}/{} bytes exact)",
        npcs_db.npcs.len(),
        npcs_db.merchants().len(),
        npcs_db.bytes_consumed,
        npc_bytes.len()
    );
    let facts_db = FactDb::parse(&vfs.read("Data/Databases/FACT.DBS").unwrap()).unwrap();
    println!(
        "FACT.DBS: {} facts (sample[0] = {:?})",
        facts_db.facts.len(),
        facts_db.facts.first().map(|f| &f.name)
    );
    let nsfs = vfs.list("Data/NPC SCRIPTS/", Some(".NSF"));
    let mut nsf_ok = 0usize;
    let mut total_topics = 0usize;
    for key in &nsfs {
        if let Ok(bytes) = vfs.read(key) {
            if let Ok(script) = NsfScript::parse(key, &bytes) {
                nsf_ok += 1;
                total_topics += script.topics.len();
            }
        }
    }
    println!(
        "NSF NPC Dialogue Scripts verified: {}/{} ({} extracted keyword topics)",
        nsf_ok,
        nsfs.len(),
        total_topics
    );
    let large_font = BitmapFont::parse(&vfs.read("Data/Fonts/LARGEFONT.STI").unwrap()).unwrap();
    let text_font =
        BitmapFont::parse(&vfs.read("Data/Fonts/WIZ_TEXT_FONT.STI").unwrap()).unwrap();
    println!(
        "Fonts verified: LARGEFONT.STI ({} glyphs, {}px), WIZ_TEXT_FONT.STI ({} glyphs, {}px)",
        large_font.glyphs.len(),
        large_font.line_height,
        text_font.glyphs.len(),
        text_font.line_height
    );
    let pvls = vfs.list("Levels/", Some(".PVL"));
    let mut total_tris = 0usize;
    let mut total_meshes = 0usize;
    let mut total_np = 0usize;
    let mut total_props = 0usize;
    let mut total_prop_meshes = 0usize;
    for key in &pvls {
        let lvl = PvlLevel::parse(&vfs.read(key).unwrap()).unwrap();
        total_tris += lvl.total_triangles();
        total_meshes += lvl.meshes.len();
        total_np += lvl.named_positions.len();
        total_props += lvl.props.len();
        total_prop_meshes += lvl.props.iter().filter(|p| p.embedded_mesh.is_some()).count();
    }
    println!(
        "PVL Levels verified: {}/{} ({} meshes, {} triangles, {} named positions, {} props / {} embedded 3D STMeshes)",
        pvls.len(),
        pvls.len(),
        total_meshes,
        total_tris,
        total_np,
        total_props,
        total_prop_meshes
    );
    let wpts = vfs.list("Levels/", Some(".WPT"));
    let mut total_wpt_nodes = 0usize;
    let mut total_wpt_edges = 0usize;
    for key in &wpts {
        let g = WptGraph::parse(&vfs.read(key).unwrap()).unwrap();
        total_wpt_nodes += g.nodes.len();
        total_wpt_edges += g.edges.len();
    }
    println!(
        "WPT Waypoints verified: {}/{} ({} floor nodes, {} corridor edges)",
        wpts.len(),
        wpts.len(),
        total_wpt_nodes,
        total_wpt_edges
    );
    let mons = vfs.list("Data/Monsters/", Some(".MON"));
    let mut mon_ok = 0usize;
    let mut mon_non_empty = 0usize;
    for key in &mons {
        let bytes = vfs.read(key).unwrap();
        if bytes.is_empty() {
            continue;
        }
        mon_non_empty += 1;
        if parse_mon(&bytes).is_ok() {
            mon_ok += 1;
        }
    }
    println!("MON 3D Models verified: {mon_ok}/{mon_non_empty}");
    println!(
        "SFX WAVs verified: GAINLEVEL={}, SWORD={}, CHEST={}",
        vfs.exists(SfxKind::LevelUp.vfs_path()),
        vfs.exists(SfxKind::SwordSwing.vfs_path()),
        vfs.exists(SfxKind::ChestOpen.vfs_path())
    );
}

fn main() {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();
    let cli = Cli::parse();
    let data_dir = cli
        .data_dir
        .or_else(|| std::env::var_os("WIZ8_DATA_DIR").map(PathBuf::from))
        .unwrap_or_else(|| PathBuf::from(r"E:\GOG Games\Wizardry 8"));

    let vfs = Wiz8Vfs::open(&data_dir).unwrap_or_else(|e| {
        eprintln!("Error opening Wizardry 8 data at {}: {e}", data_dir.display());
        eprintln!("Pass --data-dir <path> or set WIZ8_DATA_DIR to your Wizardry 8 installation.");
        std::process::exit(1);
    });

    if cli.list_levels {
        for (i, key) in vfs.list("Levels/", Some(".PVL")).iter().enumerate() {
            println!("{:2}. {}", i + 1, key);
        }
        return;
    }

    if cli.headless_check {
        run_headless_check(&vfs);
        return;
    }

    let event_loop = EventLoop::new().expect("create winit event loop");
    let mut app = Wiz8App::new(vfs, cli.level, cli.party_creation);
    event_loop.run_app(&mut app).expect("run event loop");
}
