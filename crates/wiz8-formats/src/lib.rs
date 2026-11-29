pub mod ifl;
pub mod levels_db;
pub mod mon;
pub mod pvl;
pub mod sti;
pub mod strings;
pub mod wpt;

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;
    use wiz8_vfs::Wiz8Vfs;

    #[test]
    fn parses_all_34_pvl_levels_and_core_assets() {
        let root = Path::new(r"E:\GOG Games\Wizardry 8");
        if !root.is_dir() {
            return;
        }
        let vfs = Wiz8Vfs::open(root).expect("mount VFS");

        // 1. StringData.DAT (with PATCH.001 overlay)
        let str_bytes = vfs.read("Data/Strings/StringData.DAT").unwrap();
        let table = strings::StringTable::parse(&str_bytes).unwrap();
        assert_eq!(table.strings.len(), 2412);
        assert_eq!(table.get(0), Some("Zoom In (ENTER)"));

        // 2. LEVELS.DBS
        let lvl_db_bytes = vfs.read("Data/Databases/LEVELS.DBS").unwrap();
        let lvl_db = levels_db::LevelsDb::parse(&lvl_db_bytes).unwrap();
        assert_eq!(lvl_db.entries.len(), 60);
        assert_eq!(lvl_db.entries[0].display_name, "Arnika");

        // 3. 16-bit RGB565 STI + 8-bit ETRLE STI (Main Menu)
        let bg = sti::StiImage::parse(&vfs.read("Data/Options/INTRO_BG_MENU.STI").unwrap()).unwrap();
        assert_eq!((bg.width, bg.height), (640, 480));
        assert_eq!(bg.frames.len(), 1);
        assert_eq!(bg.frames[0].rgba.len(), 640 * 480 * 4);

        let btns =
            sti::StiImage::parse(&vfs.read("Data/Options/INTROTEXT_NORMAL.STI").unwrap()).unwrap();
        assert_eq!(btns.frames.len(), 6);
        assert_eq!((btns.frames[0].width, btns.frames[0].height), (346, 44));
        assert!(btns.frames[0].rgba.chunks_exact(4).any(|px| px[3] == 255));

        // 4. All 34 PVL levels + Named Positions
        let pvls = vfs.list("Levels/", Some(".PVL"));
        assert_eq!(pvls.len(), 34);
        let mut total_tris = 0usize;
        let mut total_named_pos = 0usize;
        for key in &pvls {
            let bytes = vfs.read(key).unwrap();
            let lvl = pvl::PvlLevel::parse(&bytes).unwrap_or_else(|e| panic!("{key}: {e}"));
            total_tris += lvl.total_triangles();
            total_named_pos += lvl.named_positions.len();
        }
        assert_eq!(total_tris, 1_032_554);
        assert!(total_named_pos >= 180);

        // 5. All 35 WPT waypoint graphs
        let wpts = vfs.list("Levels/", Some(".WPT"));
        assert_eq!(wpts.len(), 35);
        for key in &wpts {
            let bytes = vfs.read(key).unwrap();
            let graph = wpt::WptGraph::parse(&bytes).unwrap_or_else(|e| panic!("{key}: {e}"));
            assert!(!graph.nodes.is_empty(), "{key} has no waypoint nodes");
        }

        // 6. Monster .MON & .MLS models
        let mls = mon::MlsManifest::parse(&vfs.read("Data/Monsters/ACID_VINE.MLS").unwrap());
        assert_eq!(mls.idle_mon.as_deref(), Some("acid_vine_idle"));
        let acid = mon::parse_mon(&vfs.read("Data/Monsters/ACID_VINE_IDLE.MON").unwrap()).unwrap();
        assert_eq!(acid.vertex_count(), 125);
        assert_eq!(acid.polys.len(), 241);
        assert_eq!(acid.frame_count(), 32);

        // Verify bulk parsing across MONSTERS.SLF
        let mons = vfs.list("Data/Monsters/", Some(".MON"));
        let mut parsed_mons = 0usize;
        for key in &mons {
            let bytes = vfs.read(key).unwrap();
            if bytes.is_empty() {
                continue;
            }
            if mon::parse_mon(&bytes).is_ok() {
                parsed_mons += 1;
            }
        }
        assert!(
            parsed_mons >= 1080,
            "expected >=1080 parsed MON files, got {parsed_mons}"
        );
    }
}
