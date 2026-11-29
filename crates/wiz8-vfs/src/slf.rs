use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use thiserror::Error;

pub const SLF_HEADER_SIZE: usize = 532;
pub const SLF_ENTRY_SIZE: usize = 280;

#[derive(Debug, Error)]
pub enum SlfError {
    #[error("I/O error reading SLF archive {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("SLF archive {path} is truncated or malformed: {reason}")]
    Malformed { path: PathBuf, reason: String },
}

#[derive(Debug, Clone)]
pub struct SlfHeader {
    pub lib_name: String,
    pub path_to_library: String,
    pub num_entries: u32,
    pub used: u32,
    pub sort: u16,
    pub version: u16,
    pub contains_subdirectories: bool,
}

#[derive(Debug, Clone)]
pub struct SlfEntry {
    /// Relative path inside the SLF archive (e.g. `OPTIONS\INTRO_BG_MENU.STI`).
    pub name: String,
    /// Full virtual path including library prefix, normalized to uppercase forward slashes.
    pub vfs_key: String,
    pub offset: u32,
    pub length: u32,
    pub state: u8,
}

#[derive(Debug, Clone)]
pub struct SlfArchive {
    pub path: PathBuf,
    pub header: SlfHeader,
    pub entries: Vec<SlfEntry>,
}

fn read_cstr(bytes: &[u8]) -> String {
    let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    bytes[..end].iter().map(|&b| b as char).collect()
}

pub fn normalize_vfs_key(path: &str) -> String {
    path.trim()
        .replace('\\', "/")
        .trim_start_matches('/')
        .to_ascii_uppercase()
}

impl SlfArchive {
    pub fn open<P: AsRef<Path>>(path: P) -> Result<Self, SlfError> {
        let path_buf = path.as_ref().to_path_buf();
        let mut file = File::open(&path_buf).map_err(|source| SlfError::Io {
            path: path_buf.clone(),
            source,
        })?;
        let file_len = file
            .metadata()
            .map_err(|source| SlfError::Io {
                path: path_buf.clone(),
                source,
            })?
            .len();
        if file_len < SLF_HEADER_SIZE as u64 {
            return Err(SlfError::Malformed {
                path: path_buf,
                reason: format!("file too small ({file_len} bytes)"),
            });
        }

        let mut hdr = [0u8; SLF_HEADER_SIZE];
        file.read_exact(&mut hdr).map_err(|source| SlfError::Io {
            path: path_buf.clone(),
            source,
        })?;

        let lib_name = read_cstr(&hdr[0..256]);
        let path_to_library = read_cstr(&hdr[256..512]);
        let num_entries_i = i32::from_le_bytes(hdr[512..516].try_into().unwrap());
        let used_i = i32::from_le_bytes(hdr[516..520].try_into().unwrap());
        if num_entries_i < 0 || used_i < 0 {
            return Err(SlfError::Malformed {
                path: path_buf,
                reason: format!("negative entry counts ({num_entries_i}, {used_i})"),
            });
        }
        let num_entries = num_entries_i as u32;
        let used = used_i as u32;
        let sort = u16::from_le_bytes(hdr[520..522].try_into().unwrap());
        let version = u16::from_le_bytes(hdr[522..524].try_into().unwrap());
        let contains_subdirectories = hdr[524] != 0;

        let dir_bytes = (num_entries as u64) * (SLF_ENTRY_SIZE as u64);
        if dir_bytes + (SLF_HEADER_SIZE as u64) > file_len {
            return Err(SlfError::Malformed {
                path: path_buf,
                reason: format!(
                    "directory table ({dir_bytes} bytes) exceeds file size ({file_len} bytes)"
                ),
            });
        }

        let dir_offset = file_len - dir_bytes;
        file.seek(SeekFrom::Start(dir_offset))
            .map_err(|source| SlfError::Io {
                path: path_buf.clone(),
                source,
            })?;
        let mut dir_buf = vec![0u8; dir_bytes as usize];
        file.read_exact(&mut dir_buf)
            .map_err(|source| SlfError::Io {
                path: path_buf.clone(),
                source,
            })?;

        let prefix = normalize_vfs_key(&path_to_library);
        let mut entries = Vec::with_capacity(num_entries as usize);
        for i in 0..(num_entries as usize) {
            let chunk = &dir_buf[i * SLF_ENTRY_SIZE..(i + 1) * SLF_ENTRY_SIZE];
            let name = read_cstr(&chunk[0..256]);
            let offset = u32::from_le_bytes(chunk[256..260].try_into().unwrap());
            let length = u32::from_le_bytes(chunk[260..264].try_into().unwrap());
            let state = chunk[264];
            if state != 0 {
                continue;
            }
            if (offset as u64) + (length as u64) > dir_offset {
                return Err(SlfError::Malformed {
                    path: path_buf,
                    reason: format!("entry '{name}' range ({offset}+{length}) exceeds payload"),
                });
            }
            let rel = normalize_vfs_key(&name);
            let vfs_key = if prefix.is_empty() {
                rel
            } else {
                format!("{}/{}", prefix.trim_end_matches('/'), rel)
            };
            entries.push(SlfEntry {
                name,
                vfs_key,
                offset,
                length,
                state,
            });
        }

        Ok(Self {
            path: path_buf,
            header: SlfHeader {
                lib_name,
                path_to_library,
                num_entries,
                used,
                sort,
                version,
                contains_subdirectories,
            },
            entries,
        })
    }

    pub fn read_entry(&self, entry: &SlfEntry) -> Result<Vec<u8>, SlfError> {
        let mut file = File::open(&self.path).map_err(|source| SlfError::Io {
            path: self.path.clone(),
            source,
        })?;
        file.seek(SeekFrom::Start(entry.offset as u64))
            .map_err(|source| SlfError::Io {
                path: self.path.clone(),
                source,
            })?;
        let mut data = vec![0u8; entry.length as usize];
        file.read_exact(&mut data).map_err(|source| SlfError::Io {
            path: self.path.clone(),
            source,
        })?;
        Ok(data)
    }
}
