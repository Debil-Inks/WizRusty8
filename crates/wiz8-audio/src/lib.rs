use rodio::{Decoder, OutputStream, OutputStreamHandle, Sink, Source};
use std::io::Cursor;
use std::time::{Duration, Instant};
use wiz8_vfs::Wiz8Vfs;

/// Authentic Wizardry 8 character voice bark triggers (`Data/Sound/PCS/<SET>/<SET>_NNN.MP3`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VoiceCue {
    CombatStart,
    AttackCrit,
    LowHp,
    SecretFound,
    TrapDisarmed,
    LevelUp,
    Victory,
}

impl VoiceCue {
    pub const ALL: [Self; 7] = [
        Self::CombatStart,
        Self::AttackCrit,
        Self::LowHp,
        Self::SecretFound,
        Self::TrapDisarmed,
        Self::LevelUp,
        Self::Victory,
    ];

    pub fn clip_number(self) -> u16 {
        match self {
            Self::CombatStart => 0,
            Self::AttackCrit => 6,
            Self::LowHp => 12,
            Self::SecretFound => 18,
            Self::TrapDisarmed => 24,
            Self::LevelUp => 30,
            Self::Victory => 36,
        }
    }
}

/// 6 distinct iconic Wizardry 8 PC voice personalities mapped to party slots 1..6.
pub const PARTY_VOICE_SETS: [&str; 6] = [
    "M_BURLY10",
    "F_AGGR10",
    "M_LAID10",
    "F_CUN10",
    "M_KIND10",
    "F_INTELL10",
];

/// Audio engine wrapping `rodio` for Wizardry 8 MP3 music tracks and WAV sound effects.
pub struct AudioEngine {
    _stream: Option<OutputStream>,
    handle: Option<OutputStreamHandle>,
    music_sink: Option<Sink>,
    ambient_sink: Option<Sink>,
    muted: bool,
    master_volume: f32,
    music_volume: f32,
    sfx_volume: f32,
    ambient_volume: f32,
    current_track: Option<String>,
    current_ambient: Option<String>,
    last_voice_bark: Option<Instant>,
}

impl AudioEngine {
    pub fn new() -> Self {
        match OutputStream::try_default() {
            Ok((stream, handle)) => {
                log::info!("Audio output initialized (rodio)");
                Self {
                    _stream: Some(stream),
                    handle: Some(handle),
                    music_sink: None,
                    ambient_sink: None,
                    muted: false,
                    master_volume: 0.70,
                    music_volume: 0.60,
                    sfx_volume: 0.80,
                    ambient_volume: 0.45,
                    current_track: None,
                    current_ambient: None,
                    last_voice_bark: None,
                }
            }
            Err(e) => {
                log::warn!("Audio output unavailable ({e}); continuing muted");
                Self {
                    _stream: None,
                    handle: None,
                    music_sink: None,
                    ambient_sink: None,
                    muted: true,
                    master_volume: 0.70,
                    music_volume: 0.60,
                    sfx_volume: 0.80,
                    ambient_volume: 0.45,
                    current_track: None,
                    current_ambient: None,
                    last_voice_bark: None,
                }
            }
        }
    }

    fn effective_music_vol(&self) -> f32 {
        if self.muted { 0.0 } else { (self.master_volume * self.music_volume).clamp(0.0, 1.0) }
    }

    fn effective_sfx_vol(&self) -> f32 {
        if self.muted { 0.0 } else { (self.master_volume * self.sfx_volume).clamp(0.0, 1.0) }
    }

    fn effective_ambient_vol(&self) -> f32 {
        if self.muted { 0.0 } else { (self.master_volume * self.ambient_volume).clamp(0.0, 1.0) }
    }

    fn apply_sink_volumes(&self) {
        if let Some(sink) = &self.music_sink {
            sink.set_volume(self.effective_music_vol());
        }
        if let Some(sink) = &self.ambient_sink {
            sink.set_volume(self.effective_ambient_vol());
        }
    }

    pub fn set_volumes(&mut self, master: f32, music: f32, sfx: f32, ambient: f32) {
        self.master_volume = master.clamp(0.0, 1.0);
        self.music_volume = music.clamp(0.0, 1.0);
        self.sfx_volume = sfx.clamp(0.0, 1.0);
        self.ambient_volume = ambient.clamp(0.0, 1.0);
        self.apply_sink_volumes();
    }

    pub fn master_volume(&self) -> f32 {
        self.master_volume
    }

    pub fn music_volume(&self) -> f32 {
        self.music_volume
    }

    pub fn sfx_volume(&self) -> f32 {
        self.sfx_volume
    }

    pub fn ambient_volume(&self) -> f32 {
        self.ambient_volume
    }

    pub fn play_music_from_vfs(&mut self, vfs: &Wiz8Vfs, virtual_path: &str) {
        if self.current_track.as_deref() == Some(virtual_path) {
            return;
        }
        let Some(handle) = &self.handle else {
            return;
        };
        let bytes = match vfs.read(virtual_path) {
            Ok(b) => b,
            Err(e) => {
                log::warn!("Could not load music '{virtual_path}': {e}");
                return;
            }
        };
        let decoder = match Decoder::new(Cursor::new(bytes)) {
            Ok(d) => d.repeat_infinite(),
            Err(e) => {
                log::warn!("Could not decode music '{virtual_path}': {e}");
                return;
            }
        };
        if let Some(old) = self.music_sink.take() {
            old.stop();
        }
        match Sink::try_new(handle) {
            Ok(sink) => {
                sink.set_volume(self.effective_music_vol());
                sink.append(decoder);
                self.music_sink = Some(sink);
                self.current_track = Some(virtual_path.to_string());
                log::info!("Playing music: {virtual_path}");
            }
            Err(e) => log::warn!("Could not create music sink: {e}"),
        }
    }

    pub fn play_sfx_from_vfs(&self, vfs: &Wiz8Vfs, virtual_path: &str) {
        let vol = self.effective_sfx_vol();
        if vol <= 0.001 {
            return;
        }
        let Some(handle) = &self.handle else {
            return;
        };
        let Ok(bytes) = vfs.read(virtual_path) else {
            return;
        };
        let Ok(decoder) = Decoder::new(Cursor::new(bytes)) else {
            return;
        };
        if let Ok(sink) = Sink::try_new(handle) {
            sink.set_volume(vol);
            sink.append(decoder);
            sink.detach();
        }
    }

    /// Plays a looping environmental ambient WAV from `SOUND.SLF` (beach waves, swamp, wind, cave drips).
    pub fn play_ambient_from_vfs(&mut self, vfs: &Wiz8Vfs, virtual_path: &str) {
        if self.current_ambient.as_deref() == Some(virtual_path) {
            return;
        }
        let Some(handle) = &self.handle else {
            return;
        };
        let bytes = match vfs.read(virtual_path) {
            Ok(b) => b,
            Err(e) => {
                log::warn!("Could not load ambient '{virtual_path}': {e}");
                return;
            }
        };
        let decoder = match Decoder::new(Cursor::new(bytes)) {
            Ok(d) => d.repeat_infinite(),
            Err(e) => {
                log::warn!("Could not decode ambient '{virtual_path}': {e}");
                return;
            }
        };
        if let Some(old) = self.ambient_sink.take() {
            old.stop();
        }
        if let Ok(sink) = Sink::try_new(handle) {
            sink.set_volume(self.effective_ambient_vol());
            sink.append(decoder);
            self.ambient_sink = Some(sink);
            self.current_ambient = Some(virtual_path.to_string());
            log::info!("Playing ambient loop: {virtual_path}");
        }
    }

    pub fn stop_ambient(&mut self) {
        if let Some(old) = self.ambient_sink.take() {
            old.stop();
        }
        self.current_ambient = None;
    }

    pub fn toggle_mute(&mut self) -> bool {
        self.muted = !self.muted;
        self.apply_sink_volumes();
        self.muted
    }

    pub fn set_muted(&mut self, muted: bool) {
        self.muted = muted;
        self.apply_sink_volumes();
    }

    pub fn is_muted(&self) -> bool {
        self.muted
    }

    pub fn play_sfx(&self, vfs: &Wiz8Vfs, kind: SfxKind) {
        self.play_sfx_from_vfs(vfs, kind.vfs_path());
    }

    /// Plays an authentic Wizardry 8 PC voice bark MP3 from `Data/Sound/PCS/` with anti-spam cooldown.
    pub fn play_voice_bark(&mut self, vfs: &Wiz8Vfs, hero_slot: usize, cue: VoiceCue) {
        let vol = self.effective_sfx_vol();
        if vol <= 0.001 {
            return;
        }
        let now = Instant::now();
        if let Some(prev) = self.last_voice_bark {
            if now.duration_since(prev) < Duration::from_millis(2400) {
                return;
            }
        }
        let Some(handle) = &self.handle else {
            return;
        };
        let set = PARTY_VOICE_SETS[hero_slot % PARTY_VOICE_SETS.len()];
        let num = cue.clip_number();
        let path = format!("Data/Sound/PCS/{set}/{set}_{num:03}.MP3");
        let Ok(bytes) = vfs.read(&path) else {
            return;
        };
        let Ok(decoder) = Decoder::new(Cursor::new(bytes)) else {
            return;
        };
        if let Ok(sink) = Sink::try_new(handle) {
            sink.set_volume(vol);
            sink.append(decoder);
            sink.detach();
            self.last_voice_bark = Some(now);
        }
    }

    /// Plays an authentic surface-matched footstep WAV from `SOUND.SLF` at subtle stride volume.
    /// When `in_water` is true, plays wading splash footsteps!
    pub fn play_footstep(&self, vfs: &Wiz8Vfs, level_key: &str, step_index: usize, in_water: bool) {
        let vol = self.effective_sfx_vol() * 0.45;
        if vol <= 0.001 {
            return;
        }
        let Some(handle) = &self.handle else {
            return;
        };
        let u = level_key.to_ascii_uppercase();
        let variant = (step_index % 4) + 1;
        let path = if in_water {
            format!("Data/Sound/FOOTSTEPS/SHALLOWWATER/STEP_LARGECAVE_SHALLOWWATER_0{variant}.WAV")
        } else if u.contains("MONASTERY1") || u.contains("BAYJIN") {
            format!("Data/Sound/FOOTSTEPS/SAND/STEP_LARGECAVE_SAND_0{variant}.WAV")
        } else if u.contains("TRYNNIE") || u.contains("SWAMP") || u.contains("CONNECTIVE") {
            format!("Data/Sound/FOOTSTEPS/GRASS/STEP_LARGECAVE_GRASS_0{variant}.WAV")
        } else {
            format!("Data/Sound/FOOTSTEPS/STONE/STEP_LARGECAVE_STONE_0{variant}.WAV")
        };
        let Ok(bytes) = vfs.read(&path) else {
            return;
        };
        let Ok(decoder) = Decoder::new(Cursor::new(bytes)) else {
            return;
        };
        if let Ok(sink) = Sink::try_new(handle) {
            sink.set_volume(vol);
            sink.append(decoder);
            sink.detach();
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SfxKind {
    UiClick,
    MenuSwoosh,
    SwordSwing,
    WeaponHit,
    MagicCast,
    UtilitySpell,
    AlchemyBrew,
    CashTrade,
    JournalEntry,
    FallImpact,
    ErrorBeep,
    EndTurnChime,
    ChestOpen,
    DoorOpen,
    LevelUp,
    LockPin,
    LockSuccess,
    LockFail,
    ForceSuccess,
    ForceFail,
    LeverPull,
}

impl SfxKind {
    pub const ALL: [Self; 21] = [
        Self::UiClick,
        Self::MenuSwoosh,
        Self::SwordSwing,
        Self::WeaponHit,
        Self::MagicCast,
        Self::UtilitySpell,
        Self::AlchemyBrew,
        Self::CashTrade,
        Self::JournalEntry,
        Self::FallImpact,
        Self::ErrorBeep,
        Self::EndTurnChime,
        Self::ChestOpen,
        Self::DoorOpen,
        Self::LevelUp,
        Self::LockPin,
        Self::LockSuccess,
        Self::LockFail,
        Self::ForceSuccess,
        Self::ForceFail,
        Self::LeverPull,
    ];

    pub fn vfs_path(self) -> &'static str {
        match self {
            Self::UiClick => "Data/Sound/MISC/INTERFACE CLICK 01.WAV",
            Self::MenuSwoosh => "Data/Sound/MISC/INTERFACE SWOOSH 01.WAV",
            Self::SwordSwing => "Data/Sound/COMBAT/ATTACK_SWORD_LARGE.WAV",
            Self::WeaponHit => "Data/Sound/COMBAT/ANIMAL_SHELL_HIT_BLADE_LARGE.WAV",
            Self::MagicCast => "Data/Sound/COMBAT/MAGIC_HIT_SOUND.WAV",
            Self::UtilitySpell => "Data/Sound/MISC/GENERALMAGIC.WAV",
            Self::AlchemyBrew => "Data/Sound/MISC/FOUNTAIN_MAGIC.WAV",
            Self::CashTrade => "Data/Sound/MISC/CASH TRANSACTION.WAV",
            Self::JournalEntry => "Data/Sound/MISC/JOURNAL ENTRY.WAV",
            Self::FallImpact => "Data/Sound/MISC/FALL IMPACT.WAV",
            Self::ErrorBeep => "Data/Sound/MISC/ERRORBEEP.WAV",
            Self::EndTurnChime => "Data/Sound/MISC/ENDTURNCHIME.WAV",
            Self::ChestOpen => "Data/Sound/AMBIENTS/CHEST OPEN 01.WAV",
            Self::DoorOpen => "Data/Sound/AMBIENTS/DOOR STONE OPEN.WAV",
            Self::LevelUp => "Data/Sound/MISC/GAINLEVEL.WAV",
            Self::LockPin => "Data/Sound/MISC/LOCK_PIN_FALLING.WAV",
            Self::LockSuccess => "Data/Sound/MISC/LOCK_PICKING_SUCCESS.WAV",
            Self::LockFail => "Data/Sound/MISC/LOCK_OPEN_FAIL.WAV",
            Self::ForceSuccess => "Data/Sound/MISC/LOCK_FORCING_SUCCESSFUL.WAV",
            Self::ForceFail => "Data/Sound/MISC/LOCK_FORCING_FAIL.WAV",
            Self::LeverPull => "Data/Sound/AMBIENTS/SWITCH LEVER 01.WAV",
        }
    }
}

impl Default for AudioEngine {
    fn default() -> Self {
        Self::new()
    }
}

/// Maps a Wizardry 8 level VFS key to a verified looping `SOUND.SLF` ambient WAV.
pub fn ambient_for_level(level_key: &str) -> &'static str {
    let u = level_key.to_ascii_uppercase();
    if u.contains("MONASTERY1") || u.contains("BAYJIN") {
        "Data/Sound/AMBIENTS/AMB WATER BEACH 01.WAV"
    } else if u.contains("SWAMP") {
        "Data/Sound/AMBIENTS/AMB SWAMP 01.WAV"
    } else if u.contains("ARNIKA")
        || u.contains("TRYNNIE")
        || u.contains("CONNECTIVE")
        || u.contains("CAMP")
        || u.contains("MOUNTAINPASS")
        || u.contains("RAPAXEXTERIOR")
        || u.contains("ASCENSION")
    {
        "Data/Sound/AMBIENTS/AMB WIND 01.WAV"
    } else {
        "Data/Sound/AMBIENTS/AMB WATER DRIPPING IN CAVE.WAV"
    }
}

/// Maps a Wizardry 8 level VFS key (e.g. `LEVELS/MONASTERY/MONASTERY1.PVL`) to a fitting MP3 track.
pub fn music_for_level(level_key: &str) -> &'static str {
    let u = level_key.to_ascii_uppercase();
    if u.contains("ARNIKA") && !u.contains("ROAD") && !u.contains("STARTER") && !u.contains("TRYNTON") {
        "Data/Music/Arnika Theme.mp3"
    } else if u.contains("TRYNNIE") {
        "Data/Music/Trynton.mp3"
    } else if u.contains("RAPAX") || u.contains("RIFT") {
        "Data/Music/Rapax.mp3"
    } else if u.contains("CAMP") {
        "Data/Music/Umpani.mp3"
    } else if u.contains("MARTEN") {
        "Data/Music/T-Rang.mp3"
    } else if u.contains("CIRCLE") || u.contains("ASCENSION") {
        "Data/Music/Cosmic Circle.mp3"
    } else if u.contains("CONNECTIVE") || u.contains("SWAMP") || u.contains("BAYJIN") || u.contains("MOUNTAINPASS") {
        "Data/Music/Outdoor Area.mp3"
    } else {
        "Data/Music/Outdoor 2.mp3"
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn verifies_sound_slf_sfx_and_water_footsteps() {
        let gog = Path::new(r"E:\GOG Games\Wizardry 8");
        if !gog.exists() {
            return;
        }
        let vfs = Wiz8Vfs::open(gog).expect("open VFS");
        for set in PARTY_VOICE_SETS {
            for cue in VoiceCue::ALL {
                let num = cue.clip_number();
                let vp = format!("Data/Sound/PCS/{set}/{set}_{num:03}.MP3");
                assert!(vfs.exists(&vp), "missing PC voice bark in VFS: {vp}");
            }
        }
        for v in 1..=4 {
            let wp = format!(
                "Data/Sound/FOOTSTEPS/SHALLOWWATER/STEP_LARGECAVE_SHALLOWWATER_0{v}.WAV"
            );
            assert!(vfs.exists(&wp), "missing shallow water footstep: {wp}");
        }
        for kind in SfxKind::ALL {
            assert!(
                vfs.exists(kind.vfs_path()),
                "missing SFX in SOUND.SLF: {}",
                kind.vfs_path()
            );
        }
    }
}
