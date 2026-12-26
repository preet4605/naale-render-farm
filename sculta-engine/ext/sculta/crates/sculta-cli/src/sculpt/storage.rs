//! Bounded editable packages. Only the final seal marks a complete commit.
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::Path;

pub(super) const LARGE: u64 = 64 * 1024 * 1024;
pub(super) const SMALL: u64 = 2 * 1024 * 1024;
const MARKER: &str = "checkpoint.json";

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Seal {
    schema: u32,
    files: BTreeMap<String, Fingerprint>,
}

#[derive(Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
struct Fingerprint {
    bytes: usize,
    checksum: String,
}

pub(super) fn json<T: Serialize + ?Sized>(data: &T) -> Result<Vec<u8>, String> {
    let mut bytes = serde_json::to_vec(data).map_err(|e| e.to_string())?;
    bytes.push(b'\n');
    Ok(bytes)
}

pub(super) fn decode<T: DeserializeOwned>(bytes: &[u8], what: &str) -> Result<T, String> {
    serde_json::from_slice(bytes).map_err(|e| format!("{what}: {e}"))
}

pub(super) fn read(path: &Path, limit: u64) -> Result<Vec<u8>, String> {
    let meta = fs::symlink_metadata(path).map_err(|e| format!("open {}: {e}", path.display()))?;
    if !meta.is_file() || meta.len() > limit {
        return Err(format!(
            "expected a regular file no larger than {limit} bytes: {}",
            path.display()
        ));
    }
    let mut data = Vec::new();
    File::open(path)
        .and_then(|f| f.take(limit + 1).read_to_end(&mut data))
        .map_err(|e| format!("read {}: {e}", path.display()))?;
    if data.len() as u64 > limit {
        return Err(format!(
            "file grew beyond limit while reading {}",
            path.display()
        ));
    }
    Ok(data)
}

fn fingerprint(bytes: &[u8]) -> Fingerprint {
    Fingerprint {
        bytes: bytes.len(),
        // Local corruption detection only. The verified diff compares native values exactly.
        checksum: format!("{:016x}", crate::fnv1a64(bytes)),
    }
}

// Input checkpoints remain unopened for writing, including their canonical descendant paths.
pub(super) fn separate_output(source: &Path, target: &Path) -> Result<(), String> {
    let source =
        fs::canonicalize(source).map_err(|e| format!("canonical source checkpoint: {e}"))?;
    let parent = target
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let parent = fs::canonicalize(parent).map_err(|e| format!("canonical output parent: {e}"))?;
    let name = target
        .file_name()
        .ok_or("give a fresh output file or directory name")?;
    if parent.join(name).starts_with(&source) {
        return Err("output cannot be the source checkpoint or a path inside it".into());
    }
    Ok(())
}

pub(super) fn fresh_file(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let mut f = OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(path)
        .map_err(|e| format!("create {} without replacing: {e}", path.display()))?;
    f.write_all(bytes)
        .and_then(|()| f.sync_all())
        .map_err(|e| format!("write {}: {e}", path.display()))
}

/// Never overwrite a directory. A failed or interrupted write remains an unsealed candidate.
pub(super) fn publish(dir: &Path, files: BTreeMap<String, Vec<u8>>) -> Result<(), String> {
    if files.is_empty() || files.keys().any(|s| names_are_unsafe(s)) {
        return Err("invalid package payload".into());
    }
    let seal = Seal {
        schema: 1,
        files: files
            .iter()
            .map(|(path, bytes)| (path.clone(), fingerprint(bytes)))
            .collect(),
    };
    let marker = json(&seal)?;
    fs::create_dir(dir).map_err(|e| format!("create fresh directory {}: {e}", dir.display()))?;
    for (name, bytes) in files {
        fresh_file(&dir.join(name), &bytes)?;
    }
    // The marker is written last. Its complete JSON plus exact checksums are required on read.
    fresh_file(&dir.join(MARKER), &marker)?;
    #[cfg(unix)]
    File::open(dir)
        .and_then(|f| f.sync_all())
        .map_err(|e| format!("seal {}: {e}", dir.display()))?;
    Ok(())
}

fn names_are_unsafe(s: &str) -> bool {
    s.is_empty()
        || s == MARKER
        || s.starts_with('.')
        || !s
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b".-_".contains(&b))
}

pub(super) fn verified(
    dir: &Path,
    expected: &[&str],
) -> Result<(BTreeMap<String, Vec<u8>>, String), String> {
    let meta =
        fs::symlink_metadata(dir).map_err(|e| format!("unavailable sculpt directory: {e}"))?;
    if !meta.is_dir() {
        return Err("sculpt package must be a real directory".into());
    }
    let marker =
        read(&dir.join(MARKER), 64 * 1024).map_err(|e| format!("unsealed sculpt package: {e}"))?;
    let seal: Seal = decode(&marker, MARKER)?;
    if seal.schema != 1
        || seal.files.len() != expected.len()
        || expected.iter().any(|key| !seal.files.contains_key(*key))
    {
        return Err("unexpected files in sculpt checkpoint manifest".into());
    }
    let mut out = BTreeMap::new();
    for (name, pristine) in seal.files {
        if names_are_unsafe(&name) || pristine.bytes as u64 > LARGE {
            return Err("unsafe manifest entry".into());
        }
        let bytes = read(&dir.join(&name), (pristine.bytes as u64).max(1))?;
        if fingerprint(&bytes) != pristine {
            return Err(format!("checkpoint checksum mismatch: {name}"));
        }
        out.insert(name, bytes);
    }
    // Stable version tag for one local sealed checkpoint, not cryptographic authentication.
    let checkpoint = format!("sculpt-{:016x}", crate::fnv1a64(&marker));
    Ok((out, checkpoint))
}
