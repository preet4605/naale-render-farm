use serde::Serialize;
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

const MAX_PROJECT: u64 = 128 * 1024;
static TEMP_SEQ: AtomicU64 = AtomicU64::new(0);

pub fn read_project(path: &Path) -> Result<super::project::Project, String> {
    let file = File::open(path).map_err(|e| format!("E_READ {}: {e}", path.display()))?;
    if !file.metadata().map_err(|e| e.to_string())?.is_file() {
        return Err("E_PROJECT_FILE: input must be a regular file".into());
    }
    let mut bytes = Vec::new();
    file.take(MAX_PROJECT + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() as u64 > MAX_PROJECT {
        return Err("E_PROJECT_SIZE: project exceeds 128 KiB".into());
    }
    let p: super::project::Project =
        serde_json::from_slice(&bytes).map_err(|e| format!("E_PROJECT_JSON: {e}"))?;
    p.validate()?;
    Ok(p)
}

pub fn json_bytes(value: &impl Serialize) -> Result<Vec<u8>, String> {
    let mut bytes = serde_json::to_vec_pretty(value).map_err(|e| format!("E_SERIALIZE: {e}"))?;
    bytes.push(b'\n');
    Ok(bytes)
}

/// FNV-1a is only a deterministic, non-adversarial cache checksum, not a signature.
pub fn checksum(bytes: &[u8]) -> String {
    let mut h = 0xcbf29ce484222325_u64;
    for &b in bytes {
        h = (h ^ u64::from(b)).wrapping_mul(0x100000001b3);
    }
    format!("{h:016x}")
}

fn sibling(path: &Path) -> Result<PathBuf, String> {
    let name = path
        .file_name()
        .ok_or_else(|| "E_OUTPUT: file path required".to_string())?;
    let number = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let mut temp = name.to_os_string();
    temp.push(format!(".incomplete.{}.{number}", std::process::id()));
    Ok(path.with_file_name(temp))
}

fn read_exact_file(path: &Path, max: usize) -> Result<Option<Vec<u8>>, String> {
    let info = match fs::symlink_metadata(path) {
        Ok(info) => info,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(format!("E_OUTPUT {}: {e}", path.display())),
    };
    if !info.is_file() || info.len() > max as u64 {
        return Err(format!(
            "E_OUTPUT_TYPE {}: expected bounded regular file",
            path.display()
        ));
    }
    let f = File::open(path).map_err(|e| format!("E_OUTPUT {}: {e}", path.display()))?;
    let mut bytes = Vec::new();
    f.take(max as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() > max {
        return Err("E_OUTPUT_SIZE: output exceeds expected size".into());
    }
    Ok(Some(bytes))
}

pub fn get_file(path: &Path, max: usize) -> Result<Option<Vec<u8>>, String> {
    read_exact_file(path, max)
}

/// Publish a fully written sibling via create-if-absent, even if other writers race.
/// A duplicate byte-identical operation is harmless; an incompatible one fails.
pub fn publish(path: &Path, data: &[u8], allow_same: bool) -> Result<bool, String> {
    let existing = || {
        read_exact_file(path, data.len())
            .map_err(|e| format!("E_OUTPUT_EXISTS {}: {e}", path.display()))
    };
    if let Some(old) = existing()? {
        if allow_same && old == data {
            return Ok(false);
        }
        return Err(format!("E_OUTPUT_EXISTS {}: no overwrite", path.display()));
    }
    // Leave interrupted partials inert; try fresh names if the process ID was reused.
    let (temp, mut f) = (0..64)
        .find_map(|_| {
            let temp = sibling(path).ok()?;
            match OpenOptions::new().create_new(true).write(true).open(&temp) {
                Ok(f) => Some(Ok((temp, f))),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => None,
                Err(e) => Some(Err(format!("E_OUTPUT {}: {e}", temp.display()))),
            }
        })
        .ok_or_else(|| "E_OUTPUT: could not reserve a temporary sibling".to_string())??;
    let write_res = f.write_all(data).and_then(|_| f.sync_all());
    drop(f);
    let result = match write_res {
        Err(e) => Err(format!("E_WRITE {}: {e}", path.display())),
        Ok(()) => match fs::hard_link(&temp, path) {
            Ok(()) => {
                #[cfg(unix)]
                if let Ok(parent) = File::open(
                    path.parent()
                        .filter(|p| !p.as_os_str().is_empty())
                        .unwrap_or(Path::new(".")),
                ) {
                    let _ = parent.sync_all();
                }
                Ok(true)
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists && allow_same => {
                match existing() {
                    Ok(Some(old)) if old == data => Ok(false),
                    Ok(_) => Err(format!(
                        "E_OUTPUT_EXISTS {}: concurrent different data",
                        path.display()
                    )),
                    Err(e) => Err(e),
                }
            }
            Err(e) => Err(format!("E_PUBLISH {}: {e}", path.display())),
        },
    };
    let _ = fs::remove_file(&temp);
    result
}
