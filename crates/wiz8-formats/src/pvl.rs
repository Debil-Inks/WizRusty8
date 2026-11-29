use crate::mon::{parse_st_mesh_at, StMesh};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum PvlError {
    #[error("PVL truncated at offset {offset} (needed {needed} bytes, total {total})")]
    Truncated {
        offset: usize,
        needed: usize,
        total: usize,
    },
    #[error("PVL sentinel mismatch at {context}: expected -1 (0xFFFFFFFF), got {got:#x}")]
    BadSentinel { context: &'static str, got: u32 },
    #[error("PVL invalid count {value} for {field}")]
    InvalidCount { field: &'static str, value: i32 },
}

#[derive(Debug, Clone)]
pub struct PvlMaterial {
    pub version: u8,
    pub name: String,
    pub texture_name: String,
    pub alt_texture_1: String,
    pub alt_texture_2: String,
}

impl PvlMaterial {
    /// Returns the first non-empty texture filename (following `FUN_004b8a70` fallback order).
    pub fn primary_texture(&self) -> Option<&str> {
        for cand in [&self.texture_name, &self.alt_texture_1, &self.alt_texture_2] {
            let s = cand.trim();
            if !s.is_empty() && !s.eq_ignore_ascii_case("NoTexture") {
                return Some(s);
            }
        }
        None
    }
}

#[derive(Debug, Clone)]
pub struct PvlMesh {
    pub flags_low: u8,
    pub has_vertex_alpha: bool,
    pub single_tex_idx: i32,
    pub single_mat_idx: i32,
    pub positions: Vec<[f32; 3]>,
    pub uvs: Vec<[f32; 2]>,
    pub vert_materials: Vec<i32>,
    pub poly_uv_indices: Vec<[i32; 3]>,
    pub poly_vert_indices: Vec<[i32; 3]>,
    pub poly_tex_indices: Vec<i32>,
    pub vert_normals: Vec<[f32; 3]>,
    pub vert_colors: Vec<[f32; 3]>,
    pub poly_planes: Vec<[f32; 4]>,
    pub vert_alphas: Vec<f32>,
}

#[derive(Debug, Clone)]
pub struct PvlNamedPosition {
    pub name: String,
    pub position: [f32; 3],
    pub orientation: [f32; 4],
}

#[derive(Debug, Clone)]
pub struct PvlLight {
    pub version: i16,
    pub kind: u8,
    pub flags: u8,
    pub position: [f32; 3],
    pub color: [f32; 3],
    pub range: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PvlPropKind {
    Door,
    Container,
    Switch,
}

#[derive(Debug, Clone)]
pub struct PvlProp {
    pub name: String,
    pub kind: PvlPropKind,
    pub position: [f32; 3],
    /// Original embedded 3D `STMesh` door/safe/coffin model parsed straight from the `.PVL` prop record!
    pub embedded_mesh: Option<StMesh>,
}

#[derive(Debug, Clone)]
pub struct PvlLevel {
    pub root_instance_count: u32,
    pub materials: Vec<PvlMaterial>,
    pub meshes: Vec<PvlMesh>,
    pub mesh_section_end: usize,
    pub lights: Vec<PvlLight>,
    pub named_positions: Vec<PvlNamedPosition>,
    pub props: Vec<PvlProp>,
}

struct Cursor<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Cursor<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self { data, pos: 0 }
    }

    fn take(&mut self, n: usize) -> Result<&'a [u8], PvlError> {
        if self.pos + n > self.data.len() {
            return Err(PvlError::Truncated {
                offset: self.pos,
                needed: n,
                total: self.data.len(),
            });
        }
        let s = &self.data[self.pos..self.pos + n];
        self.pos += n;
        Ok(s)
    }

    fn read_u16(&mut self) -> Result<u16, PvlError> {
        Ok(u16::from_le_bytes(self.take(2)?.try_into().unwrap()))
    }

    fn read_u32(&mut self) -> Result<u32, PvlError> {
        Ok(u32::from_le_bytes(self.take(4)?.try_into().unwrap()))
    }

    fn read_i32(&mut self) -> Result<i32, PvlError> {
        Ok(i32::from_le_bytes(self.take(4)?.try_into().unwrap()))
    }

    fn read_vec3_f32(&mut self, count: usize) -> Result<Vec<[f32; 3]>, PvlError> {
        let bytes = self.take(count * 12)?;
        let mut out = Vec::with_capacity(count);
        for chunk in bytes.chunks_exact(12) {
            out.push([
                f32::from_le_bytes(chunk[0..4].try_into().unwrap()),
                f32::from_le_bytes(chunk[4..8].try_into().unwrap()),
                f32::from_le_bytes(chunk[8..12].try_into().unwrap()),
            ]);
        }
        Ok(out)
    }

    fn read_vec2_f32(&mut self, count: usize) -> Result<Vec<[f32; 2]>, PvlError> {
        let bytes = self.take(count * 8)?;
        let mut out = Vec::with_capacity(count);
        for chunk in bytes.chunks_exact(8) {
            out.push([
                f32::from_le_bytes(chunk[0..4].try_into().unwrap()),
                f32::from_le_bytes(chunk[4..8].try_into().unwrap()),
            ]);
        }
        Ok(out)
    }

    fn read_vec4_f32(&mut self, count: usize) -> Result<Vec<[f32; 4]>, PvlError> {
        let bytes = self.take(count * 16)?;
        let mut out = Vec::with_capacity(count);
        for chunk in bytes.chunks_exact(16) {
            out.push([
                f32::from_le_bytes(chunk[0..4].try_into().unwrap()),
                f32::from_le_bytes(chunk[4..8].try_into().unwrap()),
                f32::from_le_bytes(chunk[8..12].try_into().unwrap()),
                f32::from_le_bytes(chunk[12..16].try_into().unwrap()),
            ]);
        }
        Ok(out)
    }

    fn read_vec3_i32(&mut self, count: usize) -> Result<Vec<[i32; 3]>, PvlError> {
        let bytes = self.take(count * 12)?;
        let mut out = Vec::with_capacity(count);
        for chunk in bytes.chunks_exact(12) {
            out.push([
                i32::from_le_bytes(chunk[0..4].try_into().unwrap()),
                i32::from_le_bytes(chunk[4..8].try_into().unwrap()),
                i32::from_le_bytes(chunk[8..12].try_into().unwrap()),
            ]);
        }
        Ok(out)
    }

    fn read_i32_vec(&mut self, count: usize) -> Result<Vec<i32>, PvlError> {
        let bytes = self.take(count * 4)?;
        let mut out = Vec::with_capacity(count);
        for chunk in bytes.chunks_exact(4) {
            out.push(i32::from_le_bytes(chunk.try_into().unwrap()));
        }
        Ok(out)
    }

    fn read_f32_vec(&mut self, count: usize) -> Result<Vec<f32>, PvlError> {
        let bytes = self.take(count * 4)?;
        let mut out = Vec::with_capacity(count);
        for chunk in bytes.chunks_exact(4) {
            out.push(f32::from_le_bytes(chunk.try_into().unwrap()));
        }
        Ok(out)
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

fn check_count(value: i32, field: &'static str) -> Result<usize, PvlError> {
    if value < 0 {
        return Err(PvlError::InvalidCount { field, value });
    }
    Ok(value as usize)
}

impl PvlLevel {
    /// Parses the material table and all 3D meshes from a Wizardry 8 `.PVL` file,
    /// matching `FUN_00488240` (`NewReadMesh`), `FUN_00487e10`, and `FUN_0049e9a0` (`OctMeshModel::Read`).
    pub fn parse(data: &[u8]) -> Result<Self, PvlError> {
        let mut c = Cursor::new(data);
        let mesh_count = c.read_u32()? as usize;
        let root_instance_count = c.read_u32()?;
        let mat_count = c.read_u16()? as usize;

        let mut materials = Vec::with_capacity(mat_count);
        if mat_count > 0 {
            // Peek version byte of first material record (matches FUN_00487e10)
            if c.pos >= data.len() {
                return Err(PvlError::Truncated {
                    offset: c.pos,
                    needed: 1,
                    total: data.len(),
                });
            }
            let first_ver = data[c.pos];
            let record_size = if first_ver < 4 { 0x11a } else { 0x12a };
            for _ in 0..mat_count {
                let rec = c.take(record_size)?;
                let version = rec[0];
                let name = read_cstr(&rec[1..0x29]);
                let texture_name = read_cstr(&rec[0x29..0x51]);
                let alt_texture_1 = read_cstr(&rec[0x51..0x79]);
                let alt_texture_2 = read_cstr(&rec[0x79..0xa1]);
                materials.push(PvlMaterial {
                    version,
                    name,
                    texture_name,
                    alt_texture_1,
                    alt_texture_2,
                });
            }
        }

        let mat_term = c.read_u32()?;
        if mat_term != 0xffff_ffff {
            return Err(PvlError::BadSentinel {
                context: "material_list_end",
                got: mat_term,
            });
        }

        let mut meshes = Vec::with_capacity(mesh_count);
        for _ in 0..mesh_count {
            let flags_word = c.read_u32()?;
            let flags_low = (flags_word & 0xff) as u8;
            let has_vertex_alpha = ((flags_word >> 8) & 0xff) != 0;

            let num_verts = check_count(c.read_i32()?, "num_verts")?;
            let num_uvs = check_count(c.read_i32()?, "num_uvs")?;
            let num_polys = check_count(c.read_i32()?, "num_polys")?;
            let single_tex_idx = c.read_i32()?;
            let _reserved_idx = c.read_i32()?;
            let single_mat_idx = c.read_i32()?;

            let positions = c.read_vec3_f32(num_verts)?;
            let uvs = c.read_vec2_f32(num_uvs)?;
            let vert_materials = if single_mat_idx < 0 {
                c.read_i32_vec(num_verts)?
            } else {
                Vec::new()
            };
            let poly_uv_indices = c.read_vec3_i32(num_polys)?;
            let poly_vert_indices = c.read_vec3_i32(num_polys)?;
            let poly_tex_indices = c.read_i32_vec(num_polys)?;
            let vert_normals = c.read_vec3_f32(num_verts)?;
            let vert_colors = c.read_vec3_f32(num_verts)?;
            let poly_planes = c.read_vec4_f32(num_polys)?;
            let vert_alphas = if has_vertex_alpha {
                c.read_f32_vec(num_verts)?
            } else {
                Vec::new()
            };

            let mesh_term = c.read_u32()?;
            if mesh_term != 0xffff_ffff {
                return Err(PvlError::BadSentinel {
                    context: "mesh_end",
                    got: mesh_term,
                });
            }

            meshes.push(PvlMesh {
                flags_low,
                has_vertex_alpha,
                single_tex_idx,
                single_mat_idx,
                positions,
                uvs,
                vert_materials,
                poly_uv_indices,
                poly_vert_indices,
                poly_tex_indices,
                vert_normals,
                vert_colors,
                poly_planes,
                vert_alphas,
            });
        }

        let end_term = c.read_u32()?;
        if end_term != 0xffff_ffff {
            return Err(PvlError::BadSentinel {
                context: "all_meshes_end",
                got: end_term,
            });
        }

        let mesh_section_end = c.pos;
        let lights = parse_lights_prefix(data, mesh_section_end);
        let named_positions = scan_named_positions(data, mesh_section_end);
        let props = scan_placed_props(data, mesh_section_end);

        Ok(Self {
            root_instance_count,
            materials,
            meshes,
            mesh_section_end,
            lights,
            named_positions,
            props,
        })
    }

    pub fn total_triangles(&self) -> usize {
        self.meshes.iter().map(|m| m.poly_vert_indices.len()).sum()
    }

    pub fn total_vertices(&self) -> usize {
        self.meshes.iter().map(|m| m.positions.len()).sum()
    }

    /// Computes axis-aligned bounding box `(min, max)` across all finite vertex positions.
    pub fn bounds(&self) -> Option<([f32; 3], [f32; 3])> {
        let mut min = [f32::INFINITY; 3];
        let mut max = [f32::NEG_INFINITY; 3];
        let mut any = false;
        for m in &self.meshes {
            for p in &m.positions {
                if !p[0].is_finite() || !p[1].is_finite() || !p[2].is_finite() {
                    continue;
                }
                any = true;
                for k in 0..3 {
                    min[k] = min[k].min(p[k]);
                    max[k] = max[k].max(p[k]);
                }
            }
        }
        any.then_some((min, max))
    }

    /// Computes median-ish vertex centroid (using mesh centers) for a clean initial camera placement.
    pub fn suggested_spawn(&self) -> [f32; 3] {
        let mut xs = Vec::new();
        let mut ys = Vec::new();
        let mut zs = Vec::new();
        for m in &self.meshes {
            if m.positions.is_empty() {
                continue;
            }
            let p = m.positions[0];
            if p[0].is_finite() && p[1].is_finite() && p[2].is_finite() {
                xs.push(p[0]);
                ys.push(p[1]);
                zs.push(p[2]);
            }
        }
        if xs.is_empty() {
            return [0.0, 0.0, 0.0];
        }
        xs.sort_by(|a, b| a.total_cmp(b));
        ys.sort_by(|a, b| a.total_cmp(b));
        zs.sort_by(|a, b| a.total_cmp(b));
        let mid = xs.len() / 2;
        [xs[mid], ys[mid] + 400.0, zs[mid]]
    }
}

/// Parses static/dynamic light headers immediately following `mesh_section_end` (`FUN_004bbad0`).
fn parse_lights_prefix(data: &[u8], start: usize) -> Vec<PvlLight> {
    let mut out = Vec::new();
    if start + 2 > data.len() {
        return out;
    }
    let count = i16::from_le_bytes(data[start..start + 2].try_into().unwrap());
    if count <= 0 || count > 2000 {
        return out;
    }
    let mut o = start + 2;
    for _ in 0..count {
        if o + 0x28 > data.len() {
            break;
        }
        let version = i16::from_le_bytes(data[o..o + 2].try_into().unwrap());
        let kind = data[o + 2];
        let flags = data[o + 4];
        let px = f32::from_le_bytes(data[o + 8..o + 12].try_into().unwrap()) * 500.0;
        let py = f32::from_le_bytes(data[o + 12..o + 16].try_into().unwrap()) * 500.0;
        let pz = f32::from_le_bytes(data[o + 16..o + 20].try_into().unwrap()) * 500.0;
        let r = f32::from_le_bytes(data[o + 20..o + 24].try_into().unwrap());
        let g = f32::from_le_bytes(data[o + 24..o + 28].try_into().unwrap());
        let b = f32::from_le_bytes(data[o + 28..o + 32].try_into().unwrap());
        let range = f32::from_le_bytes(data[o + 36..o + 40].try_into().unwrap()) * 500.0;
        o += 0x28;
        if version >= 2 {
            // 20-byte light name
            if o + 0x14 > data.len() {
                break;
            }
            o += 0x14;
            if (flags & 2) != 0 {
                // Animated light block (15 * 4 = 60 bytes; may also have an optional path)
                if o + 60 > data.len() {
                    break;
                }
                let anim_flags = data[o];
                o += 60;
                if (anim_flags & 0x10) != 0 {
                    // Variable-length motion path; stop sequential light scan safely
                    break;
                }
            }
        }
        if px.is_finite() && py.is_finite() && pz.is_finite() {
            out.push(PvlLight {
                version,
                kind,
                flags,
                position: [px, py, pz],
                color: [r.clamp(0.0, 2.0), g.clamp(0.0, 2.0), b.clamp(0.0, 2.0)],
                range: range.abs().min(200_000.0),
            });
        }
    }
    out
}

/// Scans the trailing `.PVL` sections for the `-1`-delimited Named Position Points block
/// matching `FUN_004bdc90` (157 bytes per entry: `version==1`, 128-byte name, 3 floats * 500, 4 floats).
fn scan_named_positions(data: &[u8], start: usize) -> Vec<PvlNamedPosition> {
    let scan_from = start.max(data.len().saturating_sub(450_000));
    if scan_from + 16 >= data.len() {
        return Vec::new();
    }
    for k in scan_from..=(data.len() - 16) {
        if i32::from_le_bytes(data[k..k + 4].try_into().unwrap()) != -1 {
            continue;
        }
        let cnt = i32::from_le_bytes(data[k + 4..k + 8].try_into().unwrap());
        if !(1..=300).contains(&cnt) {
            continue;
        }
        let end = k + 8 + (cnt as usize) * 157;
        if end + 4 > data.len() {
            continue;
        }
        if i32::from_le_bytes(data[end..end + 4].try_into().unwrap()) != -1 {
            continue;
        }
        let mut valid = true;
        for j in 0..(cnt as usize) {
            let po = k + 8 + j * 157;
            if data[po] != 1 || !(0x20..0x7f).contains(&data[po + 1]) {
                valid = false;
                break;
            }
        }
        if !valid {
            continue;
        }
        let mut out = Vec::with_capacity(cnt as usize);
        for j in 0..(cnt as usize) {
            let po = k + 8 + j * 157;
            let name = read_cstr(&data[po + 1..po + 129]);
            let x = f32::from_le_bytes(data[po + 129..po + 133].try_into().unwrap()) * 500.0;
            let y = f32::from_le_bytes(data[po + 133..po + 137].try_into().unwrap()) * 500.0;
            let z = f32::from_le_bytes(data[po + 137..po + 141].try_into().unwrap()) * 500.0;
            let o0 = f32::from_le_bytes(data[po + 141..po + 145].try_into().unwrap());
            let o1 = f32::from_le_bytes(data[po + 145..po + 149].try_into().unwrap());
            let o2 = f32::from_le_bytes(data[po + 149..po + 153].try_into().unwrap());
            let o3 = f32::from_le_bytes(data[po + 153..po + 157].try_into().unwrap());
            out.push(PvlNamedPosition {
                name,
                position: [x, y, z],
                orientation: [o0, o1, o2, o3],
            });
        }
        return out;
    }
    Vec::new()
}

/// Scans the trailing `.PVL` prop/trigger sections for authentic placed doors, safes,
/// gates, coffins, chests, and levers (`pos: [f32; 3] * 500`, `u32 == 1`, null-terminated ASCII name).
fn scan_placed_props(data: &[u8], start: usize) -> Vec<PvlProp> {
    if start + 24 >= data.len() {
        return Vec::new();
    }
    let mut out = Vec::new();
    let mut seen_names = std::collections::HashSet::new();
    let mut i = start.max(16);
    while i + 20 < data.len() {
        // Every real placed prop record has `u32 == 1` immediately before its ASCII name
        if data[i] == 1 && data[i + 1] == 0 && data[i + 2] == 0 && data[i + 3] == 0 {
            let name_start = i + 4;
            if (0x20..0x7f).contains(&data[name_start]) {
                let mut name_end = name_start;
                while name_end < data.len()
                    && name_end - name_start < 40
                    && (0x20..0x7f).contains(&data[name_end])
                {
                    name_end += 1;
                }
                if name_end < data.len() && data[name_end] == 0 && name_end - name_start >= 4 {
                    if let Ok(raw_name) = std::str::from_utf8(&data[name_start..name_end]) {
                        let clean = raw_name.trim();
                        let low = clean.to_ascii_lowercase();
                        let skip_ext = low.ends_with(".wav")
                            || low.ends_with(".tga")
                            || low.ends_with(".ifl")
                            || low.ends_with(".mon");
                        let kind = if skip_ext {
                            None
                        } else if low.contains("chest")
                            || low.contains("coffin")
                            || low.contains("safe")
                            || low.contains("vault")
                        {
                            Some(PvlPropKind::Container)
                        } else if low.contains("door") || low.contains("gate") {
                            Some(PvlPropKind::Door)
                        } else if low.contains("lever") || low.contains("switch") {
                            Some(PvlPropKind::Switch)
                        } else {
                            None
                        };

                        if let Some(kind) = kind {
                            let po = i - 12;
                            let x = f32::from_le_bytes(data[po..po + 4].try_into().unwrap()) * 500.0;
                            let y =
                                f32::from_le_bytes(data[po + 4..po + 8].try_into().unwrap()) * 500.0;
                            let z = f32::from_le_bytes(data[po + 8..po + 12].try_into().unwrap())
                                * 500.0;
                            let is_unit_scale =
                                (x - 500.0).abs() < 1.0 && (y - 500.0).abs() < 1.0 && (z - 500.0).abs() < 1.0;
                            if x.is_finite()
                                && y.is_finite()
                                && z.is_finite()
                                && !is_unit_scale
                                && x.abs() < 250_000.0
                                && y.abs() < 50_000.0
                                && z.abs() < 250_000.0
                                && (x.abs() > 250.0 || z.abs() > 250.0)
                                && seen_names.insert(clean.to_string())
                            {
                                // Scan immediately after the 64-byte prop name for its embedded STMesh 3D model!
                                let mut embedded_mesh = None;
                                let search_lo = (name_start + 64).min(data.len());
                                let search_hi = (name_start + 1200).min(data.len().saturating_sub(64));
                                for cand in search_lo..search_hi {
                                    // Fast filter: ver in 1..=4, flags <= 7
                                    let ver = i32::from_le_bytes(data[cand..cand + 4].try_into().unwrap());
                                    if !(1..=4).contains(&ver) {
                                        continue;
                                    }
                                    let nv = i32::from_le_bytes(data[cand + 4..cand + 8].try_into().unwrap());
                                    let np = i32::from_le_bytes(data[cand + 8..cand + 12].try_into().unwrap());
                                    if !(3..=2000).contains(&nv) || !(1..=4000).contains(&np) {
                                        continue;
                                    }
                                    if let Some((mesh, _)) = parse_st_mesh_at(data, cand, 15.0) {
                                        if !mesh.frames.is_empty() && !mesh.polys.is_empty() {
                                            embedded_mesh = Some(mesh);
                                            break;
                                        }
                                    }
                                }

                                out.push(PvlProp {
                                    name: clean.to_string(),
                                    kind,
                                    position: [x, y, z],
                                    embedded_mesh,
                                });
                            }
                            i = name_end + 1;
                            continue;
                        }
                    }
                }
            }
        }
        i += 1;
    }
    out
}
