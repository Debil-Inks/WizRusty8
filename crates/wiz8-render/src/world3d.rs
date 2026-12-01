use crate::collision::{LevelCollider, EYE_HEIGHT};
use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Quat, Vec3};
use std::collections::HashMap;
use wgpu::util::DeviceExt;
use wiz8_formats::ifl::parse_ifl;
use wiz8_formats::mon::{parse_mon, MlsManifest, StMesh};
use wiz8_formats::pvl::{PvlLevel, PvlLight, PvlNamedPosition, PvlPropKind};
use wiz8_formats::wpt::WptGraph;
use wiz8_vfs::Wiz8Vfs;

#[repr(C)]
#[derive(Copy, Clone, Debug, Pod, Zeroable)]
struct WorldVertex {
    pos: [f32; 3],
    normal: [f32; 3],
    uv: [f32; 2],
    color: [f32; 4],
}

pub const MAX_DYNAMIC_LIGHTS: usize = 16;

#[repr(C)]
#[derive(Copy, Clone, Debug, Pod, Zeroable)]
struct CameraUniform {
    view_proj: [[f32; 4]; 4],
    camera_pos: [f32; 4],
    sun_dir: [f32; 4],
    fog_color: [f32; 4],
    fog_params: [f32; 4],
    light_pos_range: [[f32; 4]; MAX_DYNAMIC_LIGHTS],
    light_color: [[f32; 4]; MAX_DYNAMIC_LIGHTS],
}

#[derive(Debug, Clone, Copy)]
pub struct ZoneAtmosphere {
    pub clear_color: [f32; 3],
    pub fog_start: f32,
    pub fog_end: f32,
    pub sun_dir: [f32; 3],
}

impl ZoneAtmosphere {
    pub fn for_level(level_key: &str) -> Self {
        let u = level_key.to_ascii_uppercase();
        if u.contains("RAPAX") || u.contains("RIFT") {
            Self {
                clear_color: [0.16, 0.06, 0.05],
                fog_start: 18_000.0,
                fog_end: 135_000.0,
                sun_dir: [0.3, 0.8, 0.4],
            }
        } else if u.contains("TRYNNIE") || u.contains("SWAMP") {
            Self {
                clear_color: [0.10, 0.17, 0.12],
                fog_start: 20_000.0,
                fog_end: 145_000.0,
                sun_dir: [0.4, 0.9, 0.25],
            }
        } else if u.contains("ARNIKA")
            || u.contains("CONNECTIVE")
            || u.contains("BAYJIN")
            || u.contains("MOUNTAINPASS")
            || u.contains("ASCENSION")
            || u.contains("CAMP")
        {
            Self {
                clear_color: [0.24, 0.34, 0.48],
                fog_start: 30_000.0,
                fog_end: 210_000.0,
                sun_dir: [0.5, 0.85, 0.3],
            }
        } else {
            // Dungeon / Monastery / Mt. Gigas / Sea Caves
            Self {
                clear_color: [0.05, 0.06, 0.09],
                fog_start: 14_000.0,
                fog_end: 105_000.0,
                sun_dir: [0.35, 0.85, 0.25],
            }
        }
    }
}

pub struct FlyCamera {
    pub position: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    pub fov_y_radians: f32,
    pub speed: f32,
    pub velocity_y: f32,
    pub grounded: bool,
}

impl FlyCamera {
    pub fn new(pos: [f32; 3]) -> Self {
        Self {
            position: Vec3::from_array(pos),
            yaw: 0.0,
            pitch: -0.05,
            fov_y_radians: 65.0_f32.to_radians(),
            speed: 2200.0, // ~4.4 m/s walking pace
            velocity_y: 0.0,
            grounded: false,
        }
    }

    pub fn forward(&self) -> Vec3 {
        let (sy, cy) = self.yaw.sin_cos();
        let (sp, cp) = self.pitch.sin_cos();
        Vec3::new(cp * cy, sp, cp * sy).normalize_or_zero()
    }

    pub fn forward_xz(&self) -> Vec3 {
        let (sy, cy) = self.yaw.sin_cos();
        Vec3::new(cy, 0.0, sy).normalize_or_zero()
    }

    pub fn right(&self) -> Vec3 {
        self.forward_xz().cross(Vec3::Y).normalize_or_zero()
    }

    pub fn view_proj(&self, aspect: f32) -> Mat4 {
        let view = Mat4::look_to_rh(self.position, self.forward(), Vec3::Y);
        let proj = Mat4::perspective_rh(self.fov_y_radians, aspect.max(0.01), 25.0, 500_000.0);
        proj * view
    }
}

struct DrawBatch {
    tex_idx: usize,
    vertex_start: u32,
    vertex_count: u32,
    /// Optional world-space AABB for O(1) 3D Frustum Culling on static level geometry.
    bounds: Option<(Vec3, Vec3)>,
}

/// 6-plane Gribb-Hartmann view frustum extracted from `view_proj` for fast AABB culling.
#[derive(Debug, Clone, Copy)]
pub struct Frustum {
    planes: [[f32; 4]; 6],
}

impl Frustum {
    pub fn from_view_proj(vp: Mat4) -> Self {
        let m = vp.to_cols_array_2d();
        let row = |r: usize| [m[0][r], m[1][r], m[2][r], m[3][r]];
        let r0 = row(0);
        let r1 = row(1);
        let r2 = row(2);
        let r3 = row(3);
        let add = |a: [f32; 4], b: [f32; 4]| [a[0] + b[0], a[1] + b[1], a[2] + b[2], a[3] + b[3]];
        let sub = |a: [f32; 4], b: [f32; 4]| [a[0] - b[0], a[1] - b[1], a[2] - b[2], a[3] - b[3]];
        let norm = |p: [f32; 4]| {
            let l = (p[0] * p[0] + p[1] * p[1] + p[2] * p[2]).sqrt().max(1e-6);
            [p[0] / l, p[1] / l, p[2] / l, p[3] / l]
        };
        Self {
            planes: [
                norm(add(r3, r0)), // Left
                norm(sub(r3, r0)), // Right
                norm(add(r3, r1)), // Bottom
                norm(sub(r3, r1)), // Top
                norm(r2),          // Near (wgpu 0..1 Z clip)
                norm(sub(r3, r2)), // Far
            ],
        }
    }

    pub fn intersects_aabb(&self, bmin: Vec3, bmax: Vec3) -> bool {
        for p in &self.planes {
            let px = if p[0] >= 0.0 { bmax.x } else { bmin.x };
            let py = if p[1] >= 0.0 { bmax.y } else { bmin.y };
            let pz = if p[2] >= 0.0 { bmax.z } else { bmin.z };
            if p[0] * px + p[1] * py + p[2] * pz + p[3] < 0.0 {
                return false;
            }
        }
        true
    }
}

/// Texture entry supporting both static `.TGA` textures (1 frame) and animated `.IFL` sequences.
struct TextureSlot {
    frames: Vec<wgpu::BindGroup>,
    /// Index sequence into `frames` (supports 3ds Max `.IFL` hold counts without duplicating GPU textures).
    frame_order: Vec<usize>,
    fps: f32,
}

impl TextureSlot {
    fn static_bg(bg: wgpu::BindGroup) -> Self {
        Self {
            frames: vec![bg],
            frame_order: vec![0],
            fps: 1.0,
        }
    }

    fn current_frame(&self, anim_time: f32) -> &wgpu::BindGroup {
        if self.frame_order.len() <= 1 || self.frames.len() <= 1 {
            &self.frames[0]
        } else {
            let seq_idx = ((anim_time * self.fps) as usize) % self.frame_order.len();
            let frame_idx = self.frame_order[seq_idx].min(self.frames.len() - 1);
            &self.frames[frame_idx]
        }
    }
}

/// Live animation clip state for multi-clip `.MLS` creatures.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MonsterAnimState {
    Idle,
    Walk,
    Attack,
    Hit,
    Die,
}

/// Single morph-target `.MON` animation clip with its own properly-sized GPU vertex buffer & textures.
struct AnimClip {
    mesh: StMesh,
    vertex_buffer: wgpu::Buffer,
    batches: Vec<DrawBatch>,
    textures: Vec<wgpu::BindGroup>,
    poly_order: Vec<usize>,
    scratch: Vec<WorldVertex>,
}

impl AnimClip {
    fn duration_secs(&self) -> f32 {
        let fps = self.mesh.fps.clamp(6.0, 36.0);
        (self.mesh.frames.len().max(1) as f32) / fps
    }

    fn update_gpu(
        &mut self,
        queue: &wgpu::Queue,
        pos: Vec3,
        yaw: f32,
        scale: f32,
        clip_time: f32,
        looping: bool,
        tint: [f32; 4],
    ) {
        let n_frames = self.mesh.frames.len();
        if n_frames == 0 {
            return;
        }
        let fps = self.mesh.fps.clamp(6.0, 36.0);
        let raw_t = (clip_time * fps).max(0.0);
        let (f0, f1, frac) = if looping {
            let f0 = (raw_t.floor() as usize) % n_frames;
            let f1 = (f0 + 1) % n_frames;
            (f0, f1, raw_t - raw_t.floor())
        } else {
            let clamped = raw_t.min((n_frames - 1) as f32);
            let f0 = (clamped.floor() as usize).min(n_frames - 1);
            let f1 = (f0 + 1).min(n_frames - 1);
            (f0, f1, clamped - clamped.floor())
        };

        let verts0 = &self.mesh.frames[f0];
        let verts1 = &self.mesh.frames[f1];
        let (sy, cy) = yaw.sin_cos();

        self.scratch.clear();
        for &pi in &self.poly_order {
            let poly = self.mesh.polys[pi];
            let mut wp = [Vec3::ZERO; 3];
            for k in 0..3 {
                let vi = poly.verts[k] as usize;
                let a = Vec3::from_array(verts0[vi]);
                let b = Vec3::from_array(verts1[vi]);
                let p = a.lerp(b, frac) * scale;
                let rx = p.x * cy - p.z * sy;
                let rz = p.x * sy + p.z * cy;
                wp[k] = Vec3::new(rx + pos.x, p.y + pos.y, rz + pos.z);
            }
            let normal = (wp[1] - wp[0])
                .cross(wp[2] - wp[0])
                .normalize_or_zero();
            let n = if normal.length_squared() < 0.01 {
                Vec3::Y
            } else {
                normal
            };
            for k in 0..3 {
                let uv = poly.uvs[k];
                self.scratch.push(WorldVertex {
                    pos: wp[k].to_array(),
                    normal: n.to_array(),
                    uv: [uv[0], 1.0 - uv[1]],
                    color: tint,
                });
            }
        }
        if !self.scratch.is_empty() {
            queue.write_buffer(&self.vertex_buffer, 0, bytemuck::cast_slice(&self.scratch));
        }
    }
}

/// Live multi-clip morph-target animated `.MON`/`.MLS` creature or NPC placed in the 3D level.
pub struct AnimatedMonster {
    pub label: String,
    pub mon_key: String,
    pub is_npc: bool,
    pub is_boss: bool,
    /// Optional exact `.NSF` dialogue script filename (e.g. `"NPC_HELI.NSF"`) for named 3D Hub NPCs.
    pub npc_script: Option<String>,
    pub alive: bool,
    pub position: Vec3,
    pub home_pos: Vec3,
    pub patrol_target: Option<Vec3>,
    pub yaw: f32,
    pub scale: f32,
    pub phase_offset: f32,
    pub anim_state: MonsterAnimState,
    pub clip_time: f32,
    pub hit_flash: f32,
    idle_clip: AnimClip,
    walk_clip: Option<AnimClip>,
    attack_clip: Option<AnimClip>,
    hit_clip: Option<AnimClip>,
    die_clip: Option<AnimClip>,
}

impl AnimatedMonster {
    pub fn trigger_attack(&mut self) {
        if self.anim_state != MonsterAnimState::Die {
            self.anim_state = MonsterAnimState::Attack;
            self.clip_time = 0.0;
        }
    }

    pub fn trigger_hit(&mut self) {
        self.hit_flash = 1.0;
        if self.anim_state != MonsterAnimState::Die {
            self.anim_state = MonsterAnimState::Hit;
            self.clip_time = 0.0;
        }
    }

    pub fn trigger_die(&mut self) {
        self.hit_flash = 1.0;
        self.anim_state = MonsterAnimState::Die;
        self.clip_time = 0.0;
    }

    fn active_clip(&self) -> &AnimClip {
        match self.anim_state {
            MonsterAnimState::Idle => &self.idle_clip,
            MonsterAnimState::Walk => self.walk_clip.as_ref().unwrap_or(&self.idle_clip),
            MonsterAnimState::Attack => self.attack_clip.as_ref().unwrap_or(&self.idle_clip),
            MonsterAnimState::Hit => self.hit_clip.as_ref().unwrap_or(&self.idle_clip),
            MonsterAnimState::Die => self.die_clip.as_ref().unwrap_or(&self.idle_clip),
        }
    }

    fn active_clip_mut(&mut self) -> &mut AnimClip {
        match self.anim_state {
            MonsterAnimState::Idle => &mut self.idle_clip,
            MonsterAnimState::Walk => self.walk_clip.as_mut().unwrap_or(&mut self.idle_clip),
            MonsterAnimState::Attack => self.attack_clip.as_mut().unwrap_or(&mut self.idle_clip),
            MonsterAnimState::Hit => self.hit_clip.as_mut().unwrap_or(&mut self.idle_clip),
            MonsterAnimState::Die => self.die_clip.as_mut().unwrap_or(&mut self.idle_clip),
        }
    }

    fn update_animation(&mut self, queue: &wgpu::Queue, anim_time: f32) {
        let looping = matches!(self.anim_state, MonsterAnimState::Idle | MonsterAnimState::Walk);
        let t = if looping {
            anim_time + self.phase_offset
        } else {
            self.clip_time
        };
        let f = self.hit_flash.clamp(0.0, 1.0);
        let tint = [
            0.95 + 0.05 * f,
            0.93 * (1.0 - 0.65 * f),
            0.90 * (1.0 - 0.70 * f),
            1.0,
        ];
        let pos = self.position;
        let yaw = self.yaw;
        let scale = self.scale;
        self.active_clip_mut()
            .update_gpu(queue, pos, yaw, scale, t, looping, tint);
    }
}

/// Live 3D spell projectile orb flying from the party toward a target in combat.
#[derive(Debug, Clone)]
pub struct SpellProjectile {
    pub start: Vec3,
    pub end: Vec3,
    pub color: [f32; 3],
    pub progress: f32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InteractableKind {
    Chest { locked: bool },
    Door { locked: bool },
    Switch,
    ZonePortal { target_level: String },
    SecretStash { discovered: bool },
}

/// Embedded `.PVL` 3D door/safe/coffin model with pre-resolved level texture slots.
#[derive(Debug, Clone)]
pub struct EmbeddedPropModel {
    pub mesh: StMesh,
    /// Maps `mesh.materials[i]` -> index into `GpuLevelScene::textures`.
    pub mat_to_tex: Vec<usize>,
}

/// Interactive prop (native `.PVL` chest/coffin, embedded 3D swinging door, switch, or zone exit).
#[derive(Debug, Clone)]
pub struct WorldInteractable {
    pub id: String,
    pub name: String,
    pub kind: InteractableKind,
    pub position: Vec3,
    pub opened: bool,
    /// Smooth 0.0 (closed) -> 1.0 (fully swung open) animation factor for 3D doors & coffin lids.
    pub open_progress: f32,
    /// World-space AABB when closed, used for solid locked-door blocking collision.
    pub closed_aabb: (Vec3, Vec3),
    /// True when the `.PVL` level geometry already contains the real 3D chest mesh.
    pub has_native_mesh: bool,
    /// Real embedded 3D `STMesh` door/safe/coffin geometry parsed directly from the `.PVL` file!
    pub embedded_model: Option<EmbeddedPropModel>,
    /// Optional real `ITEMS.DBS` key name that unlocks this door/chest directly (e.g. `"Wheel Key"`).
    pub required_key: Option<String>,
    /// Fallback index into `GpuLevelScene::textures` when `embedded_model` is `None`.
    pub tex_idx: usize,
}

/// Detected `.PVL` water surface plane for wading footsteps, swimming/wading slowdown & underwater fog.
#[derive(Debug, Clone, Copy)]
pub struct WaterSurface {
    pub min_x: f32,
    pub max_x: f32,
    pub min_z: f32,
    pub max_z: f32,
    pub surface_y: f32,
}

pub struct GpuLevelScene {
    pub name: String,
    pub triangle_count: usize,
    pub mesh_count: usize,
    pub texture_count: usize,
    pub animated_tex_count: usize,
    pub spawn_pos: [f32; 3],
    pub spawn_yaw: f32,
    pub landmarks: Vec<(String, [f32; 3])>,
    pub atmosphere: ZoneAtmosphere,
    pub is_outdoor: bool,
    /// Dynamic in-world time of day in hours (`0.0..24.0`, starts at 10.5 = Morning).
    pub sky_time_hours: f32,
    /// Boosted lantern intensity & range when party has the `Light` traveling spell active.
    pub party_light_spell: bool,
    /// Toggleable atmospheric distance fog (controlled from Settings menu).
    pub fog_enabled: bool,
    /// Optional index into `interactables` for the currently targeted nearby prop (subtle gold highlight).
    pub highlighted_prop_idx: Option<usize>,
    /// Detected translucent water surfaces for underwater tint & wading physics.
    pub water_surfaces: Vec<WaterSurface>,
    pub lights: Vec<PvlLight>,
    pub collider: LevelCollider,
    pub wpt: Option<WptGraph>,
    pub visited_nodes: Vec<bool>,
    pub monsters: Vec<AnimatedMonster>,
    pub interactables: Vec<WorldInteractable>,
    pub projectiles: Vec<SpellProjectile>,
    vertex_buffer: wgpu::Buffer,
    sky_vb: wgpu::Buffer,
    sky_scratch: Vec<WorldVertex>,
    prop_vb: wgpu::Buffer,
    prop_batches: Vec<DrawBatch>,
    prop_scratch: Vec<WorldVertex>,
    batches: Vec<DrawBatch>,
    water_batches: Vec<DrawBatch>,
    textures: Vec<TextureSlot>,
}

impl GpuLevelScene {
    /// Returns the highest water surface elevation covering `(x, z)`, if any.
    pub fn water_surface_at(&self, x: f32, z: f32) -> Option<f32> {
        let mut best: Option<f32> = None;
        for w in &self.water_surfaces {
            if x >= w.min_x && x <= w.max_x && z >= w.min_z && z <= w.max_z {
                best = Some(best.map_or(w.surface_y, |b| b.max(w.surface_y)));
            }
        }
        best
    }

    /// True when the player's camera eye is submerged below a `.PVL` water surface.
    pub fn is_underwater(&self, eye_pos: Vec3) -> bool {
        self.water_surface_at(eye_pos.x, eye_pos.z)
            .is_some_and(|wy| eye_pos.y < wy - 12.0)
    }

    /// True when the player's feet are wading in a `.PVL` water body (at least ankle-deep).
    pub fn is_wading(&self, feet_pos: Vec3) -> bool {
        self.water_surface_at(feet_pos.x, feet_pos.z)
            .is_some_and(|wy| feet_pos.y < wy - 20.0 && feet_pos.y > wy - EYE_HEIGHT * 1.4)
    }

    /// Reveals any undiscovered `SecretStash` interactables within `radius` when Search Mode or `Detect Secrets` is active!
    pub fn discover_secrets_near(&mut self, pos: Vec3, radius: f32) -> Vec<String> {
        let mut newly_found = Vec::new();
        for prop in &mut self.interactables {
            if prop.opened {
                continue;
            }
            if let InteractableKind::SecretStash { discovered } = &mut prop.kind {
                if !*discovered && prop.position.distance(pos) <= radius {
                    *discovered = true;
                    newly_found.push(prop.name.clone());
                }
            }
        }
        newly_found
    }

    pub fn time_of_day_label(&self) -> &'static str {
        let h = self.sky_time_hours.rem_euclid(24.0);
        if (5.5..8.5).contains(&h) {
            "Dawn"
        } else if (8.5..17.5).contains(&h) {
            "Day"
        } else if (17.5..20.5).contains(&h) {
            "Dusk"
        } else {
            "Night"
        }
    }

    pub fn advance_time_of_day(&mut self) -> &'static str {
        self.sky_time_hours = (self.sky_time_hours + 6.0).rem_euclid(24.0);
        self.time_of_day_label()
    }

    /// Unlocks and swings open the nearest still-closed 3D door (used when pulling a `.PVL` switch/lever!).
    pub fn open_nearest_locked_door(&mut self, from: Vec3) -> Option<(String, String)> {
        let best_idx = self
            .interactables
            .iter()
            .enumerate()
            .filter(|(_, p)| !p.opened && matches!(p.kind, InteractableKind::Door { .. }))
            .min_by(|(_, a), (_, b)| {
                a.position
                    .distance(from)
                    .partial_cmp(&b.position.distance(from))
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
            .map(|(i, _)| i)?;
        let door = &mut self.interactables[best_idx];
        door.opened = true;
        Some((door.id.clone(), door.name.clone()))
    }
    /// Marks nearby `.WPT` floor nodes as explored for Automap fog-of-war.
    pub fn mark_explored_near(&mut self, pos: Vec3, radius: f32) {
        let Some(graph) = &self.wpt else {
            return;
        };
        let r2 = radius * radius;
        for (i, node) in graph.nodes.iter().enumerate().skip(1) {
            if let Some(slot) = self.visited_nodes.get_mut(i) {
                if !*slot {
                    let dx = node.position[0] - pos.x;
                    let dz = node.position[2] - pos.z;
                    if dx * dx + dz * dz <= r2 {
                        *slot = true;
                    }
                }
            }
        }
    }

    pub fn spawn_spell_projectile(&mut self, start: Vec3, end: Vec3, color: [f32; 3]) {
        if self.projectiles.len() < 8 {
            self.projectiles.push(SpellProjectile {
                start,
                end,
                color,
                progress: 0.0,
            });
        }
    }

    /// Updates live hostile `.MON` patrol movement along `.WPT` corridors & advances 3D spell orbs.
    pub fn update_actors_and_vfx(&mut self, camera_pos: Vec3, dt: f32) {
        // 1. Advance & prune 3D spell projectiles
        for proj in &mut self.projectiles {
            proj.progress += dt * 1.9;
        }
        self.projectiles.retain(|p| p.progress < 1.0);

        // 1b. Smoothly swing opened 3D doors & slide opened coffin lids!
        for prop in &mut self.interactables {
            let target = if prop.opened { 1.0 } else { 0.0 };
            if (prop.open_progress - target).abs() > 0.001 {
                let step = dt * 1.8;
                if prop.open_progress < target {
                    prop.open_progress = (prop.open_progress + step).min(target);
                } else {
                    prop.open_progress = (prop.open_progress - step).max(target);
                }
            }
        }

        // 2. Hostile patrol along .WPT edges (NPCs hold post and turn to face player nearby)
        let patrol_speed = 420.0 * dt; // ~0.85 m/s natural stalking speed
        for (mi, mon) in self.monsters.iter_mut().enumerate() {
            if mon.hit_flash > 0.0 {
                mon.hit_flash = (mon.hit_flash - dt * 2.4).max(0.0);
            }
            if !mon.alive {
                continue;
            }
            // Advance one-shot combat clips (Attack / Hit / Die)
            if matches!(
                mon.anim_state,
                MonsterAnimState::Attack | MonsterAnimState::Hit | MonsterAnimState::Die
            ) {
                mon.clip_time += dt;
                if mon.anim_state != MonsterAnimState::Die {
                    let dur = mon.active_clip().duration_secs().clamp(0.45, 1.4);
                    if mon.clip_time >= dur {
                        mon.anim_state = MonsterAnimState::Idle;
                        mon.clip_time = 0.0;
                    }
                }
                continue;
            }

            let to_player = Vec3::new(
                camera_pos.x - mon.position.x,
                0.0,
                camera_pos.z - mon.position.z,
            );
            let dist_player = to_player.length();

            if dist_player < 3000.0 && dist_player > 10.0 {
                // Turn to face the approaching party and hold Idle stance!
                mon.yaw = to_player.x.atan2(to_player.z);
                mon.anim_state = MonsterAnimState::Idle;
                continue;
            }
            if mon.is_npc {
                mon.anim_state = MonsterAnimState::Idle;
                continue;
            }

            // Pick a nearby connected .WPT patrol target if none active
            if mon.patrol_target.is_none() {
                if let Some(graph) = &self.wpt {
                    if let Some((nearest_idx, _)) = graph
                        .nodes
                        .iter()
                        .enumerate()
                        .skip(1)
                        .min_by(|(_, a), (_, b)| {
                            let da = Vec3::from_array(a.position).distance_squared(mon.position);
                            let db = Vec3::from_array(b.position).distance_squared(mon.position);
                            da.total_cmp(&db)
                        })
                    {
                        let neighbors: Vec<usize> = graph
                            .edges
                            .iter()
                            .filter(|e| e.from == nearest_idx)
                            .map(|e| e.to)
                            .collect();
                        if !neighbors.is_empty() {
                            let pick = neighbors[(mi + (mon.phase_offset as usize)) % neighbors.len()];
                            let np = Vec3::from_array(graph.nodes[pick].position);
                            if np.distance(mon.home_pos) < 8500.0 {
                                mon.patrol_target = Some(np);
                            }
                        }
                    }
                }
            }

            if let Some(target) = mon.patrol_target {
                let delta = Vec3::new(target.x - mon.position.x, 0.0, target.z - mon.position.z);
                let dist = delta.length();
                if dist < 240.0 {
                    mon.anim_state = MonsterAnimState::Idle;
                    mon.patrol_target = if target.distance(mon.home_pos) > 400.0 {
                        Some(mon.home_pos)
                    } else {
                        None
                    };
                } else {
                    mon.anim_state = MonsterAnimState::Walk;
                    let dir = delta / dist;
                    mon.position.x += dir.x * patrol_speed;
                    mon.position.z += dir.z * patrol_speed;
                    mon.yaw = dir.x.atan2(dir.z);
                    if let Some(gy) = self.collider.ground_height_at(
                        mon.position.x,
                        mon.position.z,
                        mon.position.y + 600.0,
                    ) {
                        let (bmin, _) = mon.idle_clip.mesh.bounds_frame0();
                        mon.position.y = gy - bmin[1] * mon.scale;
                    }
                }
            } else {
                mon.anim_state = MonsterAnimState::Idle;
            }
        }
    }

    /// Blocks player movement against closed/locked 3D doors until they are unlocked and swung open!
    pub fn slide_against_closed_doors(&self, feet_pos: Vec3, desired_feet: Vec3, radius: f32) -> Vec3 {
        let mut pos = desired_feet;
        let p_min_y = pos.y + 80.0;
        let p_max_y = pos.y + EYE_HEIGHT;
        for prop in &self.interactables {
            if !matches!(prop.kind, InteractableKind::Door { .. }) || prop.open_progress >= 0.65 {
                continue;
            }
            let (bmin, bmax) = prop.closed_aabb;
            if p_max_y < bmin.y || p_min_y > bmax.y {
                continue;
            }
            let min_x = bmin.x - radius;
            let max_x = bmax.x + radius;
            let min_z = bmin.z - radius;
            let max_z = bmax.z + radius;
            if pos.x > min_x && pos.x < max_x && pos.z > min_z && pos.z < max_z {
                // Push out along the shallowest XZ penetration axis
                let dx_lo = (pos.x - min_x).abs();
                let dx_hi = (max_x - pos.x).abs();
                let dz_lo = (pos.z - min_z).abs();
                let dz_hi = (max_z - pos.z).abs();
                let m = dx_lo.min(dx_hi).min(dz_lo).min(dz_hi);
                if (m - dx_lo).abs() < 1e-3 {
                    pos.x = min_x;
                } else if (m - dx_hi).abs() < 1e-3 {
                    pos.x = max_x;
                } else if (m - dz_lo).abs() < 1e-3 {
                    pos.z = min_z;
                } else {
                    pos.z = max_z;
                }
            }
        }
        let delta = Vec3::new(pos.x - feet_pos.x, 0.0, pos.z - feet_pos.z);
        if delta.length() > (desired_feet - feet_pos).length() + radius * 2.0 {
            feet_pos
        } else {
            pos
        }
    }
}

pub struct World3dRenderer {
    pipeline: wgpu::RenderPipeline,
    water_pipeline: wgpu::RenderPipeline,
    camera_buffer: wgpu::Buffer,
    camera_bind_group: wgpu::BindGroup,
    tex_bgl: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    depth_view: wgpu::TextureView,
    depth_size: (u32, u32),
}

impl World3dRenderer {
    pub fn new(
        device: &wgpu::Device,
        surface_format: wgpu::TextureFormat,
        width: u32,
        height: u32,
    ) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("world3d_shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders/world3d.wgsl").into()),
        });

        let camera_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("world3d_cam_bgl"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });

        let tex_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("world3d_tex_bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        multisampled: false,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });

        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("world3d_pipeline_layout"),
            bind_group_layouts: &[&camera_bgl, &tex_bgl],
            push_constant_ranges: &[],
        });

        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("world3d_pipeline"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                buffers: &[wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<WorldVertex>() as u64,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &[
                        wgpu::VertexAttribute {
                            offset: 0,
                            shader_location: 0,
                            format: wgpu::VertexFormat::Float32x3,
                        },
                        wgpu::VertexAttribute {
                            offset: 12,
                            shader_location: 1,
                            format: wgpu::VertexFormat::Float32x3,
                        },
                        wgpu::VertexAttribute {
                            offset: 24,
                            shader_location: 2,
                            format: wgpu::VertexFormat::Float32x2,
                        },
                        wgpu::VertexAttribute {
                            offset: 32,
                            shader_location: 3,
                            format: wgpu::VertexFormat::Float32x4,
                        },
                    ],
                }],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_main"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: surface_format,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: true,
                depth_compare: wgpu::CompareFunction::Less,
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
            cache: None,
        });

        let water_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("world3d_water_pipeline"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                buffers: &[wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<WorldVertex>() as u64,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &[
                        wgpu::VertexAttribute {
                            offset: 0,
                            shader_location: 0,
                            format: wgpu::VertexFormat::Float32x3,
                        },
                        wgpu::VertexAttribute {
                            offset: 12,
                            shader_location: 1,
                            format: wgpu::VertexFormat::Float32x3,
                        },
                        wgpu::VertexAttribute {
                            offset: 24,
                            shader_location: 2,
                            format: wgpu::VertexFormat::Float32x2,
                        },
                        wgpu::VertexAttribute {
                            offset: 32,
                            shader_location: 3,
                            format: wgpu::VertexFormat::Float32x4,
                        },
                    ],
                }],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_water"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: surface_format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: false,
                depth_compare: wgpu::CompareFunction::Less,
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
            cache: None,
        });

        let init_cam = CameraUniform {
            view_proj: Mat4::IDENTITY.to_cols_array_2d(),
            camera_pos: [0.0, 0.0, 0.0, 1.0],
            sun_dir: [0.45, 0.85, 0.25, 0.0],
            fog_color: [0.07, 0.09, 0.14, 1.0],
            fog_params: [15_000.0, 110_000.0, 1.0, 0.0],
            light_pos_range: [[0.0; 4]; MAX_DYNAMIC_LIGHTS],
            light_color: [[0.0; 4]; MAX_DYNAMIC_LIGHTS],
        };
        let camera_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("world3d_cam_buf"),
            contents: bytemuck::bytes_of(&init_cam),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });

        let camera_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("world3d_cam_bg"),
            layout: &camera_bgl,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: camera_buffer.as_entire_binding(),
            }],
        });

        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("world3d_sampler"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::FilterMode::Linear,
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            ..Default::default()
        });

        let depth_size = (width.max(1), height.max(1));
        let depth_view = create_depth_view(device, depth_size.0, depth_size.1);

        Self {
            pipeline,
            water_pipeline,
            camera_buffer,
            camera_bind_group,
            tex_bgl,
            sampler,
            depth_view,
            depth_size,
        }
    }

    pub fn resize(&mut self, device: &wgpu::Device, width: u32, height: u32) {
        let size = (width.max(1), height.max(1));
        if size != self.depth_size {
            self.depth_size = size;
            self.depth_view = create_depth_view(device, size.0, size.1);
        }
    }

    fn upload_rgba_texture(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        label: &str,
        width: u32,
        height: u32,
        rgba: &[u8],
    ) -> wgpu::BindGroup {
        let size = wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        };
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8UnormSrgb,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            rgba,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(4 * width),
                rows_per_image: Some(height),
            },
            size,
        );
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some(label),
            layout: &self.tex_bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
            ],
        })
    }

    fn load_tga_bind_group(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        vfs: &Wiz8Vfs,
        vfs_key: &str,
    ) -> Option<wgpu::BindGroup> {
        let bytes = vfs.read(vfs_key).ok()?;
        let img = image::load_from_memory_with_format(&bytes, image::ImageFormat::Tga).ok()?;
        let mut rgba = img.to_rgba8();
        let (w, h) = rgba.dimensions();
        // Several 32-bit Wizardry 8 TGAs (e.g. BLACK_BLACK.TGA, WHEEL_KEYB.TGA) store an
        // unused all-zero alpha channel on opaque surfaces. Promote them to fully opaque.
        let raw = rgba.as_mut();
        if !raw.is_empty() && raw.chunks_exact(4).all(|px| px[3] == 0) {
            for px in raw.chunks_exact_mut(4) {
                px[3] = 255;
            }
        }
        Some(self.upload_rgba_texture(device, queue, vfs_key, w, h, raw))
    }

    fn load_anim_clip(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        vfs: &Wiz8Vfs,
        mon_vfs_key: &str,
    ) -> Option<AnimClip> {
        let bytes = vfs.read(mon_vfs_key).ok()?;
        let mesh = parse_mon(&bytes).ok()?;
        if mesh.polys.is_empty() || mesh.frames.is_empty() {
            return None;
        }

        let mut textures = Vec::new();
        let fallback_rgba = [205u8, 198, 188, 255];
        textures.push(self.upload_rgba_texture(device, queue, "mon_fallback", 1, 1, &fallback_rgba));

        let mut mat_to_tex = Vec::with_capacity(mesh.materials.len());
        let mut cache: HashMap<String, usize> = HashMap::new();
        for mat in &mesh.materials {
            let Some(tex_name) = mat.primary_texture() else {
                mat_to_tex.push(0);
                continue;
            };
            let resolved = resolve_monster_texture(vfs, tex_name);
            let Some(key) = resolved else {
                mat_to_tex.push(0);
                continue;
            };
            if let Some(&idx) = cache.get(&key) {
                mat_to_tex.push(idx);
                continue;
            }
            let idx = match self.load_tga_bind_group(device, queue, vfs, &key) {
                Some(bg) => {
                    let id = textures.len();
                    textures.push(bg);
                    id
                }
                None => 0,
            };
            cache.insert(key, idx);
            mat_to_tex.push(idx);
        }

        let mut buckets: HashMap<usize, Vec<usize>> = HashMap::new();
        for (pi, poly) in mesh.polys.iter().enumerate() {
            let ti = mat_to_tex
                .get(poly.material_idx as usize)
                .copied()
                .unwrap_or(0);
            buckets.entry(ti).or_default().push(pi);
        }
        let mut sorted_keys: Vec<usize> = buckets.keys().copied().collect();
        sorted_keys.sort();
        let mut poly_order = Vec::with_capacity(mesh.polys.len());
        let mut batches = Vec::with_capacity(sorted_keys.len());
        for tex_idx in sorted_keys {
            if let Some(indices) = buckets.remove(&tex_idx) {
                let start = (poly_order.len() * 3) as u32;
                let count = (indices.len() * 3) as u32;
                poly_order.extend(indices);
                batches.push(DrawBatch {
                    tex_idx,
                    vertex_start: start,
                    vertex_count: count,
                    bounds: None,
                });
            }
        }

        let vert_cap = (poly_order.len() * 3).max(1);
        let init_verts = vec![
            WorldVertex {
                pos: [0.0; 3],
                normal: [0.0, 1.0, 0.0],
                uv: [0.0; 2],
                color: [1.0; 4],
            };
            vert_cap
        ];
        let vertex_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("mon_dynamic_vb"),
            contents: bytemuck::cast_slice(&init_verts),
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        });

        Some(AnimClip {
            mesh,
            vertex_buffer,
            batches,
            textures,
            poly_order,
            scratch: Vec::with_capacity(vert_cap),
        })
    }

    fn build_animated_monster(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        vfs: &Wiz8Vfs,
        mon_vfs_key: &str,
        label: String,
        world_feet_pos: Vec3,
        yaw: f32,
        scale: f32,
        phase_offset: f32,
    ) -> Option<AnimatedMonster> {
        let idle_clip = self.load_anim_clip(device, queue, vfs, mon_vfs_key)?;

        // Derive matching `.MLS` animation manifest (e.g. `SPIDER_IDLE.MON` -> `SPIDER.MLS`)
        let base_stem = mon_vfs_key
            .rsplit('/')
            .next()
            .unwrap_or(mon_vfs_key)
            .trim_end_matches(".MON")
            .trim_end_matches(".mon")
            .trim_end_matches("_IDLE")
            .trim_end_matches("_idle");
        let mls_key = format!("Data/Monsters/{base_stem}.MLS");
        let mls = vfs.read(&mls_key).ok().map(|b| MlsManifest::parse(&b));

        let load_named = |opt_name: Option<&str>, fallback_suffix: &str| -> Option<AnimClip> {
            if let Some(stem) = opt_name {
                let k = format!("Data/Monsters/{}.MON", stem.trim_end_matches(".MON").trim_end_matches(".mon"));
                if let Some(clip) = self.load_anim_clip(device, queue, vfs, &k) {
                    return Some(clip);
                }
            }
            let fb = format!("Data/Monsters/{base_stem}{fallback_suffix}.MON");
            self.load_anim_clip(device, queue, vfs, &fb)
        };

        let walk_clip = load_named(mls.as_ref().and_then(|m| m.walk_mon.as_deref()), "_WALK");
        let attack_clip = load_named(
            mls.as_ref().and_then(|m| m.attack_mon.as_deref()),
            "_ATTACK01",
        );
        let hit_clip = load_named(mls.as_ref().and_then(|m| m.hit_mon.as_deref()), "_PAIN");
        let die_clip = load_named(mls.as_ref().and_then(|m| m.die_mon.as_deref()), "_DIE");

        // Shift Y so the monster's lowest vertex sits cleanly on the ground floor
        let (bmin, _bmax) = idle_clip.mesh.bounds_frame0();
        let grounded_pos = Vec3::new(
            world_feet_pos.x,
            world_feet_pos.y - bmin[1] * scale,
            world_feet_pos.z,
        );

        let (clean_label, npc_script) = if let Some(rest) = label.strip_prefix("NPC: ") {
            if let Some((disp, nsf)) = rest.split_once('|') {
                (disp.to_string(), Some(nsf.to_string()))
            } else {
                (rest.to_string(), None)
            }
        } else {
            (label, None)
        };

        let u_mon = mon_vfs_key.to_ascii_uppercase();
        let u_lbl = clean_label.to_ascii_uppercase();
        let is_boss = u_lbl.starts_with("BOSS:");
        let is_npc = !is_boss
            && (npc_script.is_some()
                || u_mon.contains("HIGARDI")
                || u_mon.contains("TRYNNIE_NPC")
                || u_mon.contains("UMPANI")
                || u_lbl.contains("NP_")
                || u_lbl.contains("GUARD"));

        let mut actor = AnimatedMonster {
            label: clean_label,
            mon_key: mon_vfs_key.to_string(),
            is_npc,
            is_boss,
            npc_script,
            alive: true,
            position: grounded_pos,
            home_pos: grounded_pos,
            patrol_target: None,
            yaw,
            scale,
            phase_offset,
            anim_state: MonsterAnimState::Idle,
            clip_time: 0.0,
            hit_flash: 0.0,
            idle_clip,
            walk_clip,
            attack_clip,
            hit_clip,
            die_clip,
        };
        actor.update_animation(queue, 0.0);
        Some(actor)
    }

    /// Uploads a parsed `.PVL` level, all static + animated `.IFL` textures, collision grid,
    /// authentic `.WPT`/Named-Position spawn landmarks, and live animated `.MON` zone creatures.
    pub fn upload_level(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        vfs: &Wiz8Vfs,
        pvl_vfs_key: &str,
        level: &PvlLevel,
    ) -> GpuLevelScene {
        let level_dir = pvl_vfs_key
            .rsplit_once('/')
            .map(|(dir, _)| dir)
            .unwrap_or("LEVELS");

        // Index 0 is always a neutral white fallback texture.
        let mut textures = Vec::new();
        let fallback_rgba = [210u8, 206, 198, 255];
        textures.push(TextureSlot::static_bg(self.upload_rgba_texture(
            device,
            queue,
            "fallback_white",
            1,
            1,
            &fallback_rgba,
        )));

        let mut tex_cache: HashMap<String, usize> = HashMap::new();
        let mut mat_to_tex: Vec<usize> = Vec::with_capacity(level.materials.len());
        let mut animated_tex_count = 0usize;

        for mat in &level.materials {
            let Some(raw_name) = mat.primary_texture() else {
                mat_to_tex.push(0);
                continue;
            };
            let Some(vfs_key) = vfs.resolve_level_texture(level_dir, raw_name) else {
                mat_to_tex.push(0);
                continue;
            };
            if let Some(&idx) = tex_cache.get(&vfs_key) {
                mat_to_tex.push(idx);
                continue;
            }
            let slot_idx = if vfs_key.to_ascii_uppercase().ends_with(".IFL") {
                let mut frames = Vec::new();
                let mut frame_order = Vec::new();
                let mut local_frame_map: HashMap<String, usize> = HashMap::new();
                let ifl_dir = vfs_key.rsplit_once('/').map(|(d, _)| d).unwrap_or(level_dir);
                if let Ok(bytes) = vfs.read(&vfs_key) {
                    for frame_name in parse_ifl(&bytes) {
                        let resolved = vfs
                            .resolve_level_texture(ifl_dir, &frame_name)
                            .or_else(|| vfs.resolve_level_texture(level_dir, &frame_name));
                        if let Some(fkey) = resolved {
                            if let Some(&existing) = local_frame_map.get(&fkey) {
                                frame_order.push(existing);
                            } else if let Some(bg) = self.load_tga_bind_group(device, queue, vfs, &fkey) {
                                let fidx = frames.len();
                                frames.push(bg);
                                local_frame_map.insert(fkey, fidx);
                                frame_order.push(fidx);
                            }
                        }
                    }
                }
                if frames.is_empty() {
                    0
                } else {
                    if frames.len() > 1 {
                        animated_tex_count += 1;
                    }
                    let u = vfs_key.to_ascii_uppercase();
                    let fps = if u.contains("FIRE")
                        || u.contains("FLAME")
                        || u.contains("TORCH")
                        || u.contains("LAVA")
                        || u.contains("ENERGY")
                        || u.contains("SPARK")
                    {
                        12.0
                    } else {
                        8.0
                    };
                    let idx = textures.len();
                    textures.push(TextureSlot {
                        frames,
                        frame_order,
                        fps,
                    });
                    idx
                }
            } else {
                match self.load_tga_bind_group(device, queue, vfs, &vfs_key) {
                    Some(bg) => {
                        let idx = textures.len();
                        textures.push(TextureSlot::static_bg(bg));
                        idx
                    }
                    None => 0,
                }
            };
            tex_cache.insert(vfs_key, slot_idx);
            mat_to_tex.push(slot_idx);
        }

        // Group triangles per (mesh, texture) with exact world-space AABB for O(1) 3D Frustum Culling!
        // Translucent `.PVL` water surface meshes (`flags_low == 1` + water material) are separated into
        // `water_batches` and recorded in `water_surfaces` for underwater fog & wading footsteps.
        let mut all_verts = Vec::new();
        let mut batches = Vec::new();
        let mut water_batches = Vec::new();
        let mut water_surfaces = Vec::new();
        let mut triangle_count = 0usize;

        let is_water_surface_mat = |mat_idx: usize| -> bool {
            let Some(mat) = level.materials.get(mat_idx) else {
                return false;
            };
            let m = mat.name.to_ascii_lowercase();
            let t = mat.primary_texture().unwrap_or("").to_ascii_lowercase();
            if m.contains("underwater") || t.contains("caustic") || t.contains("swampfloor") {
                return false;
            }
            m.contains("water")
                || t.contains("water")
                || m.contains("slime")
                || t.contains("slime")
                || m.contains("ocean")
                || m.contains("pond")
                || m.contains("stream")
                || m.contains("river")
        };

        for mesh in &level.meshes {
            let n_verts = mesh.positions.len();
            let n_uvs = mesh.uvs.len();
            let mut mesh_buckets: HashMap<(usize, bool), (Vec<WorldVertex>, Vec3, Vec3)> =
                HashMap::new();
            for (pi, v_idx) in mesh.poly_vert_indices.iter().enumerate() {
                let uv_idx = mesh.poly_uv_indices.get(pi).copied().unwrap_or([0, 0, 0]);
                let raw_tex = mesh.poly_tex_indices.get(pi).copied().unwrap_or(0);
                let mat_idx = if raw_tex >= 0 && (raw_tex as usize) < mat_to_tex.len() {
                    raw_tex as usize
                } else if mesh.single_tex_idx >= 0
                    && (mesh.single_tex_idx as usize) < mat_to_tex.len()
                {
                    mesh.single_tex_idx as usize
                } else {
                    0
                };
                let gpu_tex = mat_to_tex.get(mat_idx).copied().unwrap_or(0);
                let is_water = mesh.flags_low != 0 && is_water_surface_mat(mat_idx);

                if v_idx.iter().any(|&vi| vi < 0 || (vi as usize) >= n_verts) {
                    continue;
                }
                let entry = mesh_buckets
                    .entry((gpu_tex, is_water))
                    .or_insert_with(|| (Vec::new(), Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY)));
                for corner in 0..3 {
                    let vi = v_idx[corner] as usize;
                    let ui = uv_idx[corner];
                    let pos = mesh.positions[vi];
                    let p_vec = Vec3::from_array(pos);
                    entry.1 = entry.1.min(p_vec);
                    entry.2 = entry.2.max(p_vec);
                    let normal = mesh.vert_normals.get(vi).copied().unwrap_or([0.0, 1.0, 0.0]);
                    let uv = if ui >= 0 && (ui as usize) < n_uvs {
                        mesh.uvs[ui as usize]
                    } else {
                        [0.0, 0.0]
                    };
                    let rgb = mesh.vert_colors.get(vi).copied().unwrap_or([1.0, 1.0, 1.0]);
                    entry.0.push(WorldVertex {
                        pos,
                        normal,
                        uv: [uv[0], uv[1]],
                        color: [rgb[0], rgb[1], rgb[2], 1.0],
                    });
                }
                triangle_count += 1;
            }

            let mut sorted_keys: Vec<(usize, bool)> = mesh_buckets.keys().copied().collect();
            sorted_keys.sort();
            for (tex_idx, is_water) in sorted_keys {
                if let Some((verts, bmin, bmax)) = mesh_buckets.remove(&(tex_idx, is_water)) {
                    if verts.is_empty() {
                        continue;
                    }
                    let start = all_verts.len() as u32;
                    let count = verts.len() as u32;
                    all_verts.extend(verts);
                    let batch = DrawBatch {
                        tex_idx,
                        vertex_start: start,
                        vertex_count: count,
                        bounds: if bmin.x.is_finite() { Some((bmin, bmax)) } else { None },
                    };
                    if is_water {
                        if bmin.x.is_finite() && (bmax.y - bmin.y) < 900.0 {
                            water_surfaces.push(WaterSurface {
                                min_x: bmin.x,
                                max_x: bmax.x,
                                min_z: bmin.z,
                                max_z: bmax.z,
                                surface_y: (bmin.y + bmax.y) * 0.5,
                            });
                        }
                        water_batches.push(batch);
                    } else {
                        batches.push(batch);
                    }
                }
            }
        }
        if all_verts.is_empty() {
            all_verts.push(WorldVertex {
                pos: [0.0; 3],
                normal: [0.0, 1.0, 0.0],
                uv: [0.0; 2],
                color: [1.0; 4],
            });
        }

        let vertex_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("world3d_vb"),
            contents: bytemuck::cast_slice(&all_verts),
            usage: wgpu::BufferUsages::VERTEX,
        });

        let collider = LevelCollider::build(level);

        // Load matching .WPT waypoint graph for exact walkable floor spawns & monster placement
        let wpt_key = pvl_vfs_key.replace(".PVL", ".WPT");
        let wpt = vfs
            .read(&wpt_key)
            .ok()
            .and_then(|b| WptGraph::parse(&b).ok());

        // Build landmark list (authentic New Game Beach Start for MONASTERY1, then WPT + Named Positions)
        let mut landmarks: Vec<(String, [f32; 3])> = Vec::new();
        let is_monastery_start = pvl_vfs_key.to_ascii_uppercase().contains("MONASTERY1");
        let spawn_yaw = if is_monastery_start {
            // Authentic Wizardry 8 New Game crash-site beach shoreline (near WPT #163 & NP_ViMon),
            // facing north (-Z) straight toward the Starter Chest & Lower Monastery front gate!
            let beach_eye = snap_eye_to_ground(&collider, [68_500.0, 600.0, 55_800.0]);
            landmarks.push(("New Game Beach Start".to_string(), beach_eye));
            -std::f32::consts::FRAC_PI_2
        } else {
            0.0
        };
        if let Some(graph) = &wpt {
            if let Some(first) = graph.first_valid_node() {
                let p = snap_eye_to_ground(&collider, first.position);
                landmarks.push(("Waypoint Start".to_string(), p));
            }
        }
        for np in &level.named_positions {
            let p = snap_eye_to_ground(&collider, np.position);
            landmarks.push((np.name.clone(), p));
        }

        let spawn_pos = landmarks
            .first()
            .map(|(_, p)| *p)
            .unwrap_or_else(|| snap_eye_to_ground(&collider, level.suggested_spawn()));

        // Spawn iconic animated .MON creatures & Named Boss Guardians!
        let mut monsters = Vec::new();
        let spawn_specs = choose_zone_monsters(pvl_vfs_key, &level.named_positions, wpt.as_ref());
        for (idx, (mon_key, label, raw_pos, yaw, scale)) in spawn_specs.into_iter().enumerate() {
            let ground_y = collider
                .ground_height_at(raw_pos[0], raw_pos[2], raw_pos[1] + 600.0)
                .unwrap_or(raw_pos[1]);
            let feet = Vec3::new(raw_pos[0], ground_y, raw_pos[2]);
            if let Some(actor) = self.build_animated_monster(
                device,
                queue,
                vfs,
                mon_key,
                label,
                feet,
                yaw,
                scale,
                (idx as f32) * 0.73,
            ) {
                monsters.push(actor);
            }
        }

        // Helper to resolve an authentic level texture slot for doors, safes, gates & chests
        let find_level_tex = |keywords: &[&str]| -> usize {
            for kw in keywords {
                let kw_low = kw.to_ascii_lowercase();
                for (mi, mat) in level.materials.iter().enumerate() {
                    let t = mat.texture_name.to_ascii_lowercase();
                    let n = mat.name.to_ascii_lowercase();
                    if (t.contains(&kw_low) || n.contains(&kw_low)) && mat_to_tex.get(mi).copied().unwrap_or(0) != 0 {
                        return mat_to_tex[mi];
                    }
                }
            }
            0
        };
        let default_chest_tex = find_level_tex(&["treasurechest", "chest", "wood_01", "wood"]);
        let default_door_tex = find_level_tex(&["door_01", "mon_door", "heavy doors", "front_door", "door"]);
        let default_gate_tex = find_level_tex(&["wrought_gate", "gate", "prison", "door_01"]);
        let default_safe_tex = find_level_tex(&["safe_01", "safe_02", "safe", "iron", "door_01"]);

        // 1. Discover REAL modeled treasure chests already inside the .PVL geometry
        //    (e.g. the iconic wooden Starter Beach Chest in MONASTERY1 at [67970, 550, 52360]!)
        let mut interactables: Vec<WorldInteractable> = Vec::new();
        let mut native_chest_centers: Vec<Vec3> = Vec::new();
        for mesh in &level.meshes {
            let nv = mesh.positions.len();
            let mut sum = Vec3::ZERO;
            let mut cnt = 0usize;
            for (pi, v_idx) in mesh.poly_vert_indices.iter().enumerate() {
                let raw_tex = mesh
                    .poly_tex_indices
                    .get(pi)
                    .copied()
                    .unwrap_or(mesh.single_tex_idx);
                if raw_tex < 0 {
                    continue;
                }
                let Some(mat) = level.materials.get(raw_tex as usize) else {
                    continue;
                };
                let t = mat.texture_name.to_ascii_lowercase();
                if t.contains("treasurechest") || t.contains("phoonchest") {
                    let vi = v_idx[0];
                    if vi >= 0 && (vi as usize) < nv {
                        sum += Vec3::from_array(mesh.positions[vi as usize]);
                        cnt += 1;
                    }
                }
            }
            if cnt >= 12 {
                let center = sum / (cnt as f32);
                // Merge adjacent chest parts (lid + body) within 1400 units into one chest!
                if !native_chest_centers
                    .iter()
                    .any(|p| p.distance(center) < 1400.0)
                {
                    native_chest_centers.push(center);
                }
            }
        }
        for (ci, pos) in native_chest_centers.into_iter().enumerate() {
            let is_beach_starter =
                is_monastery_start && pos.x > 64_000.0 && pos.x < 72_000.0 && pos.z > 48_000.0;
            let name = if is_beach_starter {
                "Starter Beach Chest".to_string()
            } else {
                format!("Treasure Chest #{}", ci + 1)
            };
            interactables.push(WorldInteractable {
                id: format!("{pvl_vfs_key}:native_chest:{ci}"),
                name,
                kind: InteractableKind::Chest {
                    locked: !is_beach_starter,
                },
                position: pos,
                opened: false,
                open_progress: 0.0,
                closed_aabb: (pos - Vec3::splat(160.0), pos + Vec3::splat(160.0)),
                has_native_mesh: true,
                embedded_model: None,
                required_key: None,
                tex_idx: default_chest_tex,
            });
        }

        // 2. Spawn authentic placed .PVL doors, safes, coffins & switches with their REAL embedded 3D STMeshes!
        for (pi, prop) in level.props.iter().take(24).enumerate() {
            let low = prop.name.to_ascii_lowercase();
            // Skip tiny bolt sub-parts (e.g. M-gate-00 bolt) if a parent door sits right beside it
            if low.contains("m-gate") {
                continue;
            }
            let locked = low.contains("safe")
                || low.contains("vault")
                || low.contains("prison")
                || low.contains("coffin")
                || low.contains("wrought")
                || pi % 2 == 0;

            // Resolve embedded STMesh textures straight into `textures` cache!
            let embedded_model = prop.embedded_mesh.as_ref().map(|sm| {
                let mut m2t = Vec::with_capacity(sm.materials.len());
                for mat in &sm.materials {
                    let Some(tex_name) = mat.primary_texture() else {
                        m2t.push(0);
                        continue;
                    };
                    let Some(vfs_key) = vfs.resolve_level_texture(level_dir, tex_name) else {
                        m2t.push(0);
                        continue;
                    };
                    if let Some(&existing) = tex_cache.get(&vfs_key) {
                        m2t.push(existing);
                        continue;
                    }
                    let slot = match self.load_tga_bind_group(device, queue, vfs, &vfs_key) {
                        Some(bg) => {
                            let idx = textures.len();
                            textures.push(TextureSlot::static_bg(bg));
                            idx
                        }
                        None => 0,
                    };
                    tex_cache.insert(vfs_key, slot);
                    m2t.push(slot);
                }
                EmbeddedPropModel {
                    mesh: sm.clone(),
                    mat_to_tex: m2t,
                }
            });

            // Use the EXACT .PVL world position when we have an embedded STMesh (its local origin is the true hinge!),
            // otherwise snap to collision floor.
            let prop_pos = if embedded_model.is_some() {
                Vec3::from_array(prop.position)
            } else {
                let gy = collider
                    .ground_height_at(prop.position[0], prop.position[2], prop.position[1] + 600.0)
                    .unwrap_or(prop.position[1]);
                Vec3::new(prop.position[0], gy, prop.position[2])
            };

            let closed_aabb = if let Some(em) = &embedded_model {
                compute_embedded_prop_aabb(&em.mesh, prop_pos)
            } else {
                (
                    prop_pos + Vec3::new(-340.0, 0.0, -40.0),
                    prop_pos + Vec3::new(340.0, 960.0, 40.0),
                )
            };

            let (kind, has_native_mesh, tex_idx) = match prop.kind {
                PvlPropKind::Door => {
                    let t = if low.contains("wrought") || low.contains("gate") || low.contains("prison") {
                        default_gate_tex
                    } else if low.contains("safe") || low.contains("vault") {
                        default_safe_tex
                    } else {
                        default_door_tex
                    };
                    (InteractableKind::Door { locked }, false, t)
                }
                PvlPropKind::Container => {
                    let has_native = embedded_model.is_none()
                        && (low.contains("coffin") || low.contains("safe"));
                    (
                        InteractableKind::Chest { locked },
                        has_native,
                        if low.contains("safe") { default_safe_tex } else { default_chest_tex },
                    )
                }
                PvlPropKind::Switch => (InteractableKind::Switch, false, default_safe_tex),
            };
            let required_key = if locked && matches!(prop.kind, PvlPropKind::Door) {
                if low.contains("wrought") || low.contains("gate") || low.contains("big_door") {
                    Some("Wheel Key".to_string())
                } else if low.contains("prison") {
                    Some("Tarnished Brass Key".to_string())
                } else if low.contains("safe") || low.contains("vault") {
                    Some("Storage Key".to_string())
                } else {
                    None
                }
            } else {
                None
            };
            interactables.push(WorldInteractable {
                id: format!("{pvl_vfs_key}:pvl_prop:{pi}:{}", prop.name),
                name: prop.name.clone(),
                kind,
                position: prop_pos,
                opened: false,
                open_progress: 0.0,
                closed_aabb,
                has_native_mesh,
                embedded_model,
                required_key,
                tex_idx,
            });
        }

        if let Some(graph) = &wpt {
            // Only add fallback waypoint chests if the level had zero native chests and few props
            if interactables.is_empty() {
                let chest_names = ["Ironbound Supply Chest", "Ancient Relic Coffer"];
                for (ci, &widx) in [2usize, 5usize].iter().enumerate() {
                    if let Some(node) = graph.nodes.get(widx) {
                        let gy = collider
                            .ground_height_at(
                                node.position[0],
                                node.position[2],
                                node.position[1] + 600.0,
                            )
                            .unwrap_or(node.position[1]);
                        let p = Vec3::new(node.position[0], gy, node.position[2]);
                        interactables.push(WorldInteractable {
                            id: format!("{pvl_vfs_key}:chest{ci}"),
                            name: chest_names[ci % chest_names.len()].to_string(),
                            kind: InteractableKind::Chest { locked: ci == 1 },
                            position: p,
                            opened: false,
                            open_progress: 0.0,
                            closed_aabb: (p - Vec3::splat(160.0), p + Vec3::splat(160.0)),
                            has_native_mesh: false,
                            embedded_model: None,
                            required_key: None,
                            tex_idx: default_chest_tex,
                        });
                    }
                }
            }
            // Place a sleek Zone Exit Threshold Rune near the far exit waypoint
            if graph.nodes.len() > 3 {
                let portal_idx = (graph.nodes.len() / 2).clamp(3, graph.nodes.len() - 1);
                let node = &graph.nodes[portal_idx];
                let gy = collider
                    .ground_height_at(node.position[0], node.position[2], node.position[1] + 600.0)
                    .unwrap_or(node.position[1]);
                let p = Vec3::new(node.position[0], gy, node.position[2]);
                let (dest_label, dest_query) = next_connected_zone(pvl_vfs_key);
                interactables.push(WorldInteractable {
                    id: format!("{pvl_vfs_key}:portal0"),
                    name: format!("Zone Exit -> {dest_label}"),
                    kind: InteractableKind::ZonePortal {
                        target_level: dest_query.to_string(),
                    },
                    position: p,
                    opened: false,
                    open_progress: 0.0,
                    closed_aabb: (p, p),
                    has_native_mesh: false,
                    embedded_model: None,
                    required_key: None,
                    tex_idx: 0,
                });
            }
            // Place 2–3 hidden Secret Stashes along quiet .WPT nodes (revealed by Search Mode [U] or Detect Secrets!)
            let stash_names = ["Hidden Floor Cache", "Concealed Alcove Stash", "Forgotten Adventurer's Pouch"];
            let n_nodes = graph.nodes.len();
            if n_nodes > 6 {
                let candidates = [
                    (n_nodes / 5).clamp(2, n_nodes - 1),
                    (n_nodes * 3 / 5).clamp(3, n_nodes - 1),
                    (n_nodes * 4 / 5).clamp(4, n_nodes - 1),
                ];
                for (si, &ni) in candidates.iter().enumerate() {
                    let node = &graph.nodes[ni];
                    let gy = collider
                        .ground_height_at(node.position[0], node.position[2], node.position[1] + 600.0)
                        .unwrap_or(node.position[1]);
                    let p = Vec3::new(node.position[0], gy, node.position[2]);
                    interactables.push(WorldInteractable {
                        id: format!("{pvl_vfs_key}:secret:{si}"),
                        name: stash_names[si % stash_names.len()].to_string(),
                        kind: InteractableKind::SecretStash { discovered: false },
                        position: p,
                        opened: false,
                        open_progress: 0.0,
                        closed_aabb: (p, p),
                        has_native_mesh: false,
                        embedded_model: None,
                        required_key: None,
                        tex_idx: 0,
                    });
                }
            }
        }

        let embedded_tris: usize = interactables
            .iter()
            .filter_map(|p| p.embedded_model.as_ref().map(|m| m.mesh.polys.len()))
            .sum();
        let prop_cap = (embedded_tris * 3 + interactables.len() * 72 + 8 * 72).max(256);
        let prop_init = vec![
            WorldVertex {
                pos: [0.0; 3],
                normal: [0.0, 1.0, 0.0],
                uv: [0.0; 2],
                color: [1.0; 4],
            };
            prop_cap
        ];
        let prop_vb = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("world3d_prop_vb"),
            contents: bytemuck::cast_slice(&prop_init),
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        });

        let visited_nodes = vec![false; wpt.as_ref().map(|g| g.nodes.len()).unwrap_or(0)];
        let loaded_tex_count = textures.len().saturating_sub(1);
        let atmosphere = ZoneAtmosphere::for_level(pvl_vfs_key);
        let lights = level.lights.clone();
        log::info!(
            "Uploaded '{}': {} tris, {} tex ({} animated IFL), {} lights, {} landmarks, {} MON actors, {} props",
            pvl_vfs_key,
            triangle_count,
            loaded_tex_count,
            animated_tex_count,
            lights.len(),
            landmarks.len(),
            monsters.len(),
            interactables.len()
        );

        let is_outdoor = {
            let u = pvl_vfs_key.to_ascii_uppercase();
            u.contains("MONASTERY1")
                || u.contains("ARNIKA")
                || u.contains("TRYNNIE")
                || u.contains("SWAMP")
                || u.contains("CAMP")
                || u.contains("BAYJIN")
                || u.contains("CONNECTIVE")
                || u.contains("MOUNTAINPASS")
                || u.contains("RAPAXEXTERIOR")
                || u.contains("ASCENSION")
        };
        let sky_cap = 24 * 6 * 6; // 24 azimuth slices * 6 elevation rings * 6 verts
        let sky_vb = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("sky_dome_vb"),
            size: (sky_cap * std::mem::size_of::<WorldVertex>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let mut scene = GpuLevelScene {
            name: pvl_vfs_key.to_string(),
            triangle_count,
            mesh_count: level.meshes.len(),
            texture_count: loaded_tex_count,
            animated_tex_count,
            spawn_pos,
            spawn_yaw,
            landmarks,
            atmosphere,
            is_outdoor,
            sky_time_hours: 10.5,
            party_light_spell: false,
            fog_enabled: true,
            highlighted_prop_idx: None,
            water_surfaces,
            lights,
            collider,
            wpt,
            visited_nodes,
            monsters,
            interactables,
            projectiles: Vec::new(),
            vertex_buffer,
            sky_vb,
            sky_scratch: Vec::with_capacity(sky_cap),
            prop_vb,
            prop_batches: Vec::new(),
            prop_scratch: Vec::with_capacity(prop_cap),
            batches,
            water_batches,
            textures,
        };
        scene.mark_explored_near(Vec3::from_array(spawn_pos), 4500.0);
        scene
    }

    pub fn render(
        &self,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        target_view: &wgpu::TextureView,
        camera: &FlyCamera,
        scene: &mut GpuLevelScene,
        anim_time: f32,
    ) {
        // Animate morph-target monster meshes smoothly on CPU -> GPU dynamic VB
        for mon in &mut scene.monsters {
            if mon.alive {
                mon.update_animation(queue, anim_time);
            }
        }
        // Update Automap explored fog-of-war around player & rebuild visible 3D props + torch embers
        scene.mark_explored_near(camera.position, 4200.0);
        rebuild_interactable_props(queue, scene, camera.position, anim_time);

        let aspect = (self.depth_size.0 as f32) / (self.depth_size.1.max(1) as f32);
        let view_proj = camera.view_proj(aspect);
        let frustum = Frustum::from_view_proj(view_proj);
        let mut atmo = scene.atmosphere;
        let sky_vert_count = if scene.is_outdoor {
            let (horizon, zenith, sun_dir) = sky_palette_for_hour(scene.sky_time_hours);
            atmo.clear_color = horizon;
            atmo.sun_dir = sun_dir.to_array();
            rebuild_sky_dome(queue, scene, camera.position, horizon, zenith, sun_dir)
        } else {
            0
        };

        // Pack up to 16 dynamic point lights with strict priority:
        //   Slot 0:       Party Lantern / active `Light` utility spell (ALWAYS reserved — never evicted!)
        //   Slots 1..=4:  Flying 3D spell orbs (Fireball, Frost, Lightning, Acid, Enemy casters)
        //   Remaining:    Nearest .PVL level torches, lanterns & glowing runes (dual-frequency flicker)
        let mut light_pos_range = [[0.0f32; 4]; MAX_DYNAMIC_LIGHTS];
        let mut light_color = [[0.0f32; 4]; MAX_DYNAMIC_LIGHTS];
        let mut active_lights = 0usize;

        // 1. Always-present Party Lantern / `Light` utility spell
        {
            let p = camera.position;
            let flicker = 0.94 + 0.04 * (anim_time * 4.3).sin() + 0.02 * (anim_time * 9.7).cos();
            let (range, mult, spec_boost) = if scene.party_light_spell {
                (17_500.0, 2.55, 1.45)
            } else {
                (6_200.0, 0.95, 0.65)
            };
            light_pos_range[active_lights] = [p.x, p.y + 120.0, p.z, range];
            light_color[active_lights] = [
                0.44 * mult * flicker,
                0.37 * mult * flicker,
                0.26 * mult * flicker,
                spec_boost,
            ];
            active_lights += 1;
        }

        // 2. Live flying 3D spell orbs illuminating corridors, monsters & water as they travel!
        for proj in scene.projectiles.iter().take(4) {
            if active_lights >= MAX_DYNAMIC_LIGHTS {
                break;
            }
            let pos = proj.start.lerp(proj.end, proj.progress);
            let burst = if proj.progress > 0.80 { 1.55 } else { 1.0 };
            let pulse = 0.90 + 0.10 * (anim_time * 18.0 + proj.progress * 6.0).sin();
            light_pos_range[active_lights] = [pos.x, pos.y + 40.0, pos.z, 7_500.0 * burst];
            light_color[active_lights] = [
                proj.color[0] * 1.45 * burst * pulse,
                proj.color[1] * 1.45 * burst * pulse,
                proj.color[2] * 1.45 * burst * pulse,
                1.65,
            ];
            active_lights += 1;
        }

        // 3. Nearest .PVL static/flickering torches, lanterns & glowing runes in remaining slots
        let remaining_slots = MAX_DYNAMIC_LIGHTS.saturating_sub(active_lights);
        if !scene.lights.is_empty() && remaining_slots > 0 {
            let cam_p = camera.position;
            let mut ranked: Vec<(f32, usize)> = scene
                .lights
                .iter()
                .enumerate()
                .filter(|(_, l)| l.range > 100.0)
                .map(|(i, l)| {
                    let d2 = Vec3::from_array(l.position).distance_squared(cam_p);
                    (d2, i)
                })
                .collect();
            ranked.sort_by(|a, b| a.0.total_cmp(&b.0));
            for (_, li) in ranked.into_iter().take(remaining_slots) {
                let l = &scene.lights[li];
                let phase = li as f32 * 1.73;
                let flicker = 0.88
                    + 0.08 * (anim_time * 5.2 + phase).sin()
                    + 0.04 * (anim_time * 11.3 + phase * 2.1).cos();
                light_pos_range[active_lights] =
                    [l.position[0], l.position[1], l.position[2], l.range.clamp(1500.0, 28_000.0)];
                light_color[active_lights] = [
                    l.color[0] * flicker,
                    l.color[1] * flicker,
                    l.color[2] * flicker,
                    1.0,
                ];
                active_lights += 1;
            }
        }

        let underwater = scene.is_underwater(camera.position);
        if underwater {
            atmo.clear_color = [0.04, 0.22, 0.30];
            atmo.fog_start = 350.0;
            atmo.fog_end = 9_500.0;
        }
        let fog_on = if underwater || scene.fog_enabled { 1.0 } else { 0.0 };

        let uniform = CameraUniform {
            view_proj: camera.view_proj(aspect).to_cols_array_2d(),
            camera_pos: [camera.position.x, camera.position.y, camera.position.z, anim_time],
            sun_dir: [atmo.sun_dir[0], atmo.sun_dir[1], atmo.sun_dir[2], 0.0],
            fog_color: [atmo.clear_color[0], atmo.clear_color[1], atmo.clear_color[2], 1.0],
            fog_params: [atmo.fog_start, atmo.fog_end, fog_on, active_lights as f32],
            light_pos_range,
            light_color,
        };
        queue.write_buffer(&self.camera_buffer, 0, bytemuck::bytes_of(&uniform));

        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("world3d_pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target_view,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color {
                        r: atmo.clear_color[0] as f64,
                        g: atmo.clear_color[1] as f64,
                        b: atmo.clear_color[2] as f64,
                        a: 1.0,
                    }),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &self.depth_view,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(1.0),
                    store: wgpu::StoreOp::Store,
                }),
                stencil_ops: None,
            }),
            occlusion_query_set: None,
            timestamp_writes: None,
        });

        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.camera_bind_group, &[]);

        // 0. Atmospheric 3D Sky Dome for outdoor zones (Dawn / Day / Dusk / Night)
        if sky_vert_count > 0 {
            pass.set_vertex_buffer(0, scene.sky_vb.slice(..));
            pass.set_bind_group(1, scene.textures[0].current_frame(anim_time), &[]);
            pass.draw(0..sky_vert_count, 0..1);
        }

        // 1. Static & animated-texture level geometry (3D Frustum Culled per mesh AABB!)
        pass.set_vertex_buffer(0, scene.vertex_buffer.slice(..));
        for batch in &scene.batches {
            if let Some((bmin, bmax)) = batch.bounds {
                if !frustum.intersects_aabb(bmin, bmax) {
                    continue;
                }
            }
            let bg = scene.textures[batch.tex_idx].current_frame(anim_time);
            pass.set_bind_group(1, bg, &[]);
            pass.draw(batch.vertex_start..batch.vertex_start + batch.vertex_count, 0..1);
        }

        // 2. Live multi-clip morph-animated 3D .MON/.MLS creatures (frustum culled!)
        for mon in &scene.monsters {
            if !mon.alive {
                continue;
            }
            let mbmin = mon.position - Vec3::new(900.0, 200.0, 900.0);
            let mbmax = mon.position + Vec3::new(900.0, 1600.0, 900.0);
            if !frustum.intersects_aabb(mbmin, mbmax) {
                continue;
            }
            let clip = mon.active_clip();
            pass.set_vertex_buffer(0, clip.vertex_buffer.slice(..));
            for batch in &clip.batches {
                pass.set_bind_group(1, &clip.textures[batch.tex_idx], &[]);
                pass.draw(batch.vertex_start..batch.vertex_start + batch.vertex_count, 0..1);
            }
        }

        // 3. Textured 3D Doors, Subtle Loot Sparkles, Zone Portals & 3D Spell Projectiles
        if !scene.prop_batches.is_empty() {
            pass.set_vertex_buffer(0, scene.prop_vb.slice(..));
            for batch in &scene.prop_batches {
                let bg = scene.textures[batch.tex_idx].current_frame(anim_time);
                pass.set_bind_group(1, bg, &[]);
                pass.draw(batch.vertex_start..batch.vertex_start + batch.vertex_count, 0..1);
            }
        }

        // 4. Translucent Alpha-Blended Animated `.IFL` Water Surfaces (drawn after opaque world so underwater floors show through!)
        if !scene.water_batches.is_empty() {
            pass.set_pipeline(&self.water_pipeline);
            pass.set_bind_group(0, &self.camera_bind_group, &[]);
            pass.set_vertex_buffer(0, scene.vertex_buffer.slice(..));
            for batch in &scene.water_batches {
                if let Some((bmin, bmax)) = batch.bounds {
                    if !frustum.intersects_aabb(bmin, bmax) {
                        continue;
                    }
                }
                let bg = scene.textures[batch.tex_idx].current_frame(anim_time);
                pass.set_bind_group(1, bg, &[]);
                pass.draw(batch.vertex_start..batch.vertex_start + batch.vertex_count, 0..1);
            }
        }
    }
}

fn next_connected_zone(level_key: &str) -> (&'static str, &'static str) {
    let u = level_key.to_ascii_uppercase();
    if u.contains("MONASTERY1") {
        ("Upper Monastery", "MONASTERY2")
    } else if u.contains("MONASTERY2") {
        ("Monastery Road", "ARNIKA_ROAD")
    } else if u.contains("ARNIKA_ROAD") {
        ("Arnika City", "ARNIKA2")
    } else if u.contains("ARNIKA2") {
        ("Trynton Lower", "TRYNNIE1")
    } else if u.contains("TRYNNIE1") {
        ("Swamp", "SWAMP")
    } else if u.contains("SWAMP") {
        ("Rapax Castle Exterior", "RAPAXEXTERIOR")
    } else if u.contains("RAPAX") {
        ("Ascension Peak", "ASCENSION")
    } else {
        ("Lower Monastery", "MONASTERY1")
    }
}

fn push_colored_box(
    out: &mut Vec<WorldVertex>,
    center: Vec3,
    half: Vec3,
    color: [f32; 4],
) {
    let min = center - half;
    let max = center + half;
    let faces: [([Vec3; 4], Vec3); 6] = [
        // +Y top
        (
            [
                Vec3::new(min.x, max.y, min.z),
                Vec3::new(max.x, max.y, min.z),
                Vec3::new(max.x, max.y, max.z),
                Vec3::new(min.x, max.y, max.z),
            ],
            Vec3::Y,
        ),
        // -Y bottom
        (
            [
                Vec3::new(min.x, min.y, max.z),
                Vec3::new(max.x, min.y, max.z),
                Vec3::new(max.x, min.y, min.z),
                Vec3::new(min.x, min.y, min.z),
            ],
            -Vec3::Y,
        ),
        // +Z front
        (
            [
                Vec3::new(min.x, max.y, max.z),
                Vec3::new(max.x, max.y, max.z),
                Vec3::new(max.x, min.y, max.z),
                Vec3::new(min.x, min.y, max.z),
            ],
            Vec3::Z,
        ),
        // -Z back
        (
            [
                Vec3::new(max.x, max.y, min.z),
                Vec3::new(min.x, max.y, min.z),
                Vec3::new(min.x, min.y, min.z),
                Vec3::new(max.x, min.y, min.z),
            ],
            -Vec3::Z,
        ),
        // +X right
        (
            [
                Vec3::new(max.x, max.y, max.z),
                Vec3::new(max.x, max.y, min.z),
                Vec3::new(max.x, min.y, min.z),
                Vec3::new(max.x, min.y, max.z),
            ],
            Vec3::X,
        ),
        // -X left
        (
            [
                Vec3::new(min.x, max.y, min.z),
                Vec3::new(min.x, max.y, max.z),
                Vec3::new(min.x, min.y, max.z),
                Vec3::new(min.x, min.y, min.z),
            ],
            -Vec3::X,
        ),
    ];
    for (pts, n) in faces {
        let uvs = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
        let idx_order = [0usize, 1, 2, 0, 2, 3];
        for idx in idx_order {
            out.push(WorldVertex {
                pos: pts[idx].to_array(),
                normal: n.to_array(),
                uv: uvs[idx],
                color,
            });
        }
    }
}

fn sky_palette_for_hour(hours: f32) -> ([f32; 3], [f32; 3], Vec3) {
    let h = hours.rem_euclid(24.0);
    let sun_angle = ((h - 6.0) / 12.0) * std::f32::consts::PI;
    let sun_dir = Vec3::new(sun_angle.cos() * 0.75, sun_angle.sin().max(0.18), 0.45).normalize();
    if (5.5..8.5).contains(&h) {
        ([0.62, 0.42, 0.34], [0.16, 0.24, 0.44], sun_dir)
    } else if (8.5..17.5).contains(&h) {
        ([0.46, 0.62, 0.78], [0.14, 0.28, 0.56], sun_dir)
    } else if (17.5..20.5).contains(&h) {
        ([0.56, 0.28, 0.24], [0.14, 0.12, 0.30], sun_dir)
    } else {
        ([0.07, 0.09, 0.16], [0.02, 0.03, 0.08], Vec3::new(-0.4, 0.75, 0.5).normalize())
    }
}

fn rebuild_sky_dome(
    queue: &wgpu::Queue,
    scene: &mut GpuLevelScene,
    center: Vec3,
    horizon: [f32; 3],
    zenith: [f32; 3],
    sun_dir: Vec3,
) -> u32 {
    scene.sky_scratch.clear();
    let slices = 24usize;
    let rings = 6usize;
    let radius = 360_000.0f32;
    let mut ring_elev = [0.0f32; 7];
    for r in 0..=rings {
        ring_elev[r] = -0.10 + (r as f32 / rings as f32) * (std::f32::consts::FRAC_PI_2 + 0.10);
    }

    let sky_vert = |az: f32, el: f32| -> WorldVertex {
        let dir = Vec3::new(el.cos() * az.cos(), el.sin(), el.cos() * az.sin());
        let t = (el / std::f32::consts::FRAC_PI_2).clamp(0.0, 1.0);
        let sun_dot = dir.dot(sun_dir).max(0.0).powf(18.0);
        let col = [
            (horizon[0] * (1.0 - t) + zenith[0] * t + sun_dot * 0.55).min(1.0),
            (horizon[1] * (1.0 - t) + zenith[1] * t + sun_dot * 0.45).min(1.0),
            (horizon[2] * (1.0 - t) + zenith[2] * t + sun_dot * 0.22).min(1.0),
            1.0,
        ];
        WorldVertex {
            pos: (center + dir * radius).to_array(),
            normal: [0.0, 1.0, 0.0],
            uv: [0.5, 0.5],
            color: col,
        }
    };

    for r in 0..rings {
        let e0 = ring_elev[r];
        let e1 = ring_elev[r + 1];
        for s in 0..slices {
            let a0 = (s as f32 / slices as f32) * std::f32::consts::TAU;
            let a1 = ((s + 1) as f32 / slices as f32) * std::f32::consts::TAU;
            let v00 = sky_vert(a0, e0);
            let v10 = sky_vert(a1, e0);
            let v11 = sky_vert(a1, e1);
            let v01 = sky_vert(a0, e1);
            scene.sky_scratch.extend_from_slice(&[v00, v11, v10, v00, v01, v11]);
        }
    }

    if !scene.sky_scratch.is_empty() {
        queue.write_buffer(&scene.sky_vb, 0, bytemuck::cast_slice(&scene.sky_scratch));
    }
    scene.sky_scratch.len() as u32
}

fn transform_prop_vertex(mesh: &StMesh, local: [f32; 3], world_pos: Vec3, hinge_yaw: f32, slide: Vec3) -> Vec3 {
    let tf = mesh.transform;
    let scaled = Vec3::new(
        local[0] * tf.scale[0],
        local[1] * tf.scale[1],
        local[2] * tf.scale[2],
    );
    let axis = Vec3::from_array(tf.axis);
    let base_rot = if axis.length_squared() > 1e-5 && tf.angle_rad.abs() > 1e-5 {
        Quat::from_axis_angle(axis.normalize(), tf.angle_rad)
    } else {
        Quat::IDENTITY
    };
    let oriented = base_rot * scaled + Vec3::from_array(tf.translation);
    let swung = if hinge_yaw.abs() > 1e-4 {
        Quat::from_rotation_y(hinge_yaw) * oriented
    } else {
        oriented
    };
    world_pos + swung + slide
}

fn compute_embedded_prop_aabb(mesh: &StMesh, world_pos: Vec3) -> (Vec3, Vec3) {
    let mut bmin = Vec3::splat(f32::INFINITY);
    let mut bmax = Vec3::splat(f32::NEG_INFINITY);
    if let Some(f0) = mesh.frames.first() {
        for &v in f0 {
            let p = transform_prop_vertex(mesh, v, world_pos, 0.0, Vec3::ZERO);
            bmin = bmin.min(p);
            bmax = bmax.max(p);
        }
    }
    if !bmin.x.is_finite() {
        (world_pos - Vec3::splat(200.0), world_pos + Vec3::splat(200.0))
    } else {
        (bmin, bmax)
    }
}

fn rebuild_interactable_props(
    queue: &wgpu::Queue,
    scene: &mut GpuLevelScene,
    camera_pos: Vec3,
    anim_time: f32,
) {
    scene.prop_scratch.clear();
    scene.prop_batches.clear();
    let pulse = 0.80 + 0.20 * (anim_time * 3.0).sin();
    let bob = (anim_time * 2.6).sin() * 32.0;

    for (prop_i, prop) in scene.interactables.iter().enumerate() {
        let is_highlighted = scene.highlighted_prop_idx == Some(prop_i);
        // 1. REAL EMBEDDED .PVL 3D DOOR / SAFE / COFFIN LID STMesh!
        if let Some(em) = &prop.embedded_model {
            if let Some(verts) = em.mesh.frames.first() {
                let (hinge_yaw, slide) = match prop.kind {
                    InteractableKind::Door { .. } => (prop.open_progress * 1.48, Vec3::ZERO),
                    InteractableKind::Chest { .. } => {
                        (0.0, Vec3::new(prop.open_progress * 420.0, 0.0, 0.0))
                    }
                    _ => (0.0, Vec3::ZERO),
                };
                let vert_col = if is_highlighted {
                    [1.0, 0.96, 0.78 * pulse + 0.22, 1.0]
                } else {
                    [0.92, 0.90, 0.86, 1.0]
                };
                // Group polygons by texture slot so each material binds its exact TGA (wrought_gate.tga, metal1.tga, door_01.tga...)
                let mut by_tex: HashMap<usize, Vec<WorldVertex>> = HashMap::new();
                for poly in &em.mesh.polys {
                    let t_slot = em
                        .mat_to_tex
                        .get(poly.material_idx as usize)
                        .copied()
                        .unwrap_or(0);
                    let t_slot = if t_slot < scene.textures.len() { t_slot } else { 0 };
                    let mut wp = [Vec3::ZERO; 3];
                    let mut valid = true;
                    for k in 0..3 {
                        let vi = poly.verts[k] as usize;
                        if vi >= verts.len() {
                            valid = false;
                            break;
                        }
                        wp[k] = transform_prop_vertex(&em.mesh, verts[vi], prop.position, hinge_yaw, slide);
                    }
                    if !valid {
                        continue;
                    }
                    let normal = (wp[1] - wp[0]).cross(wp[2] - wp[0]).normalize_or_zero();
                    let n = if normal.length_squared() < 0.01 { Vec3::Y } else { normal };
                    let bucket = by_tex.entry(t_slot).or_default();
                    for k in 0..3 {
                        let uv = poly.uvs[k];
                        bucket.push(WorldVertex {
                            pos: wp[k].to_array(),
                            normal: n.to_array(),
                            uv: [uv[0], uv[1]],
                            color: vert_col,
                        });
                    }
                }
                let mut keys: Vec<usize> = by_tex.keys().copied().collect();
                keys.sort();
                for t_slot in keys {
                    if let Some(vs) = by_tex.remove(&t_slot) {
                        if vs.is_empty() {
                            continue;
                        }
                        let start = scene.prop_scratch.len() as u32;
                        scene.prop_scratch.extend(vs);
                        let end = scene.prop_scratch.len() as u32;
                        scene.prop_batches.push(DrawBatch {
                            tex_idx: t_slot,
                            vertex_start: start,
                            vertex_count: end - start,
                            bounds: None,
                        });
                    }
                }
                continue;
            }
        }

        // 2. Native .PVL chests (tiny sparkle only), fallback textured doors, switches & exit runes
        let start = scene.prop_scratch.len() as u32;
        let tex_idx = if prop.tex_idx < scene.textures.len() {
            prop.tex_idx
        } else {
            0
        };
        let mut used_tex = tex_idx;

        match prop.kind {
            InteractableKind::Chest { locked } => {
                if prop.has_native_mesh {
                    if !prop.opened {
                        used_tex = 0;
                        let gem_col = if locked {
                            [1.0, 0.56 * pulse, 0.20, 1.0]
                        } else {
                            [1.0, 0.88 * pulse, 0.35, 1.0]
                        };
                        push_colored_box(
                            &mut scene.prop_scratch,
                            prop.position + Vec3::new(0.0, 260.0 + bob * 0.5, 0.0),
                            Vec3::splat(26.0),
                            gem_col,
                        );
                    }
                } else {
                    let h = if prop.opened { 120.0 } else { 190.0 };
                    let tint = if prop.opened {
                        [0.55, 0.52, 0.48, 1.0]
                    } else {
                        [0.95, 0.92, 0.86, 1.0]
                    };
                    push_colored_box(
                        &mut scene.prop_scratch,
                        prop.position + Vec3::new(0.0, h * 0.5, 0.0),
                        Vec3::new(220.0, h * 0.5, 145.0),
                        tint,
                    );
                }
            }
            InteractableKind::Door { .. } => {
                if prop.open_progress < 0.95 {
                    let slide_x = prop.open_progress * 680.0;
                    push_colored_box(
                        &mut scene.prop_scratch,
                        prop.position + Vec3::new(slide_x, 480.0, 0.0),
                        Vec3::new(340.0, 480.0, 28.0),
                        [0.90, 0.88, 0.84, 1.0],
                    );
                }
            }
            InteractableKind::Switch => {
                let tint = if prop.opened {
                    [0.55, 0.92, 0.62, 1.0]
                } else {
                    [0.95, 0.88, 0.72, 1.0]
                };
                push_colored_box(
                    &mut scene.prop_scratch,
                    prop.position + Vec3::new(0.0, 220.0, 0.0),
                    Vec3::new(52.0, 220.0, 52.0),
                    tint,
                );
            }
            InteractableKind::ZonePortal { .. } => {
                // Sleek glowing threshold rune flush on the floor (replaces boxy cyan pillar!)
                used_tex = 0;
                push_colored_box(
                    &mut scene.prop_scratch,
                    prop.position + Vec3::new(0.0, 14.0, 0.0),
                    Vec3::new(280.0, 14.0, 280.0),
                    [0.24, 0.78 * pulse, 0.96 * pulse, 1.0],
                );
                push_colored_box(
                    &mut scene.prop_scratch,
                    prop.position + Vec3::new(0.0, 460.0 + bob, 0.0),
                    Vec3::splat(38.0),
                    [0.72, 0.96 * pulse, 1.0, 1.0],
                );
            }
            InteractableKind::SecretStash { discovered } => {
                if discovered && !prop.opened {
                    used_tex = 0;
                    // Shimmering gold-cyan secret cache sparkle visible once uncovered!
                    push_colored_box(
                        &mut scene.prop_scratch,
                        prop.position + Vec3::new(0.0, 22.0, 0.0),
                        Vec3::new(110.0, 22.0, 110.0),
                        [0.98 * pulse, 0.86 * pulse, 0.28, 1.0],
                    );
                    push_colored_box(
                        &mut scene.prop_scratch,
                        prop.position + Vec3::new(0.0, 170.0 + bob * 0.6, 0.0),
                        Vec3::splat(30.0),
                        [0.45, 0.98 * pulse, 0.96, 1.0],
                    );
                }
            }
        }

        let end = scene.prop_scratch.len() as u32;
        if end > start {
            scene.prop_batches.push(DrawBatch {
                tex_idx: used_tex,
                vertex_start: start,
                vertex_count: end - start,
                bounds: None,
            });
        }
    }

    // Active 3D spell projectile orbs + trailing spark + rising torch embers around warm .PVL lights!
    let proj_start = scene.prop_scratch.len() as u32;
    for proj in &scene.projectiles {
        let p = proj.start.lerp(proj.end, proj.progress);
        let trail = proj.start.lerp(proj.end, (proj.progress - 0.10).max(0.0));
        let burst = if proj.progress > 0.80 { 1.6 } else { 1.0 };
        let c = [proj.color[0], proj.color[1], proj.color[2], 1.0];
        push_colored_box(
            &mut scene.prop_scratch,
            p,
            Vec3::splat(130.0 * burst),
            c,
        );
        push_colored_box(
            &mut scene.prop_scratch,
            trail,
            Vec3::splat(70.0),
            [c[0] * 0.85, c[1] * 0.85, c[2] * 0.85, 1.0],
        );
    }

    // Animated rising torch ember sparks around up to 6 nearest warm .PVL lights
    let mut warm_lights: Vec<(f32, usize)> = scene
        .lights
        .iter()
        .enumerate()
        .filter(|(_, l)| l.range > 100.0 && l.color[0] > 0.35)
        .map(|(i, l)| (Vec3::from_array(l.position).distance_squared(camera_pos), i))
        .filter(|(d2, _)| *d2 < 12_000.0 * 12_000.0)
        .collect();
    warm_lights.sort_by(|a, b| a.0.total_cmp(&b.0));
    for (_, li) in warm_lights.into_iter().take(6) {
        let base = Vec3::from_array(scene.lights[li].position);
        for e in 0..3 {
            let phase = (anim_time * 0.75 + li as f32 * 0.37 + e as f32 * 0.33).fract();
            let sway_x = (anim_time * 3.1 + e as f32 * 2.1 + li as f32).sin() * 48.0;
            let sway_z = (anim_time * 2.7 + e as f32 * 1.9 + li as f32).cos() * 48.0;
            let ep = base + Vec3::new(sway_x, phase * 380.0 - 40.0, sway_z);
            let fade = (1.0 - phase).clamp(0.15, 1.0);
            push_colored_box(
                &mut scene.prop_scratch,
                ep,
                Vec3::splat(14.0 * fade),
                [1.0 * fade, 0.58 * fade, 0.16 * fade, 1.0],
            );
        }
    }

    // Pulsing crimson-gold Boss Aura plinth beneath living Named Boss Guardians,
    // and subtle emerald-gold plinth beneath Named 3D Hub NPCs!
    for mon in &scene.monsters {
        if mon.alive && mon.is_boss {
            push_colored_box(
                &mut scene.prop_scratch,
                mon.position + Vec3::new(0.0, 12.0, 0.0),
                Vec3::new(340.0, 12.0, 340.0),
                [0.98 * pulse, 0.24 * pulse, 0.14, 1.0],
            );
        } else if mon.alive && mon.npc_script.is_some() {
            push_colored_box(
                &mut scene.prop_scratch,
                mon.position + Vec3::new(0.0, 10.0, 0.0),
                Vec3::new(220.0, 10.0, 220.0),
                [0.24, 0.86 * pulse, 0.54 * pulse, 1.0],
            );
        }
    }

    let proj_end = scene.prop_scratch.len() as u32;
    if proj_end > proj_start {
        scene.prop_batches.push(DrawBatch {
            tex_idx: 0,
            vertex_start: proj_start,
            vertex_count: proj_end - proj_start,
            bounds: None,
        });
    }

    if !scene.prop_scratch.is_empty() {
        queue.write_buffer(&scene.prop_vb, 0, bytemuck::cast_slice(&scene.prop_scratch));
    }
}

fn snap_eye_to_ground(collider: &LevelCollider, raw: [f32; 3]) -> [f32; 3] {
    if let Some(gy) = collider.ground_height_at(raw[0], raw[2], raw[1] + 900.0) {
        [raw[0], gy + EYE_HEIGHT, raw[2]]
    } else {
        [raw[0], raw[1] + EYE_HEIGHT, raw[2]]
    }
}

fn resolve_monster_texture(vfs: &Wiz8Vfs, filename: &str) -> Option<String> {
    let clean = filename.trim();
    if clean.is_empty() || clean.eq_ignore_ascii_case("NoTexture") {
        return None;
    }
    let direct = format!("Data/Monsters/BITMAPS/{clean}");
    if vfs.exists(&direct) {
        if direct.to_ascii_uppercase().ends_with(".IFL") {
            let bytes = vfs.read(&direct).ok()?;
            let first = parse_ifl(&bytes).into_iter().next()?;
            return resolve_monster_texture(vfs, &first);
        }
        return Some(direct);
    }
    vfs.resolve_level_texture("Data/Monsters", clean)
}

/// Picks up to 6 iconic zone-appropriate `.MON` creatures and places them on authentic
/// Named Position Points and nearby `.WPT` waypoints so every zone feels alive!
fn choose_zone_monsters(
    level_key: &str,
    named_positions: &[PvlNamedPosition],
    wpt: Option<&WptGraph>,
) -> Vec<(&'static str, String, [f32; 3], f32, f32)> {
    let u = level_key.to_ascii_uppercase();
    let pool: &[&'static str] = if u.contains("MONASTERY") {
        &[
            "Data/Monsters/CRAB_IDLE.MON",
            "Data/Monsters/SPIDER_IDLE.MON",
            "Data/Monsters/HIGARDI_MALE_IDLE.MON",
            "Data/Monsters/ACID_VINE_IDLE.MON",
        ]
    } else if u.contains("ARNIKA") {
        &[
            "Data/Monsters/HIGARDI_MALE_IDLE.MON",
            "Data/Monsters/HIGARDI_FEMALE_IDLE.MON",
            "Data/Monsters/SAVANT_TROOPER_IDLE.MON",
            "Data/Monsters/ANDROID_IDLE.MON",
        ]
    } else if u.contains("TRYNNIE") {
        &[
            "Data/Monsters/TRYNNIE_NPC_IDLE.MON",
            "Data/Monsters/TRYNNIE_SHAMAN_IDLE.MON",
            "Data/Monsters/ACID_VINE_IDLE.MON",
        ]
    } else if u.contains("RAPAX") || u.contains("RIFT") {
        &[
            "Data/Monsters/RAPAX_MALE_IDLE.MON",
            "Data/Monsters/RAPAX_ARCHER_IDLE.MON",
            "Data/Monsters/GDEMON_IDLE.MON",
        ]
    } else if u.contains("CAMP") {
        &[
            "Data/Monsters/UMPANI_IDLE.MON",
            "Data/Monsters/UMPANI_GUARD_IDLE.MON",
        ]
    } else if u.contains("MARTEN") {
        &[
            "Data/Monsters/TRANG_IDLE.MON",
            "Data/Monsters/ACID_VINE_IDLE.MON",
        ]
    } else {
        &[
            "Data/Monsters/ACID_VINE_IDLE.MON",
            "Data/Monsters/SPIDER_IDLE.MON",
            "Data/Monsters/HIGARDI_MALE_IDLE.MON",
        ]
    };

    let mut out = Vec::new();
    // 1. Place creatures at matching Named Position Points (e.g., spiderman, location_roach, NP_GuardMon)
    for (i, np) in named_positions.iter().take(4).enumerate() {
        let low = np.name.to_ascii_lowercase();
        let mon = if low.contains("spider") {
            "Data/Monsters/SPIDER_IDLE.MON"
        } else if low.contains("roach") {
            "Data/Monsters/CRAB_IDLE.MON"
        } else if low.contains("guard") || low.contains("vi") {
            "Data/Monsters/HIGARDI_FEMALE_IDLE.MON"
        } else {
            pool[i % pool.len()]
        };
        out.push((mon, np.name.clone(), np.position, np.orientation[0], 1.0));
    }

    // 2. Also place 2 creatures along the early .WPT path near the player's starting view!
    if let Some(graph) = wpt {
        for &node_idx in &[2usize, 5usize] {
            if let Some(node) = graph.nodes.get(node_idx) {
                let mon = pool[out.len() % pool.len()];
                out.push((
                    mon,
                    format!("WPT#{node_idx}"),
                    node.position,
                    (node_idx as f32) * 1.1,
                    1.0,
                ));
            }
        }

        // 3. Place the zone's Iconic Named Boss Guardian on a dramatic mid-zone waypoint!
        let boss_spec: Option<(&'static str, &'static str, f32)> = if u.contains("MONASTERY1") {
            Some(("Data/Monsters/WATER_SCORP_IDLE.MON", "BOSS: Gregor", 1.28))
        } else if u.contains("ARNIKA") {
            Some(("Data/Monsters/SAVANT_TROOPER_IDLE.MON", "BOSS: Savant Commander", 1.26))
        } else if u.contains("SWAMP") {
            Some(("Data/Monsters/CROCODILE_IDLE.MON", "BOSS: Steelhide", 1.38))
        } else if u.contains("RAPAX") {
            Some(("Data/Monsters/GDEMON_IDLE.MON", "BOSS: Rapax Demon Templar", 1.32))
        } else if u.contains("ASCENSION") {
            Some(("Data/Monsters/SORCERESS_IDLE.MON", "BOSS: Nebdar", 1.25))
        } else {
            None
        };
        if let Some((b_mon, b_label, b_scale)) = boss_spec {
            if graph.nodes.len() > 3 {
                let b_idx = (graph.nodes.len() / 3).clamp(3, graph.nodes.len() - 1);
                let node = &graph.nodes[b_idx];
                out.push((b_mon, b_label.to_string(), node.position, 0.0, b_scale));
            }
        }
        // 4. Place iconic Named 3D Hub NPCs linked directly to their `.NSF` dialogue scripts!
        let hub_npcs: &[(&'static str, &'static str)] = if u.contains("ARNIKA") {
            &[
                ("Data/Monsters/HIGARDI_FEMALE_IDLE.MON", "NPC: He'Li|NPC_HELI.NSF"),
                ("Data/Monsters/HIGARDI_MALE_IDLE.MON", "NPC: Braffit|NPC_BRAFFIT.NSF"),
                ("Data/Monsters/HIGARDI_FEMALE_IDLE.MON", "NPC: Vi Domina|NPC_VIDOMINA.NSF"),
                ("Data/Monsters/HIGARDI_MALE_IDLE.MON", "NPC: Myles|NPC_MYLES.NSF"),
            ]
        } else if u.contains("TRYNNIE") {
            &[
                ("Data/Monsters/TRYNNIE_NPC_IDLE.MON", "NPC: Burz|NPC_BURZ.NSF"),
                ("Data/Monsters/TRYNNIE_SHAMAN_IDLE.MON", "NPC: Fuzzfas|NPC_FUZZFAS.NSF"),
                ("Data/Monsters/TRYNNIE_NPC_IDLE.MON", "NPC: Madras|NPC_MADRAS.NSF"),
            ]
        } else if u.contains("CAMP") {
            &[
                ("Data/Monsters/UMPANI_IDLE.MON", "NPC: Saxx|NPC_SAXX.NSF"),
                ("Data/Monsters/UMPANI_GUARD_IDLE.MON", "NPC: Sgt. Balbrak|NPC_BALBRAK.NSF"),
            ]
        } else if u.contains("MARTEN") {
            &[
                ("Data/Monsters/TRANG_IDLE.MON", "NPC: Z'Ant|NPC_ZANT.NSF"),
                ("Data/Monsters/TRANG_IDLE.MON", "NPC: Drazic|NPC_DRAZIC.NSF"),
            ]
        } else if u.contains("MONASTERY1") {
            &[
                ("Data/Monsters/TRYNNIE_NPC_IDLE.MON", "NPC: Burz|NPC_BURZ.NSF"),
            ]
        } else if u.contains("RAPAX") {
            &[
                ("Data/Monsters/HIGARDI_MALE_IDLE.MON", "NPC: Antone|NPC_ANTONE.NSF"),
            ]
        } else {
            &[]
        };
        if !hub_npcs.is_empty() && graph.nodes.len() > 4 {
            let n_nodes = graph.nodes.len();
            for (ni, &(npc_mon, npc_tag)) in hub_npcs.iter().enumerate() {
                let w_idx = (3 + ni * 3).min(n_nodes - 1);
                let node = &graph.nodes[w_idx];
                out.push((npc_mon, npc_tag.to_string(), node.position, 0.6 * ni as f32, 1.0));
            }
        }
    }
    out
}

fn create_depth_view(device: &wgpu::Device, width: u32, height: u32) -> wgpu::TextureView {
    let tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("world3d_depth"),
        size: wgpu::Extent3d {
            width: width.max(1),
            height: height.max(1),
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Depth32Float,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    });
    tex.create_view(&wgpu::TextureViewDescriptor::default())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frustum_culls_boxes_behind_camera() {
        let mut cam = FlyCamera::new([0.0, 500.0, 0.0]);
        cam.yaw = 0.0; // forward is +X
        cam.pitch = 0.0;
        let frustum = Frustum::from_view_proj(cam.view_proj(4.0 / 3.0));
        // Box directly ahead at +X = 2000 should be visible
        assert!(frustum.intersects_aabb(
            Vec3::new(1800.0, 300.0, -200.0),
            Vec3::new(2200.0, 700.0, 200.0)
        ));
        // Box directly behind camera at -X = -2000 should be culled
        assert!(!frustum.intersects_aabb(
            Vec3::new(-2200.0, 300.0, -200.0),
            Vec3::new(-1800.0, 700.0, 200.0)
        ));
    }
}
