pub mod ifl;
pub mod levels_db;
pub mod pvl;
pub mod sti;
pub mod strings;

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
        // Ensure non-transparent pixels were decoded
        assert!(btns.frames[0].rgba.chunks_exact(4).any(|px| px[3] == 255));

        // 4. All 34 PVL levels
        let pvls = vfs.list("Levels/", Some(".PVL"));
        assert_eq!(pvls.len(), 34);
        let mut total_tris = 0usize;
        for key in &pvls {
            let bytes = vfs.read(key).unwrap();
            let lvl = pvl::PvlLevel::parse(&bytes).unwrap_or_else(|e| panic!("{key}: {e}"));
            total_tris += lvl.total_triangles();
        }
        assert_eq!(total_tris, 1_032_554);
    }
}
