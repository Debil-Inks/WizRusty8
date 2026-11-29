pub mod slf;

use slf::{normalize_vfs_key, SlfArchive, SlfEntry, SlfError};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum VfsError {
    #[error("Wizardry 8 data root does not exist: {0}")]
    MissingRoot(PathBuf),
    #[error("SLF error: {0}")]
    Slf(#[from] SlfError),
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("Virtual file not found: {0}")]
    NotFound(String),
}

#[derive(Debug, Clone)]
enum VfsSource {
    LooseFile(PathBuf),
    Archive { archive_idx: usize, entry: SlfEntry },
}

/// Layered virtual filesystem matching Wizardry 8's resolution priority:
/// 1. `Patches/PATCH.*` archives (highest numeric patch wins)
/// 2. Loose files under the game directory (`Data/...`, `Levels/...`)
/// 3. Base SLF archives (`Data/DATA.SLF`, `Levels/LEVELS.SLF`, `Data/MONSTERS/MONSTERS.SLF`)
#[derive(Debug)]
pub struct Wiz8Vfs {
    root: PathBuf,
    archives: Vec<SlfArchive>,
    index: HashMap<String, VfsSource>,
}

impl Wiz8Vfs {
    pub fn open<P: AsRef<Path>>(game_root: P) -> Result<Self, VfsError> {
        let root = game_root.as_ref().to_path_buf();
        if !root.is_dir() {
            return Err(VfsError::MissingRoot(root));
        }

        let mut vfs = Self {
            root: root.clone(),
            archives: Vec::new(),
            index: HashMap::new(),
        };

        // Layer 1 (lowest priority): base SLF archives
        let base_archives = [
            root.join("Data").join("DATA.SLF"),
            root.join("Levels").join("LEVELS.SLF"),
            root.join("Data").join("MONSTERS").join("MONSTERS.SLF"),
            root.join("Data").join("Sound").join("SOUND.SLF"),
        ];
        for path in &base_archives {
            if path.is_file() {
                vfs.mount_slf(path)?;
            }
        }

        // Layer 2: loose files under Data/ and Levels/
        for sub in ["Data", "Levels"] {
            let dir = root.join(sub);
            if dir.is_dir() {
                vfs.scan_loose_dir(&dir)?;
            }
        }

        // Layer 3 (highest priority): Patches/PATCH.* sorted ascending so higher patch wins
        let patches_dir = root.join("Patches");
        if patches_dir.is_dir() {
            let mut patch_files: Vec<PathBuf> = fs::read_dir(&patches_dir)?
                .filter_map(|e| e.ok().map(|e| e.path()))
                .filter(|p| {
                    p.is_file()
                        && p.file_name()
                            .and_then(|n| n.to_str())
                            .map(|n| n.to_ascii_uppercase().starts_with("PATCH."))
                            .unwrap_or(false)
                })
                .collect();
            patch_files.sort();
            for patch in patch_files {
                vfs.mount_slf(&patch)?;
            }
        }

        log::info!(
            "Mounted Wiz8 VFS from {} ({} archives, {} indexed files)",
            root.display(),
            vfs.archives.len(),
            vfs.index.len()
        );
        Ok(vfs)
    }

    fn mount_slf(&mut self, path: &Path) -> Result<(), VfsError> {
        let archive = SlfArchive::open(path)?;
        let archive_idx = self.archives.len();
        for entry in &archive.entries {
            self.index.insert(
                entry.vfs_key.clone(),
                VfsSource::Archive {
                    archive_idx,
                    entry: entry.clone(),
                },
            );
        }
        self.archives.push(archive);
        Ok(())
    }

    fn scan_loose_dir(&mut self, dir: &Path) -> Result<(), VfsError> {
        for entry in fs::read_dir(dir)? {
            let entry = entry?;
            let path = entry.path();
            if path.is_dir() {
                self.scan_loose_dir(&path)?;
            } else if path.is_file() {
                let ext = path
                    .extension()
                    .and_then(|s| s.to_str())
                    .unwrap_or("")
                    .to_ascii_uppercase();
                if ext == "SLF" {
                    continue;
                }
                if let Ok(rel) = path.strip_prefix(&self.root) {
                    let key = normalize_vfs_key(&rel.to_string_lossy());
                    self.index.insert(key, VfsSource::LooseFile(path));
                }
            }
        }
        Ok(())
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn file_count(&self) -> usize {
        self.index.len()
    }

    pub fn archive_count(&self) -> usize {
        self.archives.len()
    }

    pub fn exists(&self, virtual_path: &str) -> bool {
        self.index.contains_key(&normalize_vfs_key(virtual_path))
    }

    /// Reads a file from the layered VFS. Accepts either `/` or `\` separators, case-insensitive.
    /// Example: `"Data/Options/INTRO_BG_MENU.STI"` or `"Levels/MONASTERY/MONASTERY1.PVL"`.
    pub fn read(&self, virtual_path: &str) -> Result<Vec<u8>, VfsError> {
        let key = normalize_vfs_key(virtual_path);
        match self.index.get(&key) {
            Some(VfsSource::LooseFile(path)) => Ok(fs::read(path)?),
            Some(VfsSource::Archive { archive_idx, entry }) => {
                Ok(self.archives[*archive_idx].read_entry(entry)?)
            }
            None => Err(VfsError::NotFound(virtual_path.to_string())),
        }
    }

    /// Lists all indexed virtual keys matching a prefix and optional suffix (case-insensitive).
    pub fn list(&self, prefix: &str, suffix: Option<&str>) -> Vec<String> {
        let p = normalize_vfs_key(prefix);
        let s = suffix.map(|x| x.to_ascii_uppercase());
        let mut out: Vec<String> = self
            .index
            .keys()
            .filter(|k| {
                k.starts_with(&p) && s.as_ref().map(|suf| k.ends_with(suf)).unwrap_or(true)
            })
            .cloned()
            .collect();
        out.sort();
        out
    }

    /// Finds a texture file by searching a level's BITMAPS directory first, then global Data/Levels fallbacks.
    pub fn resolve_level_texture(&self, level_dir: &str, filename: &str) -> Option<String> {
        let clean = filename.trim();
        if clean.is_empty() || clean.eq_ignore_ascii_case("NoTexture") {
            return None;
        }
        let candidates = [
            format!("{level_dir}/BITMAPS/{clean}"),
            format!("{level_dir}/{clean}"),
            format!("Data/SPELLS/BITMAPS/{clean}"),
            format!("Data/MONSTERS/BITMAPS/{clean}"),
            format!("Data/ITEMS3D/{clean}"),
        ];
        for cand in candidates {
            let key = normalize_vfs_key(&cand);
            if self.index.contains_key(&key) {
                return Some(key);
            }
        }
        // Fallback: search by basename in Levels/*/BITMAPS/
        let target_suffix = format!("/{}", clean.to_ascii_uppercase());
        self.index
            .keys()
            .find(|k| k.starts_with("LEVELS/") && k.ends_with(&target_suffix))
            .cloned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mounts_gog_install_if_present() {
        let root = Path::new(r"E:\GOG Games\Wizardry 8");
        if !root.is_dir() {
            return;
        }
        let vfs = Wiz8Vfs::open(root).expect("mount GOG Wizardry 8");
        assert!(vfs.archive_count() >= 4);
        assert!(vfs.file_count() > 11_000);
        assert!(vfs.exists("Data/Options/INTRO_BG_MENU.STI"));
        assert!(vfs.exists("Levels/MONASTERY/MONASTERY1.PVL"));
        assert!(vfs.exists("Data/Music/Main Menu Theme.mp3"));
        assert!(vfs.exists("Data/Strings/StringData.DAT"));
        let pvls = vfs.list("Levels/", Some(".PVL"));
        assert_eq!(pvls.len(), 34);
    }
}
