use rodio::{Decoder, OutputStream, OutputStreamHandle, Sink, Source};
use std::io::Cursor;
use wiz8_vfs::Wiz8Vfs;

/// Audio engine wrapping `rodio` for Wizardry 8 MP3 music tracks and WAV sound effects.
pub struct AudioEngine {
    _stream: Option<OutputStream>,
    handle: Option<OutputStreamHandle>,
    music_sink: Option<Sink>,
    ambient_sink: Option<Sink>,
    muted: bool,
    volume: f32,
    current_track: Option<String>,
    current_ambient: Option<String>,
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
                    volume: 0.45,
                    current_track: None,
                    current_ambient: None,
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
                    volume: 0.0,
                    current_track: None,
                    current_ambient: None,
                }
            }
        }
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
                sink.set_volume(if self.muted { 0.0 } else { self.volume });
                sink.append(decoder);
                self.music_sink = Some(sink);
                self.current_track = Some(virtual_path.to_string());
                log::info!("Playing music: {virtual_path}");
            }
            Err(e) => log::warn!("Could not create music sink: {e}"),
        }
    }

    pub fn play_sfx_from_vfs(&self, vfs: &Wiz8Vfs, virtual_path: &str) {
        if self.muted {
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
            sink.set_volume(self.volume);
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
            sink.set_volume(if self.muted { 0.0 } else { self.volume * 0.35 });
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
        if let Some(sink) = &self.music_sink {
            sink.set_volume(if self.muted { 0.0 } else { self.volume });
        }
        if let Some(sink) = &self.ambient_sink {
            sink.set_volume(if self.muted { 0.0 } else { self.volume * 0.35 });
        }
        self.muted
    }

    pub fn is_muted(&self) -> bool {
        self.muted
    }

    pub fn play_sfx(&self, vfs: &Wiz8Vfs, kind: SfxKind) {
        self.play_sfx_from_vfs(vfs, kind.vfs_path());
    }

    /// Plays an authentic surface-matched footstep WAV from `SOUND.SLF` at subtle stride volume.
    pub fn play_footstep(&self, vfs: &Wiz8Vfs, level_key: &str, step_index: usize) {
        if self.muted {
            return;
        }
        let Some(handle) = &self.handle else {
            return;
        };
        let u = level_key.to_ascii_uppercase();
        let variant = (step_index % 4) + 1;
        let path = if u.contains("MONASTERY1") || u.contains("BAYJIN") {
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
            sink.set_volume(self.volume * 0.45);
            sink.append(decoder);
            sink.detach();
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SfxKind {
    UiClick,
    SwordSwing,
    WeaponHit,
    MagicCast,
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
    pub fn vfs_path(self) -> &'static str {
        match self {
            Self::UiClick => "Data/Sound/MISC/INTERFACE CLICK 01.WAV",
            Self::SwordSwing => "Data/Sound/COMBAT/ATTACK_SWORD_LARGE.WAV",
            Self::WeaponHit => "Data/Sound/COMBAT/ANIMAL_SHELL_HIT_BLADE_LARGE.WAV",
            Self::MagicCast => "Data/Sound/COMBAT/MAGIC_HIT_SOUND.WAV",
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
