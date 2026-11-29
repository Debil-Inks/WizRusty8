# WizRusty8 — Wizardry 8 in Rust

Clean-room Rust engine reimplementation of **Wizardry 8** built directly against binary reverse-engineering evidence collected from the shipped GOG Windows release using **REA + Ghidra 12.2** (see [docs/re-ledger.md](docs/re-ledger.md)).

Original copyrighted game assets are **never** stored in this repository — the engine reads them directly from your local Wizardry 8 installation at runtime.

## Architecture (Workspace Crates)

- `crates/wiz8-vfs` — Layered Sir-Tech Library File (`.SLF` / `PATCH.001`) virtual filesystem mounting `DATA.SLF`, `LEVELS.SLF`, `MONSTERS.SLF`, `SOUND.SLF`, loose files, and `Patches/PATCH.*` (**5 archives, 37,200+ indexed files**).
- `crates/wiz8-formats` — Verified binary parsers for:
  - `.STI` (`STCI` 16-bit RGB565 & 8-bit ETRLE sprites) and Sir-Tech `.STI` bitmap fonts (`LARGEFONT.STI`, `WIZ_TEXT_FONT.STI`)
  - `.PVL` 3D level geometry, materials, lights & Named Position Points (all 34/34 levels, 1,032,554 triangles)
  - `.WPT` walkable floor waypoint graphs (all 35/35 files)
  - `.MON` / `.MLS` morph-target animated 3D monster & prop models (1,087/1,088 non-empty models in `MONSTERS.SLF`)
  - `.IFL` animated texture frame lists, `StringData.DAT` (2,412 decrypted UTF-16LE strings)
  - Core `.DBS` RPG databases: `LEVELS.DBS` (60), `ITEMS.DBS` (819), `SPELLTABLES.DBS` (150), `MONSTERS.DBS` (595), `NPC.DBS` (146, byte-exact to EOF), and `FACT.DBS` (807)
  - `.NSF` NPC Dialogue Scripts (**165/165 scripts** in `Data/NPC SCRIPTS/`, extracting greetings and keyword-to-reply topic pairs).
- `crates/wiz8-rules` — Clean-room RPG rules engine:
  - All 11 Races, 15 Professions, resistances, bonus-point builder, and 6-member Party management
  - Inventory & Equipment slots (`Weapon`, `Offhand`, `Armor`), backpack management, and healing potions backed by real `ITEMS.DBS` records
  - Phase-based Turn Combat engine (Planning Phase → Initiative-Ordered Resolution Phase, melee crits/misses, spells: `Energy Blast`, `Frost`, `Fireball`, `Heal Wounds`, `Bless`, XP & auto Level-Up, gold & item drops)
  - Binary Quicksave/Quickload (`W8RS` v1 format in `saves/quicksave.w8s`).
- `crates/wiz8-audio` — `rodio`-powered MP3 music & `SOUND.SLF` WAV SFX player (sword swings, hits, magic impacts, chests, stone doors, level-up fanfare, UI clicks).
- `crates/wiz8-render` — Hardware-accelerated `wgpu` renderer with 4:3 `.STI` UI, GPU-packed `.STI` bitmap font atlas, transparent HUD overlay pass, textured/vertex-lit `.PVL` 3D worlds with fog & animated `.IFL` textures, live morph-target `.MON` actors, interactive chests, and spatial-grid walk/wall-slide collision.
- `crates/wiz8-app` — Main application (`wizardry8-redo`) integrating Main Menu, Party Creation, 3D Exploration across all 34 levels, Phase Combat, `.NSF` NPC Dialogue, Inventory & Equipment, Loot Chests, Camp/Rest, Quicksave/Quickload, and live RPG DB browsers.

## Quick Start

```powershell
# Run full asset, database, NSF script & SFX verification against your GOG install
cargo run --release -- --headless-check

# Launch into the Wizardry 8 Main Menu (defaults to E:\GOG Games\Wizardry 8)
cargo run --release

# Jump straight into the interactive Party Creation screen
cargo run --release -- --party-creation

# Jump straight into a specific 3D level (e.g., MONASTERY1, ARNIKA2, TRYNNIE1, RAPAXEXTERIOR)
cargo run --release -- --level MONASTERY1
```

See [CONTROLS.txt](CONTROLS.txt) for the complete keyboard & mouse guide.

## Roadmap

- **Milestone 1 (Complete):** Layered `.SLF` VFS, `.STI` / `StringData.DAT` / `LEVELS.DBS` / `.PVL` parsers, MP3 soundtrack, Main Menu, and 3D viewer for all 34 levels.
- **Milestone 2 (Complete):** `.PVL` lights & Named Position Points, `.WPT` walkable floor spawns, `.MON`/`.MLS` morph-target animated 3D creatures, live animated `.IFL` textures, zone atmospheric fog, and spatial-grid grounded walk/wall-slide collision.
- **Milestone 3 (Complete):** Core `.DBS` RPG databases (`ITEMS.DBS`, `SPELLTABLES.DBS`, `MONSTERS.DBS`, `NPC.DBS`, `FACT.DBS`), `wiz8-rules` (11 Races, 15 Professions, 6-hero Party), `.STI` bitmap font atlas, interactive Party Creation with real portraits, right-edge party HUD, and live DB browsers.
- **Milestone 4 (Complete):** `SOUND.SLF` SFX mounting (25,334 WAVs), `.NSF` NPC Dialogue parser (165 scripts) & live conversation UI, Inventory & Equipment slots, Phase-based Turn Combat with spellcasting & XP/Level-Up, interactive loot chests & defeated-monster world persistence, Camp/Rest, and `F5`/`F9` Quicksave/Quickload.
- **Milestone 5 (Complete):** Byte-exact `.WPT` 14-byte corridor edge parsing (all 35/35 waypoint graphs), toggleable **Corner Minimap** (`Tab`) & **Full-Screen Tactical Automap** (`V`, fog-of-war %, `+`/`-` zoom), authentic **Merchant Buy/Sell Shops** (`J` / `S` in dialogue) using all 13 `NPC.DBS` shop inventories, visible 3D gilded Treasure Chests, and glowing 3D **Zone Exit Portals** connecting zones live.
- **Milestone 6 (Complete):** Fixed `.PVL` `vert_alphas` & 32-bit TGA alpha-zero rendering artifacts (100% opaque rock-solid 3D architecture with hard alpha-test cutouts), authentic **Lower Monastery New Game Beach Start** facing the Starter Chest & Monastery entrance, dynamic flickering **`.PVL` Point Lights** (up to 16 nearest lights in `world3d.wgsl`), stride-synced **`SOUND.SLF` Footsteps** (sand/stone/grass), and full **Mouse Click + Scroll Wheel** UI support across Party Creation, Sidebar, Inventory, Shop, Dialogue, Combat, and Automap.
- **Milestone 7 (Complete):** Real placed **`.PVL` Doors, Safes, Tomb Coffins & Switches** parsed across all 34 levels and rendered in 3D, classic **Locks & Traps Tumbler Mini-Game** (clickable/numbered pins `1–5`, Disarm Trap `D`, Force Lock `X`, real `SOUND.SLF` lock/pin/lever WAVs), **`FACT.DBS` Quest Journal** (`L` key, persisted in `W8RS` v2 saves), and **Iconic RPC Recruitment** (`R` in `.NSF` Dialogue for *Vi Domina, Myles, Madras, Sparkle, Saxx, RFS-81*).
- **Milestone 8 (Complete):** Fixed `.PVL` UV vertical orientation (`Droopy_a.tga` hanging moss & all level textures right-side-up) and `flags_low != 0` / alpha-cutout non-colliding foliage pass-through, tightened HUD layout padding, added **8 Wizardry 8 Skills** with practice-by-doing & **Manual Level-Up Allocation UI** (`Z` key, `W8RS` v3 saves), **Power-Level 1–7 Spellcasting** (10 spells + *Sleep, Paralyze, Poison* status effects), live **`.WPT` Corridor Monster Patrols**, and glowing **3D Spell Projectile VFX**.
- **Milestone 9 (Complete):** Parsed **original embedded `.PVL` 3D `STMesh` door, safe & tomb coffin models** with their exact 40-byte `ReadTransform` (`translation`, `axis-angle`, `scale`) directly from all 34 `.PVL` files, animated **smooth 90° hinge swinging** & sliding coffin lids, added **solid closed/locked door collision** blocking passage until unlocked, bound native `.PVL` wooden chests directly (removing placeholder boxes), and replaced obelisk portals with sleek floor threshold exit runes.
- **Milestone 10 (Complete):** **Live 3D Combat & Formation Overhaul** — open-viewport 3D combat camera framing live animated `.MON` foes, proximity encounter engagement, authentic **5-Zone Party Formation Wheel** (`Y` / clickable mini-wheel in combat) with frontline melee screening & cover AC, **weapon reach (`MEL`/`EXT`/`THR`/`RNG`) & enemy distance bands (`CLOSE`/`MID`/`FAR`)**, byte-verified **`MONSTERS.DBS` stats** (`level`, `ac`, `xp_value`, `swings`, `attack_rating`, abilities) and **`ITEMS.DBS` 7-slot equipment** (`Weapon`, `Offhand`, `Head`, `Torso`, `Legs`, `Hands/Feet`, `Cloak/Ring`, `range`, `initiative`, `to_hit`, `i8` AC, real `cat=16` potions), **Post-Battle Spoils & Loot Panel**, and backward-compatible **`W8RS` v4** saves.
- **Milestone 11 (Complete):** **Living World & Story Progression** — authentic **`ITEMS.DBS` `cat=23` Keyring & Key-Locked 3D Doors** (*Wheel Key* `#588`, *Tarnished Brass Key* `#433`, *Storage Key* `#446`, *Portcullis Key* `#454`, *Key of Serenity* `#421`), **linked `.PVL` Switch/Lever mechanisms** that physically swing open nearby locked 3D doors, **`.NSF` Quest Scripting & `FACT.DBS` Rewards** (NPCs award XP, Gold, story facts, and real keys), **3D Procedural Sky Dome + Time-of-Day Cycle** (`F6`: Dawn / Day / Dusk / Night) for outdoor zones, and **Zone-Accurate Looping Ambient Audio** from `SOUND.SLF` (`AMB WATER BEACH 01.WAV`, `AMB SWAMP 01.WAV`, `AMB WIND 01.WAV`, `AMB WATER DRIPPING IN CAVE.WAV`).
- **Milestone 12 (Complete):** **Classic Wizardry 8 HUD, Spellbook & 8-Slot Save Manager** — real Sir-Tech **`Data/ITEMS/*.STI` item icons** in Inventory & Victory Spoils, **`Data/ICONS/TRAVELINGSPELLS/*.STI` active buff icons**, live **Compass Rose + Time-of-Day** and **Green/Yellow/Red Enemy Proximity Eye** on the HUD, interactive **Spellbook (`B`)** with out-of-combat utility spellcasting (*Heal Wounds, Cure Poison, Light, Armorplate, Enchanted Blade, Magic Screen, Detect Secrets, Knock Knock, Rest All*) + full 150-spell `SPELLTABLES.DBS` browser, and an **8-Slot Save/Load Manager (`F8`)** (`saves/slot1..8.w8s`).
- **Milestone 13 (Complete):** **Multi-Clip `.MLS` Creature Animations & 3D Visual Polish** — expanded `MlsManifest` to parse `IDLE`, `WALK`, `ATTACK_*`, `GET_HIT`/`PAIN`, and `DIE`/`DEATH` clips directly from `MONSTERS.SLF`, switching creatures live between walking patrols, combat attack lunges, crimson hit-flash recoils, and death collapses; added **6-plane Gribb-Hartmann 3D Frustum Culling** per static mesh AABB and actor; added **animated rising torch ember sparks** around warm `.PVL` point lights; and added real Sir-Tech `.STI` item icons across the **Merchant Buy/Sell Shop (`J`)**.
- **Milestone 14 (Complete):** **Class Specialties: Alchemy, Bard Instruments, Gadgeteer Gadgets & Usable Scrolls/Bombs** — interactive **Alchemy Mixing Bench (`X`)** combining real `ITEMS.DBS` potions & powders (`cat=16`/`18`) into *Mod./Hv. Heal*, *Magic Nectar (+25 SP)*, *Fire/Icicle Stix*, and *Resurrection Powder*; **Combat `[F]Spc` Specialty Action** letting Bards play reusable `cat=13` Instruments (*Poet's Lute, Chromatic Lyre, Pipes of Doom*), Gadgeteers fire reusable `cat=14` Gadgets (*Lightning Rod, Jack in the Box*), and any hero unleash `cat=15` Bombs/Stix, `cat=18` Powders, and `cat=20` Scrolls (*Fireball, Freeze Flesh, Heal All*) with 3D projectile VFX!
- **Milestone 15 (Complete):** **Iconic Boss Encounters, Legendary Loot & Cosmic Circle Victory** — placed 5 named Wizardry 8 Boss Guardians in their real zones using verified `MONSTERS.DBS` stats & `.MON`/`.MLS` 3D models (**Gregor** in Lower Monastery, **Savant Commander** in Arnika, **Steelhide** in Swamp, **Rapax Demon Templar** in Rapax Castle, and **Nebdar** at Ascension Peak) with pulsing 3D Boss Aura plinths, gold-rimmed Minimap/Automap Boss markers, a dramatic full-width **Boss Health & Title Banner** in Live 3D Combat, guaranteed legendary `ITEMS.DBS` drops (*Burning Spear, Enchanted Longsword, Dread Spear, Cloak of Many Colors, Amulet of Nebdar, Ring of Power*), Boss Trophies in Quest Journal (`L`), and the **Cosmic Circle Campaign Victory Screen**!
