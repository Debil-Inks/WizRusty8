pub mod fact_db;
pub mod font;
pub mod ifl;
pub mod items_db;
pub mod levels_db;
pub mod mon;
pub mod monsters_db;
pub mod npc_db;
pub mod nsf;
pub mod pvl;
pub mod spells_db;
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

        // 4. All 34 PVL levels + Named Positions + Placed Props/Doors
        let pvls = vfs.list("Levels/", Some(".PVL"));
        assert_eq!(pvls.len(), 34);
        let mut total_tris = 0usize;
        let mut total_named_pos = 0usize;
        let mut total_props = 0usize;
        let mut total_prop_meshes = 0usize;
        for key in &pvls {
            let bytes = vfs.read(key).unwrap();
            let lvl = pvl::PvlLevel::parse(&bytes).unwrap_or_else(|e| panic!("{key}: {e}"));
            total_tris += lvl.total_triangles();
            total_named_pos += lvl.named_positions.len();
            total_props += lvl.props.len();
            total_prop_meshes += lvl.props.iter().filter(|p| p.embedded_mesh.is_some()).count();
        }
        assert_eq!(total_tris, 1_032_554);
        assert!(total_named_pos >= 180);
        assert!(total_props >= 80, "expected >=80 placed PVL props/doors, got {total_props}");
        assert!(
            total_prop_meshes >= 40,
            "expected >=40 embedded PVL 3D door/prop STMeshes, got {total_prop_meshes}"
        );

        // 5. All 35 WPT waypoint graphs (nodes + 14-byte corridor edges)
        let wpts = vfs.list("Levels/", Some(".WPT"));
        assert_eq!(wpts.len(), 35);
        let mut total_wpt_edges = 0usize;
        for key in &wpts {
            let bytes = vfs.read(key).unwrap();
            let graph = wpt::WptGraph::parse(&bytes).unwrap_or_else(|e| panic!("{key}: {e}"));
            assert!(!graph.nodes.is_empty(), "{key} has no waypoint nodes");
            total_wpt_edges += graph.edges.len();
        }
        assert!(
            total_wpt_edges > 10_000,
            "expected >10,000 parsed WPT edges, got {total_wpt_edges}"
        );

        // 6. Monster .MON & .MLS multi-clip models
        let mls = mon::MlsManifest::parse(&vfs.read("Data/Monsters/ACID_VINE.MLS").unwrap());
        assert_eq!(mls.idle_mon.as_deref(), Some("acid_vine_idle"));
        assert_eq!(mls.walk_mon.as_deref(), Some("acid_vine_walk"));
        assert_eq!(mls.attack_mon.as_deref(), Some("acid_vine_attack1"));
        let crab_mls = mon::MlsManifest::parse(&vfs.read("Data/Monsters/CRAB.MLS").unwrap());
        assert_eq!(crab_mls.idle_mon.as_deref(), Some("crab_idle"));
        assert_eq!(crab_mls.walk_mon.as_deref(), Some("crab_walk"));
        assert_eq!(crab_mls.attack_mon.as_deref(), Some("crab_attack01"));
        assert_eq!(crab_mls.hit_mon.as_deref(), Some("crab_pain"));
        assert_eq!(crab_mls.die_mon.as_deref(), Some("gib_03"));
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

        // 7. Milestone 3 & 10 core RPG databases (.DBS)
        let items = items_db::ItemsDb::parse(&vfs.read("Data/Databases/ITEMS.DBS").unwrap()).unwrap();
        assert_eq!(items.items.len(), 819);
        assert_eq!(items.items[0].name, "Dagger");
        assert_eq!(items.items[0].price, 15);
        assert_eq!(items.items[0].min_damage, 1);
        assert_eq!(items.items[0].max_damage, 4);
        assert_eq!(items.items[0].initiative, 4);
        assert_eq!(items.items[110].name, "Short Bow");
        assert_eq!(items.items[110].category, 3);
        assert_eq!(items.items[110].range, 3);
        assert_eq!(items.items[210].category, 8); // Steel Helm
        assert_eq!(items.items[335].category, 16); // Potion of Light Heal

        let spells =
            spells_db::SpellsDb::parse(&vfs.read("Data/Databases/SPELLTABLES.DBS").unwrap())
                .unwrap();
        assert_eq!(spells.spells.len(), 150);
        let fireball = spells
            .spells
            .iter()
            .find(|s| s.name == "Fireball")
            .expect("Fireball in SPELLTABLES.DBS");
        assert_eq!(fireball.level, 3);
        assert_eq!(fireball.sp_cost, 6);
        assert_eq!(fireball.realm, spells_db::SpellRealm::Fire);

        let monsters =
            monsters_db::MonstersDb::parse(&vfs.read("Data/Databases/MONSTERS.DBS").unwrap())
                .unwrap();
        assert_eq!(monsters.monsters.len(), 595);
        assert_eq!(monsters.monsters[0].name, "Lay Brother");
        assert_eq!(monsters.monsters[0].model_stem, "higardi_monk");
        assert_eq!(monsters.monsters[0].level, 8);
        assert_eq!(monsters.monsters[0].xp_value, 3619);
        assert_eq!(monsters.monsters[4].name, "Swarming Roach");
        assert_eq!(monsters.monsters[4].xp_value, 390);
        assert_eq!(monsters.monsters[414].name, "Gregor");
        assert_eq!(monsters.monsters[414].xp_value, 8061);
        assert_eq!(monsters.monsters[414].swings, 3);
        assert!(monsters.find_by_model_stem("Data/Monsters/SPIDER_SMALL_IDLE.MON").is_some());

        let npc_bytes = vfs.read("Data/Databases/NPC.DBS").unwrap();
        let npcs = npc_db::NpcDb::parse(&npc_bytes).unwrap();
        assert_eq!(npcs.npcs.len(), 146);
        assert_eq!(npcs.bytes_consumed, npc_bytes.len());

        let facts = fact_db::FactDb::parse(&vfs.read("Data/Databases/FACT.DBS").unwrap()).unwrap();
        assert_eq!(facts.facts.len(), 807);
        assert_eq!(facts.facts[0].name, "FACT_NONE");

        // 8. Sir-Tech .STI bitmap fonts
        let large_font =
            font::BitmapFont::parse(&vfs.read("Data/Fonts/LARGEFONT.STI").unwrap()).unwrap();
        assert_eq!(large_font.glyphs.len(), 93);
        assert!(large_font.glyph('A').is_some());
        assert!(large_font.glyph('9').is_some());

        let text_font =
            font::BitmapFont::parse(&vfs.read("Data/Fonts/WIZ_TEXT_FONT.STI").unwrap()).unwrap();
        assert!(text_font.glyphs.len() >= 93);
        assert!(text_font.measure_width("Wizardry 8") > 30.0);

        // 9. Milestone 4 NPC dialogue scripts (.NSF) & SOUND.SLF SFX
        let nsfs = vfs.list("Data/NPC SCRIPTS/", Some(".NSF"));
        assert_eq!(nsfs.len(), 165);
        let burz_bytes = vfs.read("Data/NPC SCRIPTS/NPC_BURZ.NSF").unwrap();
        let burz = nsf::NsfScript::parse("NPC_BURZ", &burz_bytes).unwrap();
        assert!(!burz.greetings.is_empty());
        let arnika = burz
            .topics
            .iter()
            .find(|t| t.keyword == "ARNIKA")
            .expect("ARNIKA topic in NPC_BURZ.NSF");
        assert!(
            arnika.reply.contains("Higardi"),
            "ARNIKA reply mismatch: {}",
            arnika.reply
        );
        assert!(vfs.exists("Data/Sound/MISC/GAINLEVEL.WAV"));
        assert!(vfs.exists("Data/Sound/COMBAT/ATTACK_SWORD_LARGE.WAV"));
    }
}
