use crate::pvl::PvlMaterial;
use thiserror::Error;

/// World scale constant (`_DAT_005ebc40` in `Wiz8.exe`): 1 meter = 500 world units.
pub const WIZ8_WORLD_SCALE: f32 = 500.0;

#[derive(Debug, Error)]
pub enum MonError {
    #[error("MON file is empty or too short ({0} bytes)")]
    TooShort(usize),
    #[error("Could not locate a valid STMesh payload inside MON file")]
    NoValidMesh,
}

#[derive(Debug, Clone, Copy)]
pub struct StPoly {
    pub verts: [u32; 3],
    pub uvs: [[f32; 2]; 3],
    pub material_idx: u32,
    pub flags: u8,
}

#[derive(Debug, Clone, Copy)]
pub struct StTransform {
    pub translation: [f32; 3],
    pub angle_rad: f32,
    pub axis: [f32; 3],
    pub scale: [f32; 3],
}

impl Default for StTransform {
    fn default() -> Self {
        Self {
            translation: [0.0; 3],
            angle_rad: 0.0,
            axis: [0.0, 1.0, 0.0],
            scale: [1.0, 1.0, 1.0],
        }
    }
}

#[derive(Debug, Clone)]
pub struct StMesh {
    pub version: i32,
    pub flags: u8,
    pub fps: f32,
    pub quant_scale: f32,
    pub transform: StTransform,
    /// Animation keyframes of vertex positions in Wizardry 8 world units (`frames.len() >= 1`).
    pub frames: Vec<Vec<[f32; 3]>>,
    pub polys: Vec<StPoly>,
    pub materials: Vec<PvlMaterial>,
}

impl StMesh {
    pub fn frame_count(&self) -> usize {
        self.frames.len()
    }

    pub fn vertex_count(&self) -> usize {
        self.frames.first().map(|f| f.len()).unwrap_or(0)
    }

    /// Computes axis-aligned bounding box of frame 0.
    pub fn bounds_frame0(&self) -> ([f32; 3], [f32; 3]) {
        let mut min = [f32::INFINITY; 3];
        let mut max = [f32::NEG_INFINITY; 3];
        if let Some(f0) = self.frames.first() {
            for p in f0 {
                for k in 0..3 {
                    min[k] = min[k].min(p[k]);
                    max[k] = max[k].max(p[k]);
                }
            }
        }
        if !min[0].is_finite() {
            return ([0.0; 3], [0.0; 3]);
        }
        (min, max)
    }
}

#[derive(Debug, Clone, Default)]
pub struct MlsManifest {
    pub scale_factor: f32,
    pub walk_radius: f32,
    pub movement_rate: f32,
    pub idle_mon: Option<String>,
    pub walk_mon: Option<String>,
    pub attack_mon: Option<String>,
    pub hit_mon: Option<String>,
    pub die_mon: Option<String>,
}

impl MlsManifest {
    pub fn parse(data: &[u8]) -> Self {
        let mut out = Self {
            scale_factor: 1.0,
            walk_radius: 1.5,
            movement_rate: 2.0,
            ..Default::default()
        };
        let text: String = data.iter().map(|&b| b as char).collect();
        for line in text.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                continue;
            }
            let mut parts = trimmed.split_whitespace();
            let Some(key) = parts.next() else {
                continue;
            };
            let Some(val) = parts.next() else {
                continue;
            };
            match key.to_ascii_uppercase().as_str() {
                "SCALEFACTOR" => {
                    if let Ok(v) = val.parse::<f32>() {
                        out.scale_factor = v;
                    }
                }
                "SCALERANGESTART" => {
                    if let Ok(v) = val.parse::<f32>() {
                        out.scale_factor = v;
                    }
                }
                "WALKRADIUS" => {
                    if let Ok(v) = val.parse::<f32>() {
                        out.walk_radius = v;
                    }
                }
                "MOVEMENTRATE" => {
                    if let Ok(v) = val.parse::<f32>() {
                        out.movement_rate = v;
                    }
                }
                "IDLE" => out.idle_mon = Some(val.to_string()),
                "WALK" => out.walk_mon = Some(val.to_string()),
                "ATTACK_CLOSE" | "ATTACK_SWING" | "ATTACK_MELEE" | "ATTACK_THRUST" => {
                    if out.attack_mon.is_none() {
                        out.attack_mon = Some(val.to_string());
                    }
                }
                "GET_HIT" | "PAIN" => {
                    if out.hit_mon.is_none() {
                        out.hit_mon = Some(val.to_string());
                    }
                }
                "DIE" | "DEATH" => {
                    if out.die_mon.is_none() {
                        out.die_mon = Some(val.to_string());
                    }
                }
                _ => {}
            }
        }
        out
    }
}

fn read_cstr(bytes: &[u8]) -> String {
    let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    bytes[..end]
        .iter()
        .map(|&b| b as char)
        .collect::<String>()
        .trim()
        .to_string()
}

fn read_u16(b: &[u8], o: usize) -> u16 {
    u16::from_le_bytes(b[o..o + 2].try_into().unwrap())
}
fn read_i16(b: &[u8], o: usize) -> i16 {
    i16::from_le_bytes(b[o..o + 2].try_into().unwrap())
}
fn read_u32(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes(b[o..o + 4].try_into().unwrap())
}
fn read_i32(b: &[u8], o: usize) -> i32 {
    i32::from_le_bytes(b[o..o + 4].try_into().unwrap())
}
fn read_f32(b: &[u8], o: usize) -> f32 {
    f32::from_le_bytes(b[o..o + 4].try_into().unwrap())
}

/// Attempts to parse a single `STMesh` (`FUN_00485c10` / `FUN_00487bd0`) starting at byte offset `start`.
/// Returns `(StMesh, end_offset)` if structurally valid.
pub fn parse_st_mesh_at(data: &[u8], start: usize, fps: f32) -> Option<(StMesh, usize)> {
    let mut o = start;
    if o + 13 > data.len() {
        return None;
    }
    let version = read_i32(data, o);
    o += 4;
    if !(1..=4).contains(&version) {
        return None;
    }
    let num_verts_i = read_i32(data, o);
    o += 4;
    let num_polys_i = read_i32(data, o);
    o += 4;
    if !(1..=50_000).contains(&num_verts_i) || !(1..=50_000).contains(&num_polys_i) {
        return None;
    }
    let num_verts = num_verts_i as usize;
    let num_polys = num_polys_i as usize;

    let flags = if version > 2 {
        let f = data[o];
        o += 1;
        f
    } else {
        0
    };
    if flags > 7 {
        return None;
    }

    // 40-byte local transform (pos[3], axis-angle[4], scale[3]) for version > 1 (`FUN_004896c0`)
    let mut transform = StTransform::default();
    if version > 1 {
        if o + 40 > data.len() {
            return None;
        }
        let tx = read_f32(data, o) * WIZ8_WORLD_SCALE;
        let ty = read_f32(data, o + 4) * WIZ8_WORLD_SCALE;
        let tz = read_f32(data, o + 8) * WIZ8_WORLD_SCALE;
        let angle_rad = read_f32(data, o + 12);
        let ax = read_f32(data, o + 16);
        let ay = read_f32(data, o + 20);
        let az = read_f32(data, o + 24);
        let sx = read_f32(data, o + 28);
        let sy = read_f32(data, o + 32);
        let sz = read_f32(data, o + 36);
        if tx.is_finite()
            && ty.is_finite()
            && tz.is_finite()
            && angle_rad.is_finite()
            && ax.is_finite()
            && ay.is_finite()
            && az.is_finite()
            && sx.is_finite()
            && sy.is_finite()
            && sz.is_finite()
        {
            transform = StTransform {
                translation: [tx, ty, tz],
                angle_rad,
                axis: [ax, ay, az],
                scale: [
                    if sx.abs() > 1e-4 { sx } else { 1.0 },
                    if sy.abs() > 1e-4 { sy } else { 1.0 },
                    if sz.abs() > 1e-4 { sz } else { 1.0 },
                ],
            };
        }
        o += 40;
    }

    // Extra vertex-pair table for version >= 4
    if version >= 4 {
        if o + 1 > data.len() {
            return None;
        }
        let extra = data[o] as usize;
        o += 1;
        if o + extra * 4 > data.len() {
            return None;
        }
        o += extra * 4;
    }

    let mut quant_scale = 1000.0_f32;
    let frames: Vec<Vec<[f32; 3]>>;

    if (flags & 1) == 0 {
        let bytes_needed = num_verts * 12;
        if o + bytes_needed > data.len() {
            return None;
        }
        let mut verts = Vec::with_capacity(num_verts);
        for v in 0..num_verts {
            let vo = o + v * 12;
            let x = read_f32(data, vo) * WIZ8_WORLD_SCALE;
            let y = read_f32(data, vo + 4) * WIZ8_WORLD_SCALE;
            let z = read_f32(data, vo + 8) * WIZ8_WORLD_SCALE;
            if !x.is_finite() || !y.is_finite() || !z.is_finite() {
                return None;
            }
            verts.push([x, y, z]);
        }
        o += bytes_needed;
        frames = vec![verts];
    } else {
        if o + 3 > data.len() {
            return None;
        }
        let anim_ver = data[o];
        o += 1;
        if !(1..=2).contains(&anim_ver) {
            return None;
        }
        let num_frames = read_u16(data, o) as usize;
        o += 2;
        if !(1..=2000).contains(&num_frames) {
            return None;
        }
        if anim_ver == 2 {
            if o + 4 > data.len() {
                return None;
            }
            quant_scale = read_f32(data, o);
            o += 4;
            if !quant_scale.is_finite() || quant_scale <= 0.0 || quant_scale > 1e7 {
                return None;
            }
        }
        let compressed = (flags & 2) != 0;
        let stride = if compressed { 6 } else { 12 };
        let total_bytes = num_frames.checked_mul(num_verts)?.checked_mul(stride)?;
        if o + total_bytes > data.len() {
            return None;
        }
        let scale = WIZ8_WORLD_SCALE / quant_scale;
        let mut out_frames = Vec::with_capacity(num_frames);
        for _ in 0..num_frames {
            let mut verts = Vec::with_capacity(num_verts);
            if compressed {
                for _ in 0..num_verts {
                    let x = (read_i16(data, o) as f32) * scale;
                    let y = (read_i16(data, o + 2) as f32) * scale;
                    let z = (read_i16(data, o + 4) as f32) * scale;
                    o += 6;
                    verts.push([x, y, z]);
                }
            } else {
                for _ in 0..num_verts {
                    let x = read_f32(data, o) * WIZ8_WORLD_SCALE;
                    let y = read_f32(data, o + 4) * WIZ8_WORLD_SCALE;
                    let z = read_f32(data, o + 8) * WIZ8_WORLD_SCALE;
                    o += 12;
                    verts.push([x, y, z]);
                }
            }
            out_frames.push(verts);
        }
        frames = out_frames;
    }

    let compact_polys = (flags & 4) != 0;
    let poly_stride = if compact_polys { 0x21 } else { 0x29 };
    let poly_bytes = num_polys.checked_mul(poly_stride)?;
    if o + poly_bytes > data.len() {
        return None;
    }

    let mut polys = Vec::with_capacity(num_polys);
    for _ in 0..num_polys {
        let (verts, uv_off, mat_idx, pflags) = if compact_polys {
            let v0 = read_u16(data, o) as u32;
            let v1 = read_u16(data, o + 2) as u32;
            let v2 = read_u16(data, o + 4) as u32;
            let mat = read_u16(data, o + 30) as u32;
            let fl = data[o + 32];
            ([v0, v1, v2], o + 6, mat, fl)
        } else {
            let v0 = read_u32(data, o);
            let v1 = read_u32(data, o + 4);
            let v2 = read_u32(data, o + 8);
            let mat = read_u32(data, o + 36);
            let fl = data[o + 40];
            ([v0, v1, v2], o + 12, mat, fl)
        };
        if verts[0] >= num_verts as u32
            || verts[1] >= num_verts as u32
            || verts[2] >= num_verts as u32
        {
            return None;
        }
        let uvs = [
            [read_f32(data, uv_off), read_f32(data, uv_off + 4)],
            [read_f32(data, uv_off + 8), read_f32(data, uv_off + 12)],
            [read_f32(data, uv_off + 16), read_f32(data, uv_off + 20)],
        ];
        polys.push(StPoly {
            verts,
            uvs,
            material_idx: mat_idx,
            flags: pflags,
        });
        o += poly_stride;
    }

    if o + 2 > data.len() {
        return None;
    }
    let mat_count = read_u16(data, o) as usize;
    o += 2;
    if !(1..=500).contains(&mat_count) {
        return None;
    }
    let mut materials = Vec::with_capacity(mat_count);
    for _ in 0..mat_count {
        if o + 1 > data.len() {
            return None;
        }
        let m_ver = data[o];
        if !(1..=8).contains(&m_ver) {
            return None;
        }
        let m_size = if m_ver < 4 { 0x11a } else { 0x12a };
        if o + m_size > data.len() {
            return None;
        }
        let rec = &data[o..o + m_size];
        materials.push(PvlMaterial {
            version: m_ver,
            name: read_cstr(&rec[1..0x29]),
            texture_name: read_cstr(&rec[0x29..0x51]),
            alt_texture_1: read_cstr(&rec[0x51..0x79]),
            alt_texture_2: read_cstr(&rec[0x79..0xa1]),
        });
        o += m_size;
    }

    Some((
        StMesh {
            version,
            flags,
            fps,
            quant_scale,
            transform,
            frames,
            polys,
            materials,
        },
        o,
    ))
}

/// Parses the primary 3D animated/static `STMesh` from a Wizardry 8 `.MON` model file.
/// Verified against 1,087/1,088 non-empty `.MON` files in `MONSTERS.SLF`.
pub fn parse_mon(data: &[u8]) -> Result<StMesh, MonError> {
    if data.len() < 32 {
        return Err(MonError::TooShort(data.len()));
    }
    // Extract FPS from AniCycle header if present (offset 10 when GrCycle header has no path/particles)
    let fps = if data[0] == 1 && data[1] == 0 && data[2] == 0 && data[3] >= 2 && data.len() >= 14 {
        let f = read_f32(data, 10);
        if f.is_finite() && (1.0..=120.0).contains(&f) {
            f
        } else {
            24.0
        }
    } else {
        24.0
    };

    let scan_limit = data.len().saturating_sub(30).min(16_384);
    let mut fallback: Option<StMesh> = None;

    for scan in 10..scan_limit {
        let v = read_i32(data, scan);
        if !(1..=4).contains(&v) {
            continue;
        }
        if let Some((mesh, end_off)) = parse_st_mesh_at(data, scan, fps) {
            if end_off == data.len() {
                return Ok(mesh);
            }
            if fallback.is_none() {
                fallback = Some(mesh);
            }
        }
    }

    fallback.ok_or(MonError::NoValidMesh)
}
