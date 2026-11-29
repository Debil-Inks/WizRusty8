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
pub struct PvlLevel {
    pub root_instance_count: u32,
    pub materials: Vec<PvlMaterial>,
    pub meshes: Vec<PvlMesh>,
    pub mesh_section_end: usize,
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

        Ok(Self {
            root_instance_count,
            materials,
            meshes,
            mesh_section_end: c.pos,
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
