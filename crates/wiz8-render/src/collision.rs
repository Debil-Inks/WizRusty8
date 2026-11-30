use glam::Vec3;
use std::collections::HashMap;
use wiz8_formats::pvl::PvlLevel;

/// Verified Wizardry 8 scale is 500 world units = 1 meter (`_DAT_005ebc40`).
pub const EYE_HEIGHT: f32 = 825.0; // 1.65 m
pub const PLAYER_RADIUS: f32 = 240.0; // 0.48 m
pub const MAX_STEP_UP: f32 = 420.0; // 0.84 m
pub const GRAVITY: f32 = 4900.0; // 9.8 m/s^2
pub const JUMP_VELOCITY: f32 = 1750.0;

const CELL_SIZE: f32 = 1500.0; // 3 m spatial hash grid cell

#[derive(Clone, Copy)]
struct ColTri {
    v0: Vec3,
    v1: Vec3,
    v2: Vec3,
    normal: Vec3,
    min_y: f32,
    max_y: f32,
}

/// Fast 2D XZ spatial-grid triangle collider built from a `.PVL` level's meshes.
pub struct LevelCollider {
    tris: Vec<ColTri>,
    grid: HashMap<(i32, i32), Vec<u32>>,
    /// Large solid terrain triangles (e.g. wide seabed/swamp/beach floors spanning >64 grid cells)
    /// stored separately so they are never dropped from ground/wall collision.
    large_tris: Vec<u32>,
}

impl LevelCollider {
    pub fn build(level: &PvlLevel) -> Self {
        let est = level.total_triangles();
        let mut tris = Vec::with_capacity(est);
        let mut grid: HashMap<(i32, i32), Vec<u32>> = HashMap::new();
        let mut large_tris: Vec<u32> = Vec::new();

        for mesh in &level.meshes {
            // `flags_low == 0` = solid architectural walls & floors.
            // `flags_low == 1` = decorative meshes (foliage/water), EXCEPT horizontal walkable bridges (`Wood Bridge`).
            // `flags_low == 2` = helper/invisible collision volumes (`Clear`, `Energy Floor` in Trynton & Cosmic Circle).
            let floor_only_special = mesh.flags_low != 0;
            let nv = mesh.positions.len();
            for (pi, v_idx) in mesh.poly_vert_indices.iter().enumerate() {
                let raw_tex = mesh.poly_tex_indices.get(pi).copied().unwrap_or(mesh.single_tex_idx);
                let (mat_name, tex_name) = if raw_tex >= 0 {
                    level
                        .materials
                        .get(raw_tex as usize)
                        .map(|m| (m.name.as_str(), m.texture_name.as_str()))
                        .unwrap_or(("", ""))
                } else {
                    ("", "")
                };
                if floor_only_special {
                    if !is_walkable_special_floor(mesh.flags_low, mat_name, tex_name) {
                        continue;
                    }
                } else if is_pass_through_material(mat_name, tex_name) {
                    continue;
                }
                if v_idx.iter().any(|&i| i < 0 || (i as usize) >= nv) {
                    continue;
                }
                let v0 = Vec3::from_array(mesh.positions[v_idx[0] as usize]);
                let v1 = Vec3::from_array(mesh.positions[v_idx[1] as usize]);
                let v2 = Vec3::from_array(mesh.positions[v_idx[2] as usize]);
                if !v0.is_finite() || !v1.is_finite() || !v2.is_finite() {
                    continue;
                }
                let cross = (v1 - v0).cross(v2 - v0);
                let len_sq = cross.length_squared();
                if len_sq < 1e-4 {
                    continue;
                }
                let normal = cross / len_sq.sqrt();
                // Special `flags_low != 0` walkways (Energy Floor, Clear, Wood Bridge) are floors only, not walls
                if floor_only_special && normal.y.abs() < 0.55 {
                    continue;
                }
                let min_x = v0.x.min(v1.x).min(v2.x);
                let max_x = v0.x.max(v1.x).max(v2.x);
                let min_y = v0.y.min(v1.y).min(v2.y);
                let max_y = v0.y.max(v1.y).max(v2.y);
                let min_z = v0.z.min(v1.z).min(v2.z);
                let max_z = v0.z.max(v1.z).max(v2.z);

                let tri_id = tris.len() as u32;
                tris.push(ColTri {
                    v0,
                    v1,
                    v2,
                    normal,
                    min_y,
                    max_y,
                });

                let cx0 = (min_x / CELL_SIZE).floor() as i32;
                let cx1 = (max_x / CELL_SIZE).floor() as i32;
                let cz0 = (min_z / CELL_SIZE).floor() as i32;
                let cz1 = (max_z / CELL_SIZE).floor() as i32;
                let span_x = max_x - min_x;
                let span_z = max_z - min_z;
                // Guard against giant skybox/enclosure triangles, but keep real wide terrain/seabed floors!
                if span_x > 160_000.0 || span_z > 160_000.0 {
                    continue;
                }
                if (cx1 - cx0) * (cz1 - cz0) > 64 {
                    large_tris.push(tri_id);
                    continue;
                }
                for cx in cx0..=cx1 {
                    for cz in cz0..=cz1 {
                        grid.entry((cx, cz)).or_default().push(tri_id);
                    }
                }
            }
        }

        Self {
            tris,
            grid,
            large_tris,
        }
    }

    /// Finds the highest walkable floor triangle surface directly beneath `(x, max_y, z)`.
    /// Considers triangles with `|normal.y| >= 0.55` (up to ~56° slope, double-sided).
    pub fn ground_height_at(&self, x: f32, z: f32, max_y: f32) -> Option<f32> {
        let cx = (x / CELL_SIZE).floor() as i32;
        let cz = (z / CELL_SIZE).floor() as i32;

        let mut best_y = f32::NEG_INFINITY;
        if let Some(cell) = self.grid.get(&(cx, cz)) {
            for &tid in cell {
                let tri = &self.tris[tid as usize];
                if tri.normal.y.abs() < 0.55 || tri.min_y > max_y {
                    continue;
                }
                if let Some(hit_y) = vertical_ray_hit_tri(x, z, tri) {
                    if hit_y <= max_y && hit_y > best_y {
                        best_y = hit_y;
                    }
                }
            }
        }
        for &tid in &self.large_tris {
            let tri = &self.tris[tid as usize];
            if tri.normal.y.abs() < 0.55 || tri.min_y > max_y {
                continue;
            }
            if let Some(hit_y) = vertical_ray_hit_tri(x, z, tri) {
                if hit_y <= max_y && hit_y > best_y {
                    best_y = hit_y;
                }
            }
        }

        best_y.is_finite().then_some(best_y)
    }

    /// Resolves horizontal movement `(old_feet -> desired_feet)` against steep wall triangles
    /// using iterative closest-point pushout so the player slides smoothly along walls.
    pub fn slide_horizontal(&self, feet_pos: Vec3, desired_feet: Vec3, radius: f32) -> Vec3 {
        let mut pos = desired_feet;
        let body_min_y = pos.y + MAX_STEP_UP * 0.65;
        let body_max_y = pos.y + EYE_HEIGHT;
        let r_sq = radius * radius;

        let cx0 = ((pos.x - radius) / CELL_SIZE).floor() as i32;
        let cx1 = ((pos.x + radius) / CELL_SIZE).floor() as i32;
        let cz0 = ((pos.z - radius) / CELL_SIZE).floor() as i32;
        let cz1 = ((pos.z + radius) / CELL_SIZE).floor() as i32;

        // 2 iterations handles corners cleanly
        for _ in 0..2 {
            let center = Vec3::new(pos.x, (body_min_y + body_max_y) * 0.5, pos.z);
            let mut push_tri = |tid: u32| {
                let tri = &self.tris[tid as usize];
                if tri.normal.y.abs() >= 0.55
                    || tri.max_y < body_min_y
                    || tri.min_y > body_max_y
                {
                    return;
                }
                let closest = closest_point_on_triangle(center, tri.v0, tri.v1, tri.v2);
                let dx = pos.x - closest.x;
                let dz = pos.z - closest.z;
                let dist_sq = dx * dx + dz * dz;
                if dist_sq < r_sq && dist_sq > 1e-6 {
                    let dist = dist_sq.sqrt();
                    let push = radius - dist;
                    pos.x += (dx / dist) * push;
                    pos.z += (dz / dist) * push;
                }
            };
            for cx in cx0..=cx1 {
                for cz in cz0..=cz1 {
                    if let Some(cell) = self.grid.get(&(cx, cz)) {
                        for &tid in cell {
                            push_tri(tid);
                        }
                    }
                }
            }
            for &tid in &self.large_tris {
                push_tri(tid);
            }
        }

        // Prevent massive single-frame teleport on degenerate geometry
        let delta = Vec3::new(pos.x - feet_pos.x, 0.0, pos.z - feet_pos.z);
        if delta.length() > (desired_feet - feet_pos).length() + radius * 1.5 {
            feet_pos
        } else {
            pos
        }
    }
}

fn vertical_ray_hit_tri(x: f32, z: f32, tri: &ColTri) -> Option<f32> {
    let ax = tri.v0.x;
    let az = tri.v0.z;
    let bx = tri.v1.x - ax;
    let bz = tri.v1.z - az;
    let cx = tri.v2.x - ax;
    let cz = tri.v2.z - az;
    let det = bx * cz - bz * cx;
    if det.abs() < 1e-6 {
        return None;
    }
    let inv = 1.0 / det;
    let px = x - ax;
    let pz = z - az;
    let u = (px * cz - pz * cx) * inv;
    if !(-1e-4..=1.0001).contains(&u) {
        return None;
    }
    let v = (bx * pz - bz * px) * inv;
    if v < -1e-4 || u + v > 1.0001 {
        return None;
    }
    Some(tri.v0.y + u * (tri.v1.y - tri.v0.y) + v * (tri.v2.y - tri.v0.y))
}

fn closest_point_on_triangle(p: Vec3, a: Vec3, b: Vec3, c: Vec3) -> Vec3 {
    let ab = b - a;
    let ac = c - a;
    let ap = p - a;
    let d1 = ab.dot(ap);
    let d2 = ac.dot(ap);
    if d1 <= 0.0 && d2 <= 0.0 {
        return a;
    }
    let bp = p - b;
    let d3 = ab.dot(bp);
    let d4 = ac.dot(bp);
    if d3 >= 0.0 && d4 <= d3 {
        return b;
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        let v = d1 / (d1 - d3);
        return a + ab * v;
    }
    let cp = p - c;
    let d5 = ab.dot(cp);
    let d6 = ac.dot(cp);
    if d6 >= 0.0 && d5 <= d6 {
        return c;
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        let w = d2 / (d2 - d6);
        return a + ac * w;
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && (d4 - d3) >= 0.0 && (d5 - d6) >= 0.0 {
        let w = (d4 - d3) / ((d4 - d3) + (d5 - d6));
        return b + (c - b) * w;
    }
    let denom = 1.0 / (va + vb + vc);
    let v = vb * denom;
    let w = vc * denom;
    a + ab * v + ac * w
}

fn is_walkable_special_floor(flags_low: u8, mat_name: &str, tex_name: &str) -> bool {
    let m = mat_name.to_ascii_lowercase();
    let t = tex_name.to_ascii_lowercase();
    if flags_low == 2 {
        // Cosmic Circle `Energy Floor` & Upper Trynton `Clear` invisible collision floors
        m.contains("energy") || m.contains("clear") || m.contains("floor") || m.contains("bridge")
    } else if flags_low == 1 {
        // Rapax Rift slatted rope/wood bridges (`Wood Bridge/Wood Bridge_a.tga`)
        m.contains("bridge") || t.contains("bridge")
    } else {
        false
    }
}

fn is_pass_through_material(mat_name: &str, tex_name: &str) -> bool {
    let m = mat_name.to_ascii_lowercase();
    let t = tex_name.to_ascii_lowercase();
    // Solid terrain/stone/bridge floors (including underwater `CausticD.ifl`, `s_swampfloor.tga`,
    // `watersand/SC1_sandwater.tga`, `Stone tile/Stone_A.tga`, `Moss/moss.tga`) MUST remain solid!
    if m.contains("underwater")
        || m.contains("watersand")
        || m.contains("stone")
        || m.contains("tile")
        || m.contains("bridge")
        || m.contains("floor")
        || t.contains("caustic")
        || t.contains("swampfloor")
        || t.contains("sandwater")
    {
        return false;
    }
    t.ends_with("_a.tga")
        || t.contains("droopy")
        || t.contains("webs")
        || t.contains("weed")
        || t.contains("vine")
        || t.contains("water")
        || m.contains("web")
        || m.contains("vine")
        || m.contains("weed")
        || m == "water"
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;
    use wiz8_formats::pvl::PvlLevel;
    use wiz8_vfs::Wiz8Vfs;

    #[test]
    fn underwater_terrain_and_large_floors_have_collision() {
        let root = Path::new(r"E:\GOG Games\Wizardry 8");
        if !root.is_dir() {
            return;
        }
        let vfs = Wiz8Vfs::open(root).unwrap();

        // 1. MONASTERY1.PVL: every `.WPT` walkable node (including flooded `Moss/moss.tga` under `Slime-0000.ifl`!)
        //    AND `underwater/CausticD.ifl` solid floor polygons (flags_low == 0) must collide!
        let mon = PvlLevel::parse(&vfs.read("Levels/MONASTERY/MONASTERY1.PVL").unwrap()).unwrap();
        let mon_col = LevelCollider::build(&mon);
        let wpt = wiz8_formats::wpt::WptGraph::parse(
            &vfs.read("Levels/MONASTERY/MONASTERY1.WPT").unwrap(),
        )
        .unwrap();
        for (wi, node) in wpt.nodes.iter().enumerate().skip(1) {
            let p = node.position;
            let gh = mon_col.ground_height_at(p[0], p[2], p[1] + 500.0);
            assert!(
                gh.is_some(),
                "MONASTERY1 WPT#{wi} at ({:.0},{:.0},{:.0}) has no floor collision!",
                p[0],
                p[1],
                p[2]
            );
        }
        let mut checked_underwater = 0usize;
        for mesh in &mon.meshes {
            if mesh.flags_low != 0 {
                continue;
            }
            for (pi, v_idx) in mesh.poly_vert_indices.iter().enumerate() {
                let rt = mesh.poly_tex_indices.get(pi).copied().unwrap_or(mesh.single_tex_idx);
                if rt >= 0 {
                    if let Some(mat) = mon.materials.get(rt as usize) {
                        if mat.name.eq_ignore_ascii_case("underwater")
                            && v_idx.iter().all(|&i| i >= 0 && (i as usize) < mesh.positions.len())
                        {
                            let v0 = Vec3::from_array(mesh.positions[v_idx[0] as usize]);
                            let v1 = Vec3::from_array(mesh.positions[v_idx[1] as usize]);
                            let v2 = Vec3::from_array(mesh.positions[v_idx[2] as usize]);
                            let n = (v1 - v0).cross(v2 - v0).normalize_or_zero();
                            if n.y.abs() >= 0.55 {
                                let c = (v0 + v1 + v2) / 3.0;
                                let gh = mon_col.ground_height_at(c.x, c.z, c.y + 300.0);
                                assert!(
                                    gh.is_some(),
                                    "Missing collision on underwater terrain floor at {c:?}"
                                );
                                checked_underwater += 1;
                            }
                        }
                    }
                }
            }
        }
        assert!(checked_underwater > 0, "Expected underwater terrain floors in MONASTERY1.PVL");

        // 2. SWAMP.PVL: wide terrain triangles (>64 grid cells) must be retained in `large_tris`!
        let swamp = PvlLevel::parse(&vfs.read("Levels/SWAMP/SWAMP.PVL").unwrap()).unwrap();
        let swamp_col = LevelCollider::build(&swamp);
        assert!(
            !swamp_col.large_tris.is_empty(),
            "Expected wide SWAMP terrain triangles in large_tris"
        );

        // 3. All-34-level WPT floor coverage audit
        let mut total_wpts = 0usize;
        let mut missing_wpts = 0usize;
        for pvl_key in vfs.list("Levels/", Some(".PVL")) {
            let wpt_key = pvl_key.replace(".PVL", ".WPT");
            let Ok(wpt_bytes) = vfs.read(&wpt_key) else { continue; };
            let Ok(wpt) = wiz8_formats::wpt::WptGraph::parse(&wpt_bytes) else { continue; };
            let Ok(pvl_bytes) = vfs.read(&pvl_key) else { continue; };
            let Ok(pvl) = PvlLevel::parse(&pvl_bytes) else { continue; };
            let col = LevelCollider::build(&pvl);
            let mut lvl_miss = 0usize;
            let mut sample_mats = Vec::new();
            for node in wpt.nodes.iter().skip(1) {
                total_wpts += 1;
                let p = node.position;
                if col.ground_height_at(p[0], p[2], p[1] + 500.0).is_none() {
                    missing_wpts += 1;
                    lvl_miss += 1;
                    if sample_mats.len() < 4 {
                        for mesh in &pvl.meshes {
                            let nv = mesh.positions.len();
                            for (pi, vi) in mesh.poly_vert_indices.iter().enumerate() {
                                if vi.iter().any(|&i| i < 0 || (i as usize) >= nv) { continue; }
                                let v0 = Vec3::from_array(mesh.positions[vi[0] as usize]);
                                let v1 = Vec3::from_array(mesh.positions[vi[1] as usize]);
                                let v2 = Vec3::from_array(mesh.positions[vi[2] as usize]);
                                let n = (v1 - v0).cross(v2 - v0).normalize_or_zero();
                                if n.y.abs() < 0.55 { continue; }
                                let tri = ColTri { v0, v1, v2, normal: n, min_y: v0.y.min(v1.y).min(v2.y), max_y: v0.y.max(v1.y).max(v2.y) };
                                if let Some(hy) = vertical_ray_hit_tri(p[0], p[2], &tri) {
                                    if (hy - p[1]).abs() < 600.0 {
                                        let rt = mesh.poly_tex_indices.get(pi).copied().unwrap_or(mesh.single_tex_idx);
                                        let (mn, tn) = if rt >= 0 {
                                            pvl.materials.get(rt as usize).map(|m| (m.name.as_str(), m.texture_name.as_str())).unwrap_or(("?", "?"))
                                        } else { ("none", "none") };
                                        sample_mats.push(format!("fl={} {mn}/{tn}", mesh.flags_low));
                                        break;
                                    }
                                }
                            }
                        }
                    }
                }
            }
            if lvl_miss > 0 {
                eprintln!("AUDIT {pvl_key}: {lvl_miss}/{} WPT missing floor | samples={sample_mats:?}", wpt.nodes.len().saturating_sub(1));
            }
        }
        // All 34 levels: 5,354 / 5,358 WPT nodes have verified floor geometry (only 4 floating portal nodes have no PVL mesh)
        assert!(
            missing_wpts <= 4,
            "Too many WPT nodes missing floor collision ({missing_wpts}/{total_wpts})!"
        );
    }
}
