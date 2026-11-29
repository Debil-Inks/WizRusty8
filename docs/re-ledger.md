# Wizardry 8 Reverse-Engineering Evidence Ledger

All binary observations below were collected from the shipped GOG Windows installation of Wizardry 8 (`E:\GOG Games\Wizardry 8`) using REA `6.10.1` + Ghidra `12.2`.

## Primary Binaries

| Artifact | Size | Architecture | SHA-256 | REA Evidence |
| --- | --- | --- | --- | --- |
| `Wiz8.exe` | 3,580,513 B | PE32 x86 (MSVC 6.0, build 219 / `2001/12/24 15:36` = v1.2.4) | `18a74ff61c65b8a2d4cfa11ffce82ad7fef022a94eaf0c2f217e479e981420d2` | `ev_211dfbd419eaff489ff2e42211c6b8c3d8826657d8751868fddf01acc3760d45` |
| `sr.dll` | 688,191 B | PE32 x86 (Sir-Tech S-Render, 2,059 exports) | `cec1caf85861c34bc4583ef1c69209e96a6930bdfc9af545c429f7470a8b165` | `ev_16bce82bf02823aed6372a4224250ecc1817625be7656a120f4889fc8b1ef1cc` |

`Wiz8.exe` imports only 9 DLLs: `SR.DLL` (461), `MSVCRT.DLL` (85), `MSS32.DLL` (56), `KERNEL32.DLL` (44), `USER32.DLL` (35), `BINKW32.DLL` (12), `MSVCP60.DLL` (4), `DDRAW.DLL` (1), `GDI32.DLL` (1).

## Verified File Formats (Milestone 1)

### 1. Sir-Tech Library File (`.SLF`, `PATCH.001`)
- **Verified against:** `Data\DATA.SLF` (3,314 entries), `Levels\LEVELS.SLF` (4,956 entries), `Data\MONSTERS\MONSTERS.SLF` (3,612 entries), `Patches\PATCH.001` (4 entries).
- **Layout:**
  - Header (532 bytes at offset `0`):
    - `lib_name: [u8; 256]` (null-terminated ASCII)
    - `path_to_library: [u8; 256]` (null-terminated ASCII, e.g. `Data\`, `Levels\`, `Data\Monsters\`)
    - `num_entries: i32` (LE)
    - `used: i32` (LE)
    - `sort: u16` (LE)
    - `version: u16` (LE, observed `512`)
    - `contains_subdirectories: u8`
    - `reserved: [u8; 3]`
  - Payload bytes (`532 .. file_size - num_entries * 280`).
  - Trailing directory table (`num_entries * 280` bytes at EOF):
    - `file_name: [u8; 256]` (relative path inside library)
    - `offset: u32` (LE)
    - `length: u32` (LE)
    - `state: u8` (`0` = active/ok; non-zero = deleted/unused)
    - `reserved1: u8`, `file_time: u64`, `reserved2: u16` (total 280 bytes).
- **VFS Layering:** `GameInit` (`FUN_004e2f40`, `ev_07af550b...`) mounts `Patches` overlay on top of base data (`PATCH.001` overrides `DATA.SLF` for `DATABASES\ITEMS.DBS`, `DATABASES\SPELLTABLES.DBS`, `MONSTERS\GDEMON_DODGE.MON`, `STRINGS\STRINGDATA.DAT`), alongside loose files under `Data\`.

### 2. Sir-Tech Compressed Image (`.STI` / `STCI`)
- **Magic:** `"STCI"` (4 bytes), 64-byte header:
  - `original_size: u32`, `stored_size: u32`, `transparent_value: u32`, `flags: u32`, `height: u16`, `width: u16`
  - If `flags & 0x04` (RGB): `red_mask: u32` (`0xF800`), `green_mask: u32` (`0x07E0`), `blue_mask: u32` (`0x001F`), `alpha_mask: u32`, `red_depth/green_depth/blue_depth/alpha_depth: u8`, `bpp: u8` (at offset `44`, value `16`) followed by raw uncompressed RGB565 pixels (`width * height * 2` bytes).
  - If `flags & 0x08` (INDEXED): `palette_colors: u32` (`256`), `num_sub_images: u16`, `r/g/b_depth: u8`, `bpp: u8` (`8`), followed by `palette_colors * 3` RGB888 bytes, `num_sub_images * 16` `STCISubImage` headers (`data_offset: u32`, `data_length: u32`, `x_offset: i16`, `y_offset: i16`, `height: u16`, `width: u16`), and pixel streams (ETRLE-compressed when `flags & 0x20`).

### 3. Localized String Table (`Data\Strings\StringData.DAT`)
- **Decompiled functions:** `FUN_00518360` (`ev_9e614e85...`) and `FUN_005300e0` (`ev_fd96892a...`).
- **Layout:** `count: u32` (`2412`), then `count` records of `(byte_len: u32, utf16le_words[byte_len / 2])`.
- **Decryption:** Each `u16` word is decoded as `(!word).wrapping_add(0x9697)` (equivalently `0x9696u16.wrapping_sub(word)`), yielding null-terminated UTF-16LE strings.

### 4. Level Geometry & Materials (`.PVL`)
- **Decompiled functions:**
  - `NewReadMesh` (`FUN_00488240`, `ev_74adf07c67113d32512875538b71b62f3c8ded44e6642bbdaef7fd178a5cd9f7`)
  - `ReadMaterialList` (`FUN_00487e10`, `ev_d5cb4ff5d139214488ed32b7f3afb340508162511391a4e72d791c8edc789e85`)
  - `ParseMaterialRecord` (`FUN_004b8a70`, `steps/224`)
  - `OctMeshModel::Read` (`FUN_0049e9a0`, `ev_be39b386fd165423741c247fea8183c2f5df69d86b9c70a28a9dffbcf6f3904c` + assembly verification `steps/238`)
  - `GetVertexAlpha` (`FUN_004721e0`, `ev_c7c2bea3c0465d3bb3b46f399fcff13c8dda11d216def1d023772560aafd9583`)
- **Verified against:** All **34/34** `.PVL` files in `LEVELS.SLF` (1,032,554 triangles total).
- **Layout (Mesh & Material Prefix):**
  1. `mesh_count: u32`, `root_instance_count: u32`
  2. Material table: `mat_count: u16`, followed by `mat_count` fixed records (`298` bytes when `record[0] >= 4`, else `282` bytes). Primary texture filename is null-terminated ASCII at offset `0x29` (fallbacks at `0x51`, `0x79`); material name at offset `0x01`.
  3. Sentinel `0xFFFFFFFF` (`i32 == -1`).
  4. `mesh_count` mesh records:
     - 7 × `i32` header: `flags_word` (`low byte` = flag, `(flags >> 8) & 0xff` = `has_vertex_alpha`), `num_verts`, `num_uvs`, `num_polys`, `single_tex_idx`, `reserved_idx`, `single_mat_idx`
     - `positions: [[f32; 3]; num_verts]` (Y-up world space)
     - `uvs: [[f32; 2]; num_uvs]`
     - Optional `vert_materials: [i32; num_verts]` (present iff `single_mat_idx < 0`)
     - `poly_uv_indices: [[i32; 3]; num_polys]`
     - `poly_vert_indices: [[i32; 3]; num_polys]`
     - `poly_tex_indices: [i32; num_polys]` (indices into material/texture table)
     - `vert_normals: [[f32; 3]; num_verts]`
     - `vert_colors: [[f32; 3]; num_verts]` (pre-baked RGB radiance/lighting floats!)
     - `poly_planes: [[f32; 4]; num_polys]`
     - Optional `vert_alphas: [f32; num_verts]` (present iff `has_vertex_alpha != 0`)
     - Per-mesh sentinel `0xFFFFFFFF` (`i32 == -1`)
  5. Post-mesh sentinel `0xFFFFFFFF` (`i32 == -1`), followed by level metadata sections (lights, monsters, items, missiles, props, bitmaps, cameras, fog, triggers, clipping planes, particles, named positions, automap nodes — to be parsed in Milestone 2+).

### 5. Level Database (`Data\Databases\LEVELS.DBS`) & Animated Textures (`.IFL`)
- `LEVELS.DBS`: `count: u32` (`60`), followed by `count` fixed 216-byte records beginning with null-terminated UTF-16LE display name (`[u16; 32]` = 64 bytes).
- `.IFL`: Plain ASCII/Latin-1 newline-separated list of `.tga` texture frames (e.g. `Water.ifl` -> `Water-0010.tga .. Water-0000.tga`).

## Verified File Formats (Milestone 2)

### 6. World Scale & `.PVL` Trailing Metadata (`FUN_004baff0`, `ev_485ce715...`)
- **World Scale (`_DAT_005ebc40`, `_DAT_005ec150`):** Exactly `500.0` world units = 1 meter (`1.65 m` eye height = `825` units).
- **Section Order (each terminated by `0xFFFFFFFF`):** Meshes → Lights (`FUN_004bbad0`) → Monsters (`FUN_004bc140`) → Items (`FUN_004bc380`) → Missiles (`i32`) → Props (`FUN_004bc5e0(_,_,0)`) → Bitmaps (`FUN_004bc5e0(_,_,1)`) → Cameras (`FUN_004bc850`) → Fog Options (`FUN_004bc9d0`, `ev_bca5581e...`) → Triggers (`FUN_00441a20`) → Clipping Planes (`FUN_004bce20`, `ev_8dfc8f79...`) → Ambient RGB (`[f32; 3]`) + Particles (`FUN_004bd0d0`) → Named Position Points (`FUN_004bdc90`, `ev_66a8496a...`) → Automap Nodes (`FUN_00584dd0`).
- **Named Position Points (`FUN_004bdc90`):** `count: i32`, then `count * 157` bytes (`version: u8 == 1`, `name: [u8; 128]`, `pos: [f32; 3] * 500.0`, `orientation: [f32; 4]`). Verified **187** named position points across 21 levels.

### 7. Level Waypoint Graph (`.WPT`)
- **Verified against:** All **35/35** `.WPT` files in `LEVELS.SLF`.
- **Layout:** 36-byte header (`version: i32 == 2`, `reserved: i32`, `node_count: i32`, `edge_count: i32`, ...), followed by `node_count * 16` bytes (`x, y, z: f32` in world units, `flags: u32`) and trailing connectivity edge table.

### 8. Animated 3D Monster & Prop Models (`.MON` / `STMesh` & `.MLS`)
- **Decompiled functions:** `GrCycle::Read` (`FUN_004a67e0`, `ev_e3afb34b...`), `FUN_004a6970`, `FUN_004bf520`, `AniCycle::Read` (`FUN_004a05c0`), `AniMesh` (`FUN_004b5b30`, `ev_9f4ca662...`, `FUN_004b5d00`), `ReadSTMeshFromFile` (`FUN_00485c10`), `SkipMesh` (`FUN_00487bd0`, `ev_76f12023...`), `ReadTransform` (`FUN_004896c0`, `ev_d3214422...`).
- **Verified against:** **1,087 / 1,088** non-empty `.MON` files in `MONSTERS.SLF` (`NESSIE_ATTACK_SPEED.MON` is 0 bytes).
- **`STMesh` Layout:**
  - `version: i32` (`1..4`), `num_verts: i32`, `num_polys: i32`, `flags: u8` (if `ver > 2`: bit 0 = morph animation, bit 1 = quantized `i16` vertices, bit 2 = compact 33-byte polygons), 40-byte transform (if `ver > 1`), optional `extra_count: u8` + `extra_count * 4` bytes (if `ver >= 4`).
  - Vertices: static `[f32; 3] * 500.0`, OR animated (`anim_ver: u8`, `num_frames: u16`, optional `quant_scale: f32` default `1000.0`, then `num_frames * num_verts * [i16; 3]` multiplied by `500.0 / quant_scale`).
  - Polygons: compact 33 bytes (`[u16; 3]` verts, interleaved `[u0, v0, u1, v1, u2, v2]: [f32; 6]`, `mat_idx: u16`, `flags: u8`) or full 41 bytes (`[u32; 3]` verts, 6 UV floats, `mat_idx: u32`, `flags: u8`).
  - Material table: identical to `.PVL` (`u16 count`, `298`/`282` byte records).
- **`.MLS` Manifests:** Plain-text creature config (`scalefactor`, `walkradius`, `movementrate`, `IDLE`, `WALK`, `ATTACK_CLOSE`, `SOUND_FRAME` triggers).

## Verified File Formats (Milestone 3)

### 9. Core RPG Databases (`Data\Databases\*.DBS`, with `PATCH.001` overlay)
- **`ITEMS.DBS`** (`FUN_0054a400`, `ev_edd1a765...`, `220,315` bytes): `count: u32` (`819`), followed by `count * 0x10d` (**269 bytes**/record): UTF-16LE name (`0..60`), `graphic_id: u16` (`60..62`), `category: u8` (`62`), `subcategory: u8` (`63`), `min_damage: u8` (`76`), `max_damage: u8` (`77`), `armor_class: u8` (`98`), `class_mask: u16` (`118..120`), `race_mask: u16` (`120..122`), `price: u32` (`134..138`), `weight_tenths: u16` (`138..140`).
- **`SPELLTABLES.DBS`** (`FUN_004acc10`, `ev_25834c91...`, `105,608` bytes): `count: u32` (`150`), `version: u32` (`1`), followed by `count * 704` bytes (`0x101` skipped editor prefix + `0x1bf` runtime struct): ASCII name (`257..289`), `sp_cost: u8` (`330`), `level: u8` (`343`, `1..7`), UTF-16LE name (`412..476`), `target_mode: u32` (`560..564`), `realm_id: u32` (`564..568`, `0=Fire, 1=Water, 2=Air, 3=Earth, 4=Mental, 5=Divine`), ASCII VFX tag (`588..636`).
- **`MONSTERS.DBS`** (`FUN_0054a760`, `ev_c6152337...`, `394,489` bytes): `count: u32` (`595`), followed by `count * 0x297` (**663 bytes**/record): UTF-16LE singular/plural/unidentified names (`0..192`), `hp: u16` (`214..216`), `stamina: u16` (`218..220`), null-terminated ASCII `.MLS` model stem (`393..441`, e.g. `higardi_monk`, `slime_green`).
- **`NPC.DBS`** (`FUN_0054aac0`, `ev_8640a1d9...`, `118,674` bytes — verified **byte-exact to EOF `118,674/118,674`**): `count: u32` (`146`), each record has fixed `0x309` (**777 bytes**: `version: u16` at `0..2`, UTF-16LE name at `4..68`, `flag_9d: u8` at `0x9d`), followed when `flag_9d == 0 && version > 1` by `shop_count: u32` and `shop_count * 6` shop inventory bytes.
- **`FACT.DBS`** (`FUN_0054ad00`, `ev_888a027b...`, `380,908` bytes): `count: u32` (`807`), followed by `count * 0x1d8` (**472 bytes**/record): `id: u32` (`0..4`), null-terminated ASCII fact identifier (`4..`, starting with `FACT_NONE`).

### 10. Sir-Tech `.STI` Bitmap Fonts & Portraits
- **Fonts (`Data\Fonts\*.STI`):** `LARGEFONT.STI` (93 glyphs, 17px), `WIZ_TEXT_FONT.STI` (154 glyphs, 11px). Visually verified glyph-index mapping (`0..=92`): `0..=25` = `'A'..='Z'`, `26..=51` = `'a'..='z'`, `52..=61` = `'0'..='9'`, `62..=92` = punctuation (`!@#$%^&*()-_+=|\{}[]:;"'<>,.?/\``).
- **Portraits (`Data\Portraits\Large\*.STI`):** 80 uncompressed 16-bit RGB565 portraits (`144x180`) named by race/gender prefix (`LDWARFMM`, `LELFF1`, `LDRACFF`, etc.), paired with `Data\Party Generation\BACK.STI`.

### 11. Clean-Room Design Boundaries (Milestone 3)
- `crates/wiz8-rules` implements clean-room Wizardry 8 racial base attributes, gender adjustments, profession eligibility minimums, resistances, and Level 1 HP/Stamina/SP formulas (not copied from `Wiz8.exe` tables).

## Verified File Formats (Milestone 4)

### 12. Sound Effects Archive (`Data\Sound\SOUND.SLF`)
- Standard Sir-Tech `.SLF` archive (`path_to_library = "Data\\Sound\\"`), containing **25,334** `.WAV` audio assets across `AMBIENTS/`, `COMBAT/`, `FOOTSTEPS/`, `MISC/`, `NPCS/`, and `PCS/` (e.g. `COMBAT/ATTACK_SWORD_LARGE.WAV`, `COMBAT/MAGIC_HIT_SOUND.WAV`, `AMBIENTS/CHEST OPEN 01.WAV`, `AMBIENTS/DOOR STONE OPEN.WAV`, `MISC/GAINLEVEL.WAV`, `MISC/INTERFACE CLICK 01.WAV`).

### 13. NPC Dialogue Scripts (`Data\NPC SCRIPTS\*.NSF`)
- **Verified against:** All **165/165** `.NSF` files in `DATA.SLF` (e.g. `NPC_BURZ.NSF`, `NPC_MYLES.NSF`, `NPC_HELI.NSF`, `NPC_ANTONE.NSF`, `NPC_ALETHEIDES.NSF`).
- **Observed binary structure:**
  - Header: `0xFFFFFFFF` sentinel + `node_count: u32`.
  - Dialogue strings: `[0x01, char_len: u16, utf16le_chars[char_len]]`.
  - Topic keywords (e.g. `ARNIKA`, `BAYJIN`, `TRYNTON`, `RAPAX CASTLE`): `[len: u16, ascii_bytes[len]]` serialized immediately after their reply body and inline link words (confirmed against `NPC_BURZ.NSF`: `"Oh, Arnika's the city of the Higardi..."` -> `ARNIKA`, `"It's too far from here to worry about."` -> `BAYJIN`, `"You just look for the biggest tree in the forest south of Arnika..."` -> `TRYNTON`).

### 14. Clean-Room Design Boundaries (Milestone 4)
- `crates/wiz8-rules/src/combat.rs`, `inventory.rs`, and `save.rs` implement clean-room phase-based combat resolution, spell effects, equipment/backpack swapping, and `W8RS` binary quicksave snapshots (`saves/quicksave.w8s`) rather than reimplementing the original `Wiz8.exe` `.SAV` memory dump format.

## Verified File Formats (Milestone 5)

### 15. `.WPT` Complete Node + 14-Byte Corridor Edge Layout (35/35 Files)
- **Verified byte-exact** (e.g. `DEFAULTLEVEL.WPT`: `16 + 10*16 + 19*14 = 442/442` bytes):
  - Header (16 bytes): `version: i32 (2)`, `reserved: i32`, `node_count: i32`, `edge_count: i32`.
  - Nodes (`node_count * 16` bytes): `flags: u32`, `x: f32`, `y: f32`, `z: f32` (node 0 is dummy origin).
  - Edges (`edge_count * 14` bytes): `unk0: i16`, `unk1: u16 (0x003F)`, `from: u16`, `to: u16`, `distance: f32`, `flags: u16`.

### 16. `NPC.DBS` Merchant Shop Stock (13 Merchants)
- Each 6-byte shop record inside `NPC.DBS` maps directly to `ITEMS.DBS`:
  - `bytes[0..2]`: `item_id: u16` (verified across Anna `[55]`, Antone `[85]`, He'Li `[21]`, Braffit `[55]`, Crock `[97]`, Sadok `[94]`, Sgt. Kunar `[103]`, Ferro `[117]`, etc.).
  - `bytes[4]`: stock quantity (`u8`), `bytes[5]`: unlimited/restock flag (`u8 != 0`).

## Verified Findings & Rendering Fixes (Milestone 6)

### 17. `.PVL` `vert_alphas` & 32-bit `.TGA` Alpha Quirk
- Measured across `MONASTERY1.PVL` (314/314 meshes carry `has_vertex_alpha != 0`): **22,608 / 24,868** vertices have `vert_alphas == 0.0` on opaque walls/floors (`priswal1.tga`, `tunnel_01.tga`, `final_cliff.tga`), while sunlit sand/cliff vertices carry values `0.13..1.49`. Thus `vert_alphas` is **not** vertex opacity; world geometry must use `alpha = 1.0` with opaque Z-buffered rendering (`blend: None`) and hard texture alpha-test (`tex.a < 0.45 -> discard`).
- Of 407 `.TGA` files in `MONASTERY/BITMAPS/`, 363 are 24-bit and 44 are 32-bit; 3 of the 32-bit TGAs (`BLACK_BLACK.TGA`, `TR1-PINETREE_A.TGA`, `WHEEL_KEYB.TGA`) store all-zero alpha bytes and are promoted to opaque (`a = 255`) on upload.

### 18. Lower Monastery New Game Beach Spawn & `SOUND.SLF` Footsteps
- Verified `beachsand2.tga` / `beach_grass.tga` beach bounds in `MONASTERY1.PVL` (`X: 52,310..128,093`, `Z: 20,356..67,964`) alongside `WPT #163` (`68306, 151, 55690`), `NP_ViMon` (`71069, 1377, 54214`), and `AStarter Chest`; New Game spawns on the beach shoreline (`[68500, ground + EYE_HEIGHT, 55800]`, facing `-Z`) looking straight toward the Starter Beach Chest and Monastery front gate.
- Verified 1,186 footstep `.WAV` files in `SOUND.SLF` across 17 surface folders (`SAND`, `STONE`, `GRASS`, `CARPET`, `MARBLE`, `MUD`, etc.), wired into stride-synced walking playback.

## Verified File Formats & Systems (Milestone 7)

### 19. `.PVL` Placed Doors, Safes, Tomb Coffins & Switches
- Trailing `.PVL` prop records store `[pos: [f32; 3] * 500.0, marker: u32 == 1, ascii_name\0]` (verified across all 34 levels, e.g. `MONASTERY1.PVL`: `big_door_1`, `trapdoor`, `M-gate-00`, `wroughtdoor`, `safe_door_1`, `safe_door_2`, `prison door01`, `prison door02`, and `coffinlida01..06`).

### 20. `FACT.DBS` Quest State, Lockpicking SFX & Iconic RPC `.NSF` Scripts
- Verified key `FACT.DBS` story flags (`FACT_VI_IN_PARTY = 195`, `FACT_VI_RESCUED = 193`, `FACT_MYLES_IN_PARTY = 209`, `FACT_ARNIKA_MYLES_MEET_ONCE = 28`, `FACT_ARNIKA_BANK_VAULT_OPEN = 36`, `FACT_SPARKLE_IN_PARTY = 170`, `FACT_RFS81_HAS_BEEN_FIXED = 68`, `FACT_ASTRAL_POSSESS = 34`).
- Verified `SOUND.SLF` lockpicking & lever WAVs (`MISC/LOCK_PIN_FALLING.WAV`, `MISC/LOCK_PICKING_SUCCESS.WAV`, `MISC/LOCK_OPEN_FAIL.WAV`, `MISC/LOCK_FORCING_SUCCESSFUL.WAV`, `MISC/LOCK_FORCING_FAIL.WAV`, `AMBIENTS/SWITCH LEVER 01.WAV`).
- Verified all 8 RPC dialogue scripts (`NPC_VI.NSF`, `NPC_MYLES.NSF`, `NPC_MADRAS.NSF`, `NPC_SPARKLE.NSF`, `NPC_SAXX.NSF`, `NPC_RFS81A.NSF`, `NPC_URQ.NSF`, `NPC_GLUMPH.NSF`).

## Verified Findings & Gameplay Systems (Milestone 8)

### 21. `.PVL` UV Convention & Non-Colliding Mesh Flags (`flags_low`)
- Verified on `MONASTERY1.PVL` Mesh `242` (`spanish moss`, `Droopy_a.tga`, `topDownBit == false`, opaque roots on top row after top-down TGA decode): top archway vertices (`y = 2682`) carry `v = 0.04` and bottom hanging edge (`y = 1017`) carries `v = 0.96`. Thus `.PVL` UVs natively match Direct3D/wgpu top-down V (`[u, v]`, no `1.0 - v` flip).
- Verified `flags_word & 0xff` (`flags_low`) across all 314 meshes of `MONASTERY1.PVL`: `0` (`192` meshes) = solid walls & floors; `1` (`99` meshes) = non-colliding decorative/pass-through meshes (`Droopy_a.tga`, `webs_a.tga`, `edgestone_a.tga`, `clifweeds_a.tga`, `Water.ifl`); `2` (`23` meshes) = untextured helper volumes. `LevelCollider::build` now restricts collision to solid `flags_low == 0` non-foliage architecture so hanging moss, webs, and grass never block movement.

### 22. Clean-Room Milestone 8 Additions
- Added `crates/wiz8-rules/src/skills.rs` (8 skills + practice-by-doing), Power Level `1–7` scaling & status effects (`Asleep`, `Paralyzed`, `Poisoned`, `Blinded`) in `combat.rs`, `W8RS` v3 backward-compatible save persistence, `.WPT` corridor monster patrol AI, and 3D spell projectile orbs in `world3d.rs`.

## Verified Embedded 3D Door & Prop Format (Milestone 9)

### 23. `.PVL` Embedded `STMesh` Props & 40-Byte `ReadTransform` (`FUN_004896c0`)
- Verified inside `MONASTERY1.PVL` (and across all 34 levels): each placed prop (`wroughtdoor`, `prison door01`, `prison door02`, `safe_door_1`, `coffinlida01..06`, `M-gate-00`) embeds a complete static `STMesh` (`ver=4, flags=0`) at `name_offset + 64..1200` with its local origin directly at the door hinge.
- Verified exact 40-byte `ReadTransform` layout (`10 × f32`):
  - `floats[0..3]`: `translation * 500.0`
  - `floats[3]`: `angle_rad` (e.g. `1.571` = $\pi/2$ on `wroughtdoor`, `4.189` = $4\pi/3$ on `prison door01`, `3.142` = $\pi$ on `safe_door_1`)
  - `floats[4..7]`: rotation `axis` (`[0, 1, 0]`, `[0.577, 0.577, 0.577]`, `[0, 0.707, 0.707]`)
  - `floats[7..10]`: `scale` (`[sx, sy, sz]`)
- Native wooden chests (`TREASURECHEST_1..4.TGA`, e.g. Starter Beach Chest at `[67970, 550, 52360]` in `MONASTERY1.PVL`) are already modeled in static level meshes and bound directly as interactive containers without placeholder boxes.

## Verified Combat & Equipment Database Offsets (Milestone 10)

### 24. `ITEMS.DBS` Weapon Reach, Initiative, To-Hit, Signed AC & Authentic Category Table
- Verified directly against `Data/Databases/ITEMS.DBS` (819 records × 269 bytes):
  - `rec[62]` (`category`): `0`=Melee, `1`=Extended, `2`=Thrown, `3`=Ranged, `4`=Ammo, `5`=Shield, `6`=Armor (U), `7`=Armor (L), `8`=Helm (`Steel Helm`), `9`=Gloves (`Steel Gauntlets`), `10`=Boots (`Sollerets`), `11`=Ring/Amulet (`Amulet of Healing`, `Ring of Protection`), `12`=Cloak (`Forest Cape`), `13`=Instrument, `14`=Gadget, `15`=Bomb/Stix, `16`=Potion (`Potion of Light Heal`), `17`=Scroll, `18`=Powder, `19`=Spellbook, `20`=Key, `21`=Quest/Misc.
  - `rec[71]` = `range` (`0`=Short Melee, `1`=Extended, `2`=Thrown/Medium, `3`=Long Range).
  - `rec[72]` (`i8`) = `initiative` (`Dagger +4`, `Halberd -4`, `Short Bow -1`).
  - `rec[73]` (`i8`) = `to_hit` (`Poignard +1`, `Stiletto +2`, `Light Crossbow -1`).
  - `rec[98]` (`i8`) = signed `armor_class` (cursed items store negative values, e.g. `Deathmail = -8`).

### 25. `MONSTERS.DBS` Level, AC, Attack Rating, Swings, Speed & XP Values
- Verified directly against `Data/Databases/MONSTERS.DBS` (595 records × 663 bytes):
  - `rec[195..196]`: pack size hints; `rec[212]`: speed (`45..80`).
  - `rec[214..216]` (`u16`): base HP; `rec[216..218]`: primary damage/dice bounds; `rec[218..220]` (`u16`): stamina.
  - `rec[220]` (`u8`): base Armor Class (`7..30`); `rec[221]` (`u8`): monster level (`Swarming Roach = 3`, `Wolf Spider = 3`, `Pustulant Slime = 6`, `Lay Brother = 8`, `Gregor = 8`, `Savant Trooper = 8`, `Steelhide = 20`).
  - `rec[228]` (`u8`): primary attack rating; `rec[229]` (`u8`): attacks/swings per round (`1..3`).
  - `rec[385..389]` (`u32`): exact XP value (`Swarming Roach = 390`, `Wolf Spider = 2,050`, `Pustulant Slime = 2,670`, `Lay Brother = 3,619`, `Savant Trooper = 6,263`, `Gregor = 8,061`, `Steelhide = 20,036`, `Nebdar = 466,290`).

## Verified Keys, Scrolls & Ambient Audio Loops (Milestone 11)

### 26. `ITEMS.DBS` Keys (`cat=23`), Scrolls (`cat=20`) & `SOUND.SLF` Looping Ambients
- Verified directly against `Data/Databases/ITEMS.DBS`:
  - `cat=20` (`sub=33`) = Scrolls (`#384 Scroll of Magic Screen`, `#389 Scroll of Knock Knock`, `#396 Scroll of Fireball`, `#408 Scroll of Heal All`).
  - `cat=23` (`sub=35`) = Keys (`#421 Key of Serenity`, `#433 Tarnished Brass Key`, `#446 Storage Key`, `#454 Portcullis Key`, `#571 Sea Cave Gate Key`, `#588 Wheel Key`).
- Verified directly against `Data/Sound/SOUND.SLF` (`AMBIENTS/`):
  - `AMBIENTS/AMB WATER BEACH 01.WAV` (`330,796` bytes — Lower Monastery / Bayjin shoreline)
  - `AMBIENTS/AMB SWAMP 01.WAV` (`319,600` bytes — Swamp)
  - `AMBIENTS/AMB WIND 01.WAV` (`405,342` bytes — Arnika / Trynton / Mountain outdoor zones)
  - `AMBIENTS/AMB WATER DRIPPING IN CAVE.WAV` (`239,658` bytes — underground caves & dungeons)

## Verified Item Icons & Traveling Spell `.STI` Assets (Milestone 12)

### 27. `Data/ITEMS/*.STI` & `Data/ICONS/TRAVELINGSPELLS/*.STI`
- Verified **396** individual Sir-Tech item icon `.STI` files under `Data/ITEMS/` in `DATA.SLF` (`DAGGER.STI`, `GREATSWORD.STI`, `ALDERSTAFF.STI`, `GREATBOW.STI`, `CROSSBOW.STI`, `KITESHIELD.STI`, `CUIRASS.STI`, `BOXHELM.STI`, `GLOVES.STI`, `BOOTS.STI`, `CLOAK.STI`, `DIAMONDRING.STI`, `AMULET.STI`, `BLUEPOTION.STI`, `GREENPOTION.STI`, `KEY.STI`, `ARMORYKEY.STI`, etc.).
- Verified active traveling spell icon `.STI` files under `Data/ICONS/TRAVELINGSPELLS/` (`LIGHT.STI`, `ARMOR_PLATE.STI`, `ENCHANTED_BLADE.STI`, `MAGIC_SCREEN.STI`, `DETECT_SECRET.STI`, `MISSILE_SHIELD.STI`, `CHAMELEON.STI`, `SHADOW_HOUND.STI`, `X_RAY.STI`).

## Verified Multi-Clip `.MLS` Animation Manifests (Milestone 13)

### 28. `.MLS` Multi-Clip Action Keywords (`MONSTERS.SLF`)
- Verified across `ACID_VINE.MLS`, `CRAB.MLS`, `HIGARDI_MALE.MLS`, `SAVANT_TROOPER.MLS`, and `SPIDER.MLS`:
  - `IDLE`, `WALK`, `ATTACK_CLOSE` / `ATTACK_SWING` / `ATTACK_MELEE` / `ATTACK_THRUST`, `GET_HIT` (`crab_pain`), and `DIE` (`gib_03`) each reference independent `.MON` morph-target mesh files under `Data/Monsters/` with independent vertex/polygon topologies and frame counts.

## Verified Class Specialty Item Categories (Milestone 14)

### 29. `ITEMS.DBS` Instruments, Gadgets, Stix/Bombs, Potions, Powders & Scrolls
- Verified counts & sample IDs directly against `Data/Databases/ITEMS.DBS`:
  - `cat=13` (**29** Instruments): `#320 Pipes of Doom`, `#321 Chromatic Lyre`, `#324 Poet's Lute`, `#326 Angel's Tongue`, `#327 Siren's Wail`.
  - `cat=14` (**53** Gadgets): `#683 Lightning Rod`, `#684 Jack in the Box`, `#685 Searchlight`, `#690 Forcefield Generator`.
  - `cat=15` (**10** Stix/Bombs): `#100 Icicle Stix`, `#101 Fire Stix`, `#102 Rocket Stix`, `#429 Resurrection Powder`.
  - `cat=16` (**24** Potions): `#264 Magic Nectar`, `#317 Pickmeup Potion`, `#335 Potion of Light Heal`, `#336 Potion of Mod. Heal`, `#337 Potion of Hv. Heal`.
  - `cat=18` (**12** Powders): `#357 Devil Dust`, `#358 Faerie Dust`, `#360 Flash Powder`, `#364 Concussion Powder`.
  - `cat=20` (**22** Scrolls): `#385 Scroll of Magic Missiles`, `#389 Scroll of Knock Knock`, `#390 Scroll of Freeze Flesh`, `#396 Scroll of Fireball`, `#408 Scroll of Heal All`.

## Verified Boss `.MLS`/`.MON` Models & Legendary `ITEMS.DBS` IDs (Milestone 15)

### 30. Named Boss Guardians
- Verified directly against `MONSTERS.SLF` & `MONSTERS.DBS`:
  - `GREGOR.MLS` (`MONSTERS.DBS #414`) references `water_scorp_idle.mon` / `water_scorp_walk.mon` (`scale 1.1..1.25`).
  - `CROCODILE_IDLE.MON` (`Steelhide #100`), `SAVANT_TROOPER_IDLE.MON` (`Savant Trooper #417`), `GDEMON_IDLE.MON` (Rapax Demon), and `SORCERESS_IDLE.MON` (`Nebdar #5`).
  - Verified legendary `ITEMS.DBS` drops: `#466 Burning Spear`, `#795 Enchanted Longsword`, `#683 Lightning Rod`, `#815 Dread Spear`, `#679 Dragonhide Cloak`, `#805 Cloak of Many Colors`, `#320 Pipes of Doom`, `#818 Amulet of Nebdar`, `#812 Ring of Power`.

## Open Unknowns for Future Milestones
- `.PVL` placed triggers/switches/zone-portal geometry & automatic level transitions.
- `.OCT` octree spatial partitioning & frustum/portal visibility culling.
- Full `.NSF` bytecode condition/action opcodes (quest fact flags, merchant buy/sell UI, RPC recruitment).
- Original `Wiz8.exe` `.SAV` save-game importer.
