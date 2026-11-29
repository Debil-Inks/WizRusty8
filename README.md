# Wizardry 8 Redo (Rust)

Clean-room Rust engine reimplementation of **Wizardry 8** built directly against binary reverse-engineering evidence collected from the shipped GOG Windows release using **REA + Ghidra 12.2** (see [docs/re-ledger.md](docs/re-ledger.md)).

Original copyrighted game assets are **never** stored in this repository — the engine reads them directly from your local Wizardry 8 installation at runtime.

## Architecture (Workspace Crates)

- `crates/wiz8-vfs` — Layered Sir-Tech Library File (`.SLF` / `PATCH.001`) virtual filesystem (`Patches` > loose files > `DATA.SLF` / `LEVELS.SLF` / `MONSTERS.SLF`).
- `crates/wiz8-formats` — Verified binary parsers for `.STI` (`STCI` 16-bit RGB565 & 8-bit ETRLE sprites), `.PVL` 3D level geometry & material tables (all 34 levels / 1,032,554 triangles), `.IFL` animated texture lists, `StringData.DAT` (UTF-16LE decrypted strings), and `LEVELS.DBS`.
- `crates/wiz8-audio` — `rodio`-powered MP3 music & WAV SFX player streaming directly from the VFS.
- `crates/wiz8-render` — Hardware-accelerated `wgpu` renderer with a 4:3 letterboxed 2D `.STI` UI pass and a 3D textured, pre-baked vertex-lit `.PVL` world pass.
- `crates/wiz8-app` — Main application (`wizardry8-redo`) featuring the authentic Wizardry 8 Main Menu + soundtrack and interactive 3D Explorer across all 34 levels.

## Quick Start

```powershell
# Run full asset verification against your GOG install
cargo run --release -- --headless-check

# Launch into the Wizardry 8 Main Menu (defaults to E:\GOG Games\Wizardry 8)
cargo run --release

# Jump straight into a specific 3D level (e.g., MONASTERY1, ARNIKA2, TRYNNIE1, RAPAXEXTERIOR)
cargo run --release -- --level MONASTERY1

# List all 34 playable levels in LEVELS.SLF
cargo run --release -- --list-levels
```

### Controls

- **Main Menu:** Click menu buttons (or `Up`/`Down` + `Enter`). Button 1 loads Lower Monastery, Button 2 loads Arnika, Button 3 loads Trynton, Button 4 toggles audio mute, Button 5 loads Ascension Peak, Button 6 quits.
- **3D Level Explorer:**
  - `W` / `A` / `S` / `D` — Move / Strafe
  - `Q` / `E` (or `Ctrl` / `Space`) — Move down / up
  - `Shift` — 3.5× fast fly speed
  - `Left-click` or `Right-click drag` (or `Arrow keys`) — Look around
  - `[` / `]` — Cycle through all 34 Wizardry 8 levels
  - `M` — Mute / unmute music
  - `Esc` — Return to Main Menu

## Roadmap

- **Milestone 1 (Complete):** Layered `.SLF` VFS, `.STI` & `StringData.DAT` & `LEVELS.DBS` & `.PVL` parsers, MP3 soundtrack, authentic Main Menu, and 3D textured/vertex-lit viewer for all 34 levels.
- **Milestone 2:** `.PVL` trailing metadata (lights, props, cameras, named spawn points, triggers, fog), `.OCT` collision/walkable party movement, `.MON`/`.MLS` 3D monster/prop models.
- **Milestone 3:** Full `.DBS` RPG databases (`ITEMS.DBS`, `SPELLTABLES.DBS`, `MONSTERS.DBS`, `NPC.DBS`, `FACT.DBS`), Character Creation & Party Generation UI, and bitmap `.STI` font rendering.
- **Milestone 4:** Combat & phase-based turn loop, spellcasting, inventory, NPC dialogue (`.NSF` script VM), and `.SAV` save-game compatibility.
