mod rpg_ui;

use clap::Parser;
use glam::Vec3;
use rpg_ui::{
    build_party_creation_draws, build_world_overlay_draws, RpgDatabases, RpgUiAssets, RpgUiState,
    WorldOverlay, BROWSER_PAGE_ROWS,
};
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{ElementState, MouseButton, WindowEvent};
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::window::{Window, WindowId};
use wiz8_audio::{music_for_level, AudioEngine};
use wiz8_formats::fact_db::FactDb;
use wiz8_formats::font::BitmapFont;
use wiz8_formats::items_db::ItemsDb;
use wiz8_formats::levels_db::LevelsDb;
use wiz8_formats::mon::parse_mon;
use wiz8_formats::monsters_db::MonstersDb;
use wiz8_formats::npc_db::NpcDb;
use wiz8_formats::pvl::PvlLevel;
use wiz8_formats::spells_db::SpellsDb;
use wiz8_formats::sti::StiImage;
use wiz8_formats::strings::StringTable;
use wiz8_formats::wpt::WptGraph;
use wiz8_render::collision::{EYE_HEIGHT, GRAVITY, JUMP_VELOCITY, MAX_STEP_UP, PLAYER_RADIUS};
use wiz8_render::ui2d::{GpuSprite, Ui2dRenderer, UiDrawCall, VIRTUAL_HEIGHT, VIRTUAL_WIDTH};
use wiz8_render::world3d::{FlyCamera, GpuLevelScene, World3dRenderer};
use wiz8_rules::{AttributeKind, Party};
use wiz8_vfs::Wiz8Vfs;

#[derive(Parser, Debug)]
#[command(
    name = "wizardry8-redo",
    about = "WizRusty8 — Clean-room Rust engine for Wizardry 8 (Milestone 3: .DBS Databases, .STI Fonts, Party Creation & In-World HUD)"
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

    /// Verify all core assets, 34 PVL levels, 35 WPT waypoints, .MON models, and .DBS databases headlessly.
    #[arg(long)]
    headless_check: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AppScreen {
    MainMenu,
    PartyCreation,
    World3d,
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
    party: Party,
    ui_state: RpgUiState,
    level_keys: Vec<String>,
    current_level_idx: usize,
    current_landmark_idx: usize,
    initial_level: Option<String>,
    start_party_creation: bool,
    screen: AppScreen,
    walk_mode: bool,
    gpu: Option<GpuState>,
    camera: FlyCamera,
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
        let default_idx = level_keys
            .iter()
            .position(|k| k.contains("MONASTERY1"))
            .unwrap_or(0);
        let dbs = RpgDatabases::load(&vfs);
        let now = Instant::now();
        Self {
            vfs,
            audio: AudioEngine::new(),
            dbs,
            party: Party::default_starter(),
            ui_state: RpgUiState::default(),
            level_keys,
            current_level_idx: default_idx,
            current_landmark_idx: 0,
            initial_level,
            start_party_creation,
            screen: AppScreen::MainMenu,
            walk_mode: true,
            gpu: None,
            camera: FlyCamera::new([0.0, 400.0, 0.0]),
            keys_down: HashSet::new(),
            hovered_btn: Some(0),
            pressed_btn: None,
            mouse_dragging: false,
            last_mouse: None,
            start_time: now,
            last_frame: now,
        }
    }

    fn update_window_title(&self) {
        let Some(gpu) = &self.gpu else {
            return;
        };
        match self.screen {
            AppScreen::MainMenu => {
                gpu.window
                    .set_title("WizRusty8 — Main Menu — Click New Game (Party Creation) or press C / Enter");
            }
            AppScreen::PartyCreation => {
                gpu.window.set_title(
                    "WizRusty8 — Party Creation — 1-6 Hero | R Race | X Gender | F Class | T Portrait | Arrows +/- | Enter Start",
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
                        "WizRusty8 [{mode}] — {} [{}/{}] — {} ({} tris, {} MON) — P Party | I Items | B Spells | O Bestiary | H Help",
                        scene.name,
                        self.current_level_idx + 1,
                        self.level_keys.len(),
                        landmark_label,
                        scene.triangle_count,
                        scene.monsters.len(),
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
                    let scene =
                        gpu.world
                            .upload_level(&gpu.device, &gpu.queue, &self.vfs, &key, &pvl);
                    self.camera = FlyCamera::new(scene.spawn_pos);
                    gpu.scene = Some(scene);
                }
                self.screen = AppScreen::World3d;
                self.ui_state.overlay = WorldOverlay::None;
                self.update_window_title();
                self.audio.play_music_from_vfs(&self.vfs, music_for_level(&key));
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
            self.update_window_title();
        }
    }

    fn enter_main_menu(&mut self) {
        self.screen = AppScreen::MainMenu;
        self.mouse_dragging = false;
        self.update_window_title();
        self.audio
            .play_music_from_vfs(&self.vfs, "Data/Music/Main Menu Theme.mp3");
    }

    fn enter_party_creation(&mut self) {
        self.screen = AppScreen::PartyCreation;
        self.mouse_dragging = false;
        self.update_window_title();
    }

    fn activate_menu_button(&mut self, idx: usize, event_loop: &ActiveEventLoop) {
        match idx {
            0 => self.enter_party_creation(),
            1 => self.load_level_matching("ARNIKA2"),
            2 => self.load_level_matching("TRYNNIE1"),
            3 => {
                let muted = self.audio.toggle_mute();
                log::info!("Audio mute toggled: {muted}");
            }
            4 => self.load_level_matching("ASCENSION"),
            5 => event_loop.exit(),
            _ => {}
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
        if self.screen != AppScreen::World3d || self.ui_state.overlay != WorldOverlay::None {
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
                let desired_feet = feet + move_xz;
                let mut resolved = scene
                    .collider
                    .slide_horizontal(feet, desired_feet, PLAYER_RADIUS);

                self.camera.velocity_y -= GRAVITY * dt;
                resolved.y += self.camera.velocity_y * dt;

                if let Some(floor_y) =
                    scene
                        .collider
                        .ground_height_at(resolved.x, resolved.z, feet.y + MAX_STEP_UP)
                {
                    if resolved.y <= floor_y {
                        resolved.y = floor_y;
                        self.camera.velocity_y = 0.0;
                        self.camera.grounded = true;
                    } else {
                        self.camera.grounded = false;
                    }
                } else {
                    self.camera.grounded = false;
                }

                self.camera.position = Vec3::new(resolved.x, resolved.y + EYE_HEIGHT, resolved.z);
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
            if self.keys_down.contains(&KeyCode::KeyE) || self.keys_down.contains(&KeyCode::Space)
            {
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
                    176.0,
                    456.0,
                    1.0,
                    rpg_ui::COL_GOLD,
                    "WizRusty8 M3  |  New Game -> Party Creation  |  [C] Party Builder",
                );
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
                let mut level_name = String::from("World");
                if let Some(scene) = &mut gpu.scene {
                    level_name = scene.name.clone();
                    gpu.world.render(
                        &gpu.queue,
                        &mut encoder,
                        &view,
                        &self.camera,
                        scene,
                        anim_time,
                    );
                }
                let overlay_draws = build_world_overlay_draws(
                    &gpu.ui,
                    &gpu.rpg_ui,
                    &self.dbs,
                    &self.party,
                    &self.ui_state,
                    &level_name,
                    self.walk_mode,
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

        let ui = Ui2dRenderer::new(&device, &queue, format);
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
                                AppScreen::MainMenu => match code {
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
                                },
                                AppScreen::PartyCreation => {
                                    if let Some(slot) = slot_from_digit_key(code) {
                                        if slot < self.party.members.len() {
                                            self.ui_state.selected_slot = slot;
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
                                            }
                                        }
                                        KeyCode::KeyX if fresh => {
                                            if let Some(hero) =
                                                self.party.members.get_mut(self.ui_state.selected_slot)
                                            {
                                                let next_gender = hero.gender.toggle();
                                                hero.set_race_and_gender(hero.race, next_gender);
                                            }
                                        }
                                        KeyCode::KeyF if fresh => {
                                            if let Some(hero) =
                                                self.party.members.get_mut(self.ui_state.selected_slot)
                                            {
                                                let next_prof = hero.profession.next();
                                                hero.set_profession(next_prof);
                                            }
                                        }
                                        KeyCode::KeyT if fresh => {
                                            if let Some(hero) =
                                                self.party.members.get_mut(self.ui_state.selected_slot)
                                            {
                                                hero.portrait_variant =
                                                    hero.portrait_variant.wrapping_add(1);
                                            }
                                        }
                                        _ => {}
                                    }
                                }
                                AppScreen::World3d => {
                                    if let Some(slot) = slot_from_digit_key(code) {
                                        if slot < self.party.members.len() {
                                            self.ui_state.selected_slot = slot;
                                        }
                                        return;
                                    }
                                    // Modal scroll handling when a DB browser is open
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

                                    match code {
                                        KeyCode::Escape if fresh => {
                                            if self.ui_state.overlay != WorldOverlay::None {
                                                self.ui_state.overlay = WorldOverlay::None;
                                            } else {
                                                self.enter_main_menu();
                                            }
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
                } else if self.screen == AppScreen::World3d
                    && self.mouse_dragging
                    && self.ui_state.overlay == WorldOverlay::None
                {
                    if let Some((lx, ly)) = self.last_mouse {
                        let dx = (position.x - lx) as f32;
                        let dy = (position.y - ly) as f32;
                        self.camera.yaw += dx * 0.004;
                        self.camera.pitch = (self.camera.pitch - dy * 0.004).clamp(-1.45, 1.45);
                    }
                }
                self.last_mouse = Some((position.x, position.y));
            }
            WindowEvent::MouseInput { state, button, .. } => {
                if self.screen == AppScreen::MainMenu && button == MouseButton::Left {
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
                    && button == MouseButton::Left
                    && state == ElementState::Pressed
                {
                    if let (Some(gpu), Some((mx, my))) = (&self.gpu, self.last_mouse) {
                        if let Some((vx, vy)) = Ui2dRenderer::window_to_virtual(
                            mx as f32,
                            my as f32,
                            gpu.config.width as f32,
                            gpu.config.height as f32,
                        ) {
                            // Clicking a party roster card on the left selects that hero
                            if (18.0..=194.0).contains(&vx) && vy >= 72.0 {
                                let slot = ((vy - 72.0) / 58.0) as usize;
                                if slot < self.party.members.len() {
                                    self.ui_state.selected_slot = slot;
                                }
                            }
                        }
                    }
                } else if self.screen == AppScreen::World3d
                    && (button == MouseButton::Right || button == MouseButton::Left)
                {
                    self.mouse_dragging = state == ElementState::Pressed;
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
        "NPC.DBS: {} NPCs ({}/{} bytes exact)",
        npcs_db.npcs.len(),
        npcs_db.bytes_consumed,
        npc_bytes.len()
    );
    let facts_db = FactDb::parse(&vfs.read("Data/Databases/FACT.DBS").unwrap()).unwrap();
    println!(
        "FACT.DBS: {} facts (sample[0] = {:?})",
        facts_db.facts.len(),
        facts_db.facts.first().map(|f| &f.name)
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
    let bg = StiImage::parse(&vfs.read("Data/Options/INTRO_BG_MENU.STI").unwrap()).unwrap();
    println!(
        "INTRO_BG_MENU.STI: {}x{} ({} bpp, {} frame)",
        bg.width,
        bg.height,
        bg.bpp,
        bg.frames.len()
    );
    let pvls = vfs.list("Levels/", Some(".PVL"));
    let mut total_tris = 0usize;
    let mut total_meshes = 0usize;
    let mut total_np = 0usize;
    for key in &pvls {
        let lvl = PvlLevel::parse(&vfs.read(key).unwrap()).unwrap();
        total_tris += lvl.total_triangles();
        total_meshes += lvl.meshes.len();
        total_np += lvl.named_positions.len();
    }
    println!(
        "PVL Levels verified: {}/{} ({} meshes, {} triangles, {} named positions)",
        pvls.len(),
        pvls.len(),
        total_meshes,
        total_tris,
        total_np
    );
    let wpts = vfs.list("Levels/", Some(".WPT"));
    let mut total_wpt_nodes = 0usize;
    for key in &wpts {
        let g = WptGraph::parse(&vfs.read(key).unwrap()).unwrap();
        total_wpt_nodes += g.nodes.len();
    }
    println!(
        "WPT Waypoints verified: {}/{} ({} total floor nodes)",
        wpts.len(),
        wpts.len(),
        total_wpt_nodes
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
    let party = Party::default_starter();
    println!(
        "Default Party verified: {} heroes (all eligible: {})",
        party.members.len(),
        party.members.iter().all(|h| h.is_profession_valid())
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
