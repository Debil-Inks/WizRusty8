# WizRusty8 — Wizardry 8 in Rust

Clean-room Rust engine reimplementation of **Wizardry 8** built directly against binary reverse-engineering evidence collected from the shipped GOG Windows release using **REA + Ghidra 12.2** (see [docs/re-ledger.md](docs/re-ledger.md)).

Original copyrighted game assets are **never** stored in this repository — the engine reads them directly from your local Wizardry 8 installation at runtime.

## Architecture (Workspace Crates)

- `crates/wiz8-vfs` — Layered Sir-Tech Library File (`.SLF` / `PATCH.001`) virtual filesystem (`Patches` > loose files > `DATA.SLF` / `LEVELS.SLF` / `MONSTERS.SLF`).
- `crates/wiz8-formats` — Verified binary parsers for:
  - `.STI` (`STCI` 16-bit RGB565 & 8-bit ETRLE sprites) and Sir-Tech `.STI` bitmap fonts (`LARGEFONT.STI`, `WIZ_TEXT_FONT.STI`)
  - `.PVL` 3D level geometry, materials, lights & Named Position Points (all 34/34 levels, 1,032,554 triangles)
  - `.WPT` walkable floor waypoint graphs (all 35/35 files)
  - `.MON` / `.MLS` morph-target animated 3D monster & prop models (1,087/1,088 non-empty models in `MONSTERS.SLF`)
  - `.IFL` animated texture frame lists, `StringData.DAT` (2,412 decrypted UTF-16LE strings)
  - Core `.DBS` RPG databases: `LEVELS.DBS` (60), `ITEMS.DBS` (819), `SPELLTABLES.DBS` (150), `MONSTERS.DBS` (595), `NPC.DBS` (146, byte-exact to EOF), and `FACT.DBS` (807).
- `crates/wiz8-rules` — Clean-room RPG rules engine: all 11 Races, 15 Professions (attribute minimums, gender eligibility, magic schools, HP/Stamina/SP formulas, racial resistances), bonus-point character builder, and 6-member Party management.
- `crates/wiz8-audio` — `rodio`-powered MP3 music & WAV SFX player streaming directly from the VFS.
- `crates/wiz8-render` — Hardware-accelerated `wgpu` renderer with:
  - 4:3 letterboxed 2D `.STI` UI + GPU-packed Sir-Tech `.STI` bitmap font atlas + transparent HUD overlay pass
  - 3D textured, pre-baked vertex-lit `.PVL` world pass with distance atmospheric fog & live animated `.IFL` textures (water, caustics, waterfalls)
  - Live morph-target animated `.MON` 3D creatures grounded at real level landmarks
  - Spatial-grid triangle collision (`collision.rs`) for grounded party-style walking, stairs/ramps, gravity, and wall sliding
- `crates/wiz8-app` — Main application (`wizardry8-redo`) featuring the authentic Main Menu + soundtrack, interactive 6-hero **Party Creation** screen (with real `.STI` portraits & `BACK.STI` art), classic right-edge party HUD, in-world RPG database browsers (`ITEMS.DBS`, `SPELLTABLES.DBS`, `MONSTERS.DBS`), and 3D exploration across all 34 levels.

## Quick Start

```powershell
# Run full asset & database verification against your GOG install
cargo run --release -- --headless-check

# Launch into the Wizardry 8 Main Menu (defaults to E:\GOG Games\Wizardry 8)
cargo run --release

# Jump straight into the interactive Party Creation screen
cargo run --release -- --party-creation

# Jump straight into a specific 3D level (e.g., MONASTERY1, ARNIKA2, TRYNNIE1, RAPAXEXTERIOR)
cargo run --release -- --level MONASTERY1

# List all 34 playable levels in LEVELS.SLF
cargo run --release -- --list-levels
```

See [CONTROLS.txt](CONTROLS.txt) for the full keyboard and mouse reference.

## Roadmap

- **Milestone 1 (Complete):** Layered `.SLF` VFS, `.STI` & `StringData.DAT` & `LEVELS.DBS` & `.PVL` mesh parsers, MP3 soundtrack, authentic Main Menu, and 3D textured/vertex-lit viewer for all 34 levels.
- **Milestone 2 (Complete):** `.PVL` lights & Named Position Points, `.WPT` walkable floor spawns, `.MON`/`.MLS` morph-target animated 3D creatures, live animated `.IFL` textures, zone atmospheric distance fog, and spatial-grid grounded walking/wall-slide collision.
- **Milestone 3 (Complete):** Core `.DBS` RPG databases (`ITEMS.DBS`, `SPELLTABLES.DBS`, `MONSTERS.DBS`, `NPC.DBS`, `FACT.DBS`), `wiz8-rules` (11 Races, 15 Professions, 6-hero Party), Sir-Tech `.STI` bitmap font atlas renderer, interactive **Party Creation** screen with authentic portraits, right-edge party HUD, and live in-world Party / Items / Spellbook / Bestiary overlays.
- **Milestone 4:** Phase-based combat & turn loop, spellcasting, inventory & equipment slots, interactive props/doors, NPC dialogue (`.NSF` script VM), and `.SAV` save-game compatibility.
