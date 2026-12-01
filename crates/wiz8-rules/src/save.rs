//! Clean-room binary save/load persistence (`W8RS` format v1) for `WizRusty8`.
//!
//! Saves and restores the entire party roster, attributes, XP, level, vitals,
//! equipped gear, backpack inventory, gold, active level, 3D camera pose, and
//! defeated/looted world flags without external serialization crates.

use crate::formation::FormationZone;
use crate::inventory::{Equipment, InventoryItem};
use crate::party::{Attributes, Character, Party};
use crate::professions::Profession;
use crate::races::{Gender, Race};
use crate::skills::Skills;
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

pub const SAVE_MAGIC: &[u8; 4] = b"W8RS";
pub const SAVE_VERSION: u32 = 6;
pub const NUM_SAVE_SLOTS: usize = 8;

/// Lightweight summary of a save slot for the Multi-Slot Save/Load Manager (`F8`).
#[derive(Debug, Clone)]
pub struct SaveSlotMeta {
    pub slot: usize,
    pub path: PathBuf,
    pub exists: bool,
    pub level_label: String,
    pub avg_level: u16,
    pub gold: u32,
    pub leader_name: String,
    pub facts_count: usize,
}

#[derive(Debug, Clone)]
pub struct SaveSnapshot {
    pub level_key: String,
    pub camera_pos: [f32; 3],
    pub camera_yaw: f32,
    pub camera_pitch: f32,
    pub walk_mode: bool,
    pub party: Party,
    pub defeated_actors: HashSet<String>,
    pub opened_chests: HashSet<String>,
    pub active_facts: HashSet<u32>,
    /// W8RS v5: Faction Diplomacy standings (`[Higardi, Trynnies, Umpani, T'Rang, Rapax]`).
    pub faction_scores: [i32; 5],
    /// W8RS v5: Unlocked/visited Dominus regions for Fast-Travel World Map (`M` / `W`).
    pub discovered_zones: HashSet<String>,
    /// W8RS v5: In-world Sky Dome time of day (`0.0..24.0`).
    pub sky_time_hours: f32,
}

impl SaveSnapshot {
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(2048);
        out.extend_from_slice(SAVE_MAGIC);
        put_u32(&mut out, SAVE_VERSION);

        put_str(&mut out, &self.level_key);
        for f in self.camera_pos {
            put_f32(&mut out, f);
        }
        put_f32(&mut out, self.camera_yaw);
        put_f32(&mut out, self.camera_pitch);
        out.push(if self.walk_mode { 1 } else { 0 });

        put_u32(&mut out, self.party.gold);
        put_u32(&mut out, self.party.members.len() as u32);
        for c in &self.party.members {
            put_str(&mut out, &c.name);
            out.push(c.race.index() as u8);
            out.push(match c.gender {
                Gender::Male => 0,
                Gender::Female => 1,
            });
            out.push(c.profession.index() as u8);
            put_u16(&mut out, c.level);
            put_u32(&mut out, c.xp);
            out.extend_from_slice(&[
                c.attributes.strength,
                c.attributes.intelligence,
                c.attributes.piety,
                c.attributes.vitality,
                c.attributes.dexterity,
                c.attributes.speed,
                c.attributes.senses,
            ]);
            put_u16(&mut out, c.bonus_points);
            put_u32(&mut out, c.portrait_variant as u32);
            put_i32(&mut out, c.hp);
            put_i32(&mut out, c.max_hp);
            put_i32(&mut out, c.stamina);
            put_i32(&mut out, c.max_stamina);
            put_i32(&mut out, c.sp);
            put_i32(&mut out, c.max_sp);
            put_opt_item(&mut out, c.equipment.weapon.as_ref());
            put_opt_item(&mut out, c.equipment.offhand.as_ref());
            put_opt_item(&mut out, c.equipment.torso.as_ref());
            put_opt_item(&mut out, c.equipment.head.as_ref());
            put_opt_item(&mut out, c.equipment.legs.as_ref());
            put_opt_item(&mut out, c.equipment.hands_feet.as_ref());
            put_opt_item(&mut out, c.equipment.accessory.as_ref());
            out.extend_from_slice(&c.skills.to_array());
            put_u16(&mut out, c.skill_points);
            out.push(c.formation as u8);
        }

        put_u32(&mut out, self.party.backpack.len() as u32);
        for it in &self.party.backpack {
            put_item(&mut out, it);
        }

        put_u32(&mut out, self.defeated_actors.len() as u32);
        for k in &self.defeated_actors {
            put_str(&mut out, k);
        }
        put_u32(&mut out, self.opened_chests.len() as u32);
        for k in &self.opened_chests {
            put_str(&mut out, k);
        }
        put_u32(&mut out, self.active_facts.len() as u32);
        for &fid in &self.active_facts {
            put_u32(&mut out, fid);
        }
        // W8RS v5: Faction standings, discovered zones & sky time of day
        for &sc in &self.faction_scores {
            put_i32(&mut out, sc);
        }
        put_u32(&mut out, self.discovered_zones.len() as u32);
        for z in &self.discovered_zones {
            put_str(&mut out, z);
        }
        put_f32(&mut out, self.sky_time_hours);
        // W8RS v6: Persistent Hub Bank Stash
        put_u32(&mut out, self.party.stash.len() as u32);
        for it in &self.party.stash {
            put_item(&mut out, it);
        }

        out
    }

    pub fn from_bytes(data: &[u8]) -> Result<Self, String> {
        let mut r = Reader { data, off: 0 };
        let magic = r.take(4)?;
        if magic != SAVE_MAGIC {
            return Err("Invalid save magic (expected W8RS)".to_string());
        }
        let ver = r.u32()?;
        if ver < 1 || ver > SAVE_VERSION {
            return Err(format!("Unsupported save version {ver}"));
        }

        let level_key = r.str()?;
        let camera_pos = [r.f32()?, r.f32()?, r.f32()?];
        let camera_yaw = r.f32()?;
        let camera_pitch = r.f32()?;
        let walk_mode = r.u8()? != 0;

        let gold = r.u32()?;
        let member_count = r.u32()? as usize;
        let mut members = Vec::with_capacity(member_count);
        for _ in 0..member_count {
            let name = r.str()?;
            let race_idx = r.u8()? as usize;
            let race = Race::ALL.get(race_idx).copied().unwrap_or(Race::Human);
            let gender = if r.u8()? == 0 {
                Gender::Male
            } else {
                Gender::Female
            };
            let prof_idx = r.u8()? as usize;
            let profession = Profession::ALL
                .get(prof_idx)
                .copied()
                .unwrap_or(Profession::Fighter);
            let level = r.u16()?;
            let xp = r.u32()?;
            let a = r.take(7)?;
            let attributes = Attributes::new(a[0], a[1], a[2], a[3], a[4], a[5], a[6]);
            let bonus_points = r.u16()?;
            let portrait_variant = r.u32()? as usize;
            let hp = r.i32()?;
            let max_hp = r.i32()?;
            let stamina = r.i32()?;
            let max_stamina = r.i32()?;
            let sp = r.i32()?;
            let max_sp = r.i32()?;
            let weapon = r.opt_item(ver)?;
            let offhand = r.opt_item(ver)?;
            let torso = r.opt_item(ver)?;
            let (head, legs, hands_feet, accessory) = if ver >= 4 {
                (
                    r.opt_item(ver)?,
                    r.opt_item(ver)?,
                    r.opt_item(ver)?,
                    r.opt_item(ver)?,
                )
            } else {
                (None, None, None, None)
            };
            let equipment = Equipment {
                weapon,
                offhand,
                head,
                torso,
                legs,
                hands_feet,
                accessory,
            };
            let (skills, skill_points) = if ver >= 3 {
                let s = r.take(8)?;
                let sk = Skills::from_array([s[0], s[1], s[2], s[3], s[4], s[5], s[6], s[7]]);
                let sp_pts = r.u16()?;
                (sk, sp_pts)
            } else {
                (Skills::for_profession(profession), 6)
            };
            let formation = if ver >= 4 {
                FormationZone::from_u8(r.u8()?)
            } else {
                FormationZone::default_for_profession(profession)
            };
            members.push(Character {
                name,
                race,
                gender,
                profession,
                level,
                xp,
                attributes,
                bonus_points,
                skills,
                skill_points,
                status: None,
                portrait_variant,
                hp,
                max_hp,
                stamina,
                max_stamina,
                sp,
                max_sp,
                equipment,
                formation,
            });
        }

        let bp_count = r.u32()? as usize;
        let mut backpack = Vec::with_capacity(bp_count);
        for _ in 0..bp_count {
            backpack.push(r.item(ver)?);
        }

        let def_count = r.u32()? as usize;
        let mut defeated_actors = HashSet::with_capacity(def_count);
        for _ in 0..def_count {
            defeated_actors.insert(r.str()?);
        }

        let ch_count = r.u32()? as usize;
        let mut opened_chests = HashSet::with_capacity(ch_count);
        for _ in 0..ch_count {
            opened_chests.insert(r.str()?);
        }

        let mut active_facts = HashSet::new();
        if ver >= 2 && r.off + 4 <= r.data.len() {
            let f_count = r.u32()? as usize;
            for _ in 0..f_count {
                active_facts.insert(r.u32()?);
            }
        }

        let mut faction_scores = [10, 5, 0, 0, -35];
        let mut discovered_zones = HashSet::new();
        let mut sky_time_hours = 10.5f32;
        if ver >= 5 && r.off + 20 <= r.data.len() {
            for slot in &mut faction_scores {
                *slot = r.i32()?;
            }
            let z_count = r.u32()? as usize;
            for _ in 0..z_count {
                discovered_zones.insert(r.str()?);
            }
            if r.off + 4 <= r.data.len() {
                sky_time_hours = r.f32()?;
            }
        }
        let mut stash = Vec::new();
        if ver >= 6 && r.off + 4 <= r.data.len() {
            let st_count = r.u32()? as usize;
            stash.reserve(st_count);
            for _ in 0..st_count {
                stash.push(r.item(ver)?);
            }
        }

        Ok(Self {
            level_key,
            camera_pos,
            camera_yaw,
            camera_pitch,
            walk_mode,
            party: Party {
                members,
                gold,
                backpack,
                stash,
            },
            defeated_actors,
            opened_chests,
            active_facts,
            faction_scores,
            discovered_zones,
            sky_time_hours,
        })
    }

    pub fn write_to_file(&self, path: &Path) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        fs::write(path, self.to_bytes()).map_err(|e| e.to_string())
    }

    pub fn read_from_file(path: &Path) -> Result<Self, String> {
        let bytes = fs::read(path).map_err(|e| e.to_string())?;
        Self::from_bytes(&bytes)
    }

    pub fn slot_path(slot: usize) -> PathBuf {
        PathBuf::from(format!("saves/slot{}.w8s", slot.clamp(1, NUM_SAVE_SLOTS)))
    }

    /// Scans `saves/slot1.w8s .. saves/slot8.w8s` and returns metadata for all 8 slots.
    pub fn list_slots() -> Vec<SaveSlotMeta> {
        let mut out = Vec::with_capacity(NUM_SAVE_SLOTS);
        for slot in 1..=NUM_SAVE_SLOTS {
            let path = Self::slot_path(slot);
            if let Ok(snap) = Self::read_from_file(&path) {
                let level_label = snap
                    .level_key
                    .rsplit('/')
                    .next()
                    .unwrap_or(&snap.level_key)
                    .trim_end_matches(".PVL")
                    .to_string();
                let total_lvl: u32 = snap.party.members.iter().map(|m| m.level as u32).sum();
                let avg_level = (total_lvl / snap.party.members.len().max(1) as u32).max(1) as u16;
                let leader_name = snap
                    .party
                    .members
                    .first()
                    .map(|m| m.name.clone())
                    .unwrap_or_else(|| "Party".to_string());
                out.push(SaveSlotMeta {
                    slot,
                    path,
                    exists: true,
                    level_label,
                    avg_level,
                    gold: snap.party.gold,
                    leader_name,
                    facts_count: snap.active_facts.len(),
                });
            } else {
                out.push(SaveSlotMeta {
                    slot,
                    path,
                    exists: false,
                    level_label: String::new(),
                    avg_level: 0,
                    gold: 0,
                    leader_name: String::new(),
                    facts_count: 0,
                });
            }
        }
        out
    }
}

fn put_u16(out: &mut Vec<u8>, v: u16) {
    out.extend_from_slice(&v.to_le_bytes());
}
fn put_u32(out: &mut Vec<u8>, v: u32) {
    out.extend_from_slice(&v.to_le_bytes());
}
fn put_i32(out: &mut Vec<u8>, v: i32) {
    out.extend_from_slice(&v.to_le_bytes());
}
fn put_f32(out: &mut Vec<u8>, v: f32) {
    out.extend_from_slice(&v.to_le_bytes());
}
fn put_str(out: &mut Vec<u8>, s: &str) {
    put_u16(out, s.len() as u16);
    out.extend_from_slice(s.as_bytes());
}
fn put_item(out: &mut Vec<u8>, it: &InventoryItem) {
    put_u32(out, it.item_id);
    put_str(out, &it.name);
    out.push(it.category);
    out.push(it.range);
    out.push(it.initiative as u8);
    out.push(it.to_hit as u8);
    out.push(it.min_damage);
    out.push(it.max_damage);
    out.push(it.armor_class as u8);
    put_u32(out, it.price);
    put_u16(out, it.weight_tenths);
}
fn put_opt_item(out: &mut Vec<u8>, opt: Option<&InventoryItem>) {
    match opt {
        Some(it) => {
            out.push(1);
            put_item(out, it);
        }
        None => out.push(0),
    }
}

struct Reader<'a> {
    data: &'a [u8],
    off: usize,
}
impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], String> {
        if self.off + n > self.data.len() {
            return Err("Unexpected EOF in save file".to_string());
        }
        let s = &self.data[self.off..self.off + n];
        self.off += n;
        Ok(s)
    }
    fn u8(&mut self) -> Result<u8, String> {
        Ok(self.take(1)?[0])
    }
    fn u16(&mut self) -> Result<u16, String> {
        Ok(u16::from_le_bytes(self.take(2)?.try_into().unwrap()))
    }
    fn u32(&mut self) -> Result<u32, String> {
        Ok(u32::from_le_bytes(self.take(4)?.try_into().unwrap()))
    }
    fn i32(&mut self) -> Result<i32, String> {
        Ok(i32::from_le_bytes(self.take(4)?.try_into().unwrap()))
    }
    fn f32(&mut self) -> Result<f32, String> {
        Ok(f32::from_le_bytes(self.take(4)?.try_into().unwrap()))
    }
    fn str(&mut self) -> Result<String, String> {
        let len = self.u16()? as usize;
        let bytes = self.take(len)?;
        Ok(String::from_utf8_lossy(bytes).into_owned())
    }
    fn item(&mut self, ver: u32) -> Result<InventoryItem, String> {
        let item_id = self.u32()?;
        let name = self.str()?;
        let category = self.u8()?;
        let (range, initiative, to_hit) = if ver >= 4 {
            (self.u8()?, self.u8()? as i8, self.u8()? as i8)
        } else {
            (0, 0, 0)
        };
        Ok(InventoryItem {
            item_id,
            name,
            category,
            range,
            initiative,
            to_hit,
            min_damage: self.u8()?,
            max_damage: self.u8()?,
            armor_class: self.u8()? as i8,
            price: self.u32()?,
            weight_tenths: self.u16()?,
        })
    }
    fn opt_item(&mut self, ver: u32) -> Result<Option<InventoryItem>, String> {
        if self.u8()? == 0 {
            Ok(None)
        } else {
            Ok(Some(self.item(ver)?))
        }
    }
}
