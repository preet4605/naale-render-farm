//! Local, no-replacement publishing. Only checkpoint.json commits a kit.
//!
//! Retry with the same recipe to fill missing artifacts. Existing artifact bytes
//! must all match; a conflicting artifact or an incomplete committed kit is
//! never repaired in place. An interrupted stage can leave an unreferenced
//! .sculta-kit-*.tmp file; retries ignore it rather than trust or delete it.
//!
//! The output directory and its ancestors must stay under one local writer's
//! control. Path checks are not a sandbox against concurrent directory swaps.
//! Atomic no-replace publication requires filesystem support for hard links.

use std::collections::BTreeMap;
use std::fs::{self, File, OpenOptions};
use std::io::{ErrorKind, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

const ARTIFACTS: [&str; 5] = [
    "recipe.json",
    "scene.sculta",
    "scene.glb",
    "collision.json",
    "manifest.json",
];
const CHECKPOINT: &str = "checkpoint.json";
static NEXT_TEMP: AtomicUsize = AtomicUsize::new(0);

fn checked_files<'a>(
    files: &'a BTreeMap<&'static str, Vec<u8>>,
) -> Result<Vec<(&'static str, &'a [u8])>, String> {
    if files.len() != ARTIFACTS.len() + 1 {
        return Err("expected exactly the six fixed kit artifact names".into());
    }
    ARTIFACTS
        .into_iter()
        .chain([CHECKPOINT])
        .map(|name| {
            files
                .get(name)
                .map(|bytes| (name, bytes.as_slice()))
                .ok_or_else(|| format!("missing expected kit artifact {name}"))
        })
        .collect()
}

fn is_plain(meta: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        // Reject junctions and other reparse points in addition to symlinks.
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0400;
        if meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return false;
        }
    }
    !meta.file_type().is_symlink()
}

fn checked_dir(path: &Path, create: bool) -> Result<PathBuf, String> {
    if path.as_os_str().is_empty() {
        return Err("kit directory path is empty".into());
    }
    let full = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()
            .map_err(|e| format!("get working directory: {e}"))?
            .join(path)
    };
    if !full.is_absolute() {
        return Err(format!("use a fully qualified kit directory: {}", path.display()));
    }

    let mut dir = PathBuf::new();
    let mut parts = full.components();
    while let Some(part) = parts.next() {
        match part {
            Component::Prefix(_) => {
                dir.push(part.as_os_str());
                continue;
            }
            Component::ParentDir => {
                // Each traversed component was already checked, even if later popped.
                dir.pop();
                continue;
            }
            Component::CurDir => continue,
            _ => dir.push(part.as_os_str()),
        }
        let open_dir = |e| format!("open kit directory {}: {e}", dir.display());
        let meta = match fs::symlink_metadata(&dir) {
            Ok(meta) => meta,
            Err(e)
                if create
                    && e.kind() == ErrorKind::NotFound
                    && matches!(part, Component::Normal(_))
                    && !parts.clone().any(|next| next == Component::ParentDir) =>
            {
                match fs::create_dir(&dir) {
                    Ok(()) => {
                        if let Some(parent) = dir.parent() {
                            sync_dir(parent)?;
                        }
                    }
                    Err(e) if e.kind() == ErrorKind::AlreadyExists => {}
                    Err(e) => return Err(format!("create kit directory {}: {e}", dir.display())),
                }
                fs::symlink_metadata(&dir).map_err(open_dir)?
            }
            Err(e) => return Err(open_dir(e)),
        };
        if !meta.is_dir() || !is_plain(&meta) {
            return Err(format!(
                "expected a real kit directory, not a symlink or other entry: {}",
                dir.display()
            ));
        }
    }
    Ok(dir)
}

#[cfg(unix)]
fn sync_dir(dir: &Path) -> Result<(), String> {
    File::open(dir)
        .and_then(|f| f.sync_all())
        .map_err(|e| format!("sync kit directory {}: {e}", dir.display()))
}

// std does not portably expose directory sync. File data is synced, but the
// link ordering is guaranteed across process interruption only on these targets.
#[cfg(not(unix))]
fn sync_dir(_dir: &Path) -> Result<(), String> {
    Ok(())
}

pub(super) fn verify_dir(dir: &Path) -> Result<PathBuf, String> {
    checked_dir(dir, false)
}

// Missing is distinct from invalid. Byte comparisons are bounded by the
// regenerated data and don't allocate a second copy of an existing artifact.
fn matches_file(path: &Path, expected: &[u8]) -> Result<bool, String> {
    let meta = match fs::symlink_metadata(path) {
        Ok(meta) => meta,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(format!("inspect kit artifact {}: {e}", path.display())),
    };
    if !meta.is_file() || !is_plain(&meta) {
        return Err(format!(
            "expected a regular kit artifact, not a symlink or other entry: {}",
            path.display()
        ));
    }
    let mismatch = || {
        format!(
            "kit artifact does not match requested bytes: {} (use a different output directory for a different kit)",
            path.display()
        )
    };
    if meta.len() != expected.len() as u64 {
        return Err(mismatch());
    }
    let read_error = |e| format!("read kit artifact {}: {e}", path.display());
    let mut file = File::open(path).map_err(read_error)?;
    let mut chunk = [0; 16 * 1024];
    for bytes in expected.chunks(chunk.len()) {
        let part = &mut chunk[..bytes.len()];
        file.read_exact(part).map_err(read_error)?;
        if part != bytes {
            return Err(mismatch());
        }
    }
    if file.read(&mut chunk[..1]).map_err(read_error)? != 0 {
        return Err(mismatch());
    }
    Ok(true)
}

struct Stage(PathBuf);

impl Stage {
    fn create(dir: &Path) -> Result<(Self, File), String> {
        for _ in 0..128 {
            let seq = NEXT_TEMP.fetch_add(1, Ordering::Relaxed);
            let path = dir.join(format!(".sculta-kit-{}-{seq}.tmp", std::process::id()));
            match OpenOptions::new().write(true).create_new(true).open(&path) {
                Ok(file) => return Ok((Self(path), file)),
                Err(e) if e.kind() == ErrorKind::AlreadyExists => {}
                Err(e) => return Err(format!("create kit stage {}: {e}", path.display())),
            }
        }
        Err(format!("no unused kit stage filename in {}", dir.display()))
    }
}

impl Drop for Stage {
    fn drop(&mut self) {
        // Clean up only the temporary file successfully created by this attempt.
        let _ = fs::remove_file(&self.0);
    }
}

fn publish_artifact(dir: &Path, name: &str, bytes: &[u8]) -> Result<(), String> {
    let (stage, mut file) = Stage::create(dir)?;
    let written = file.write_all(bytes).and_then(|()| file.sync_all());
    drop(file);
    written.map_err(|e| format!("write kit stage {}: {e}", stage.0.display()))?;
    if !matches_file(&stage.0, bytes)? {
        return Err(format!("kit stage disappeared: {}", stage.0.display()));
    }

    let destination = dir.join(name);
    // Unlike rename, hard_link can never replace an existing destination.
    fs::hard_link(&stage.0, &destination).map_err(|e| {
        format!(
            "could not publish kit artifact without replacing existing paths: {}: {e}",
            destination.display()
        )
    })
}

pub(super) fn publish(
    dir: &Path,
    files: &BTreeMap<&'static str, Vec<u8>>,
) -> Result<&'static str, String> {
    let expected = checked_files(files)?;
    let dir = checked_dir(dir, true)?;

    // Preflight the entire bundle before writing anything into the output
    // directory, even if the checkpoint already appears to be complete.
    let mut missing = Vec::new();
    for (name, bytes) in expected {
        if !matches_file(&dir.join(name), bytes)? {
            missing.push((name, bytes));
        }
    }

    let Some((last, checkpoint_bytes)) = missing.pop() else {
        return Ok("unchanged");
    };
    if last != CHECKPOINT {
        return Err(format!(
            "committed kit is missing {last}; leaving it untouched: {}",
            dir.display()
        ));
    }
    let status = if missing.len() == ARTIFACTS.len() {
        "published"
    } else {
        "resumed"
    };

    for (name, bytes) in missing {
        publish_artifact(&dir, name, bytes)?;
    }
    // Seal data names before exposing the commit marker. On Unix, sync the
    // marker's directory entry too before reporting a successful new commit.
    sync_dir(&dir)?;
    publish_artifact(&dir, CHECKPOINT, checkpoint_bytes)?;
    sync_dir(&dir)?;
    Ok(status)
}

pub(super) fn verify_files(
    dir: &Path,
    files: &BTreeMap<&'static str, Vec<u8>>,
) -> Result<(), String> {
    let expected = checked_files(files)?;
    let dir = verify_dir(dir)?;
    // Verify the marker first. Never take filenames from the manifest.
    for (name, bytes) in expected.into_iter().rev() {
        if !matches_file(&dir.join(name), bytes)? {
            return Err(format!("missing kit artifact {name} in {}", dir.display()));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{publish, publish_artifact, verify_files, ARTIFACTS, CHECKPOINT, NEXT_TEMP};
    use std::collections::BTreeMap;
    use std::fs;
    use std::io::ErrorKind;
    use std::path::PathBuf;
    use std::sync::atomic::Ordering;

    struct TestRoot(PathBuf);

    impl TestRoot {
        fn new() -> Self {
            let parent = std::env::temp_dir()
                .canonicalize()
                .expect("resolve test temp directory");
            loop {
                let seq = NEXT_TEMP.fetch_add(1, Ordering::Relaxed);
                let path = parent.join(format!("sculta-kit-test-{}-{seq}", std::process::id()));
                match fs::create_dir(&path) {
                    Ok(()) => return Self(path),
                    Err(e) if e.kind() == ErrorKind::AlreadyExists => {}
                    Err(e) => panic!("create test directory {}: {e}", path.display()),
                }
            }
        }
    }

    impl Drop for TestRoot {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn bundle() -> BTreeMap<&'static str, Vec<u8>> {
        ARTIFACTS
            .into_iter()
            .chain([CHECKPOINT])
            .map(|name| (name, name.as_bytes().to_vec()))
            .collect()
    }

    #[test]
    fn interruption_before_checkpoint_resumes_only_matching_artifacts() {
        let root = TestRoot::new();
        let files = bundle();
        // Deterministic cut: two complete promoted data files, one torn stage,
        // and no commit marker.
        for name in ARTIFACTS.into_iter().take(2) {
            publish_artifact(&root.0, name, &files[name]).expect("publish initial artifact");
        }
        let stage = root.0.join(".sculta-kit-interrupted.tmp");
        fs::write(&stage, b"half-written").expect("simulate torn stage");
        assert!(verify_files(&root.0, &files)
            .expect_err("no marker; not a complete kit")
            .contains(CHECKPOINT));

        assert_eq!(publish(&root.0, &files).expect("resume"), "resumed");
        verify_files(&root.0, &files).expect("verify resumed kit");
        assert_eq!(
            fs::read(stage).expect("prior stage retained"),
            b"half-written"
        );
        assert_eq!(publish(&root.0, &files).expect("repeat"), "unchanged");
    }

    #[test]
    fn same_length_stale_partial_is_left_untouched() {
        let root = TestRoot::new();
        let files = bundle();
        let path = root.0.join("manifest.json");
        let stale = vec![b'x'; files["manifest.json"].len()];
        fs::write(&path, &stale).expect("place stale artifact after missing earlier artifacts");

        let error = publish(&root.0, &files).expect_err("refuse stale artifact");
        assert!(error.contains("manifest.json"), "{error}");
        assert_eq!(fs::read(path).expect("prior artifact retained"), stale);
        assert!(!root.0.join(CHECKPOINT).exists());
        assert!(!root.0.join("recipe.json").exists());
    }

    #[test]
    fn committed_bundle_cannot_be_overwritten_or_silently_repaired() {
        let root = TestRoot::new();
        let dir = root.0.join("nested").join("output");
        let files = bundle();
        assert_eq!(publish(&dir, &files).expect("first build"), "published");
        let mut new = bundle();
        new.get_mut("scene.glb").expect("fixture includes GLB")[0] = b'x';

        assert!(publish(&dir, &new).is_err());
        verify_files(&dir, &files).expect("original bundle unchanged");
        assert!(verify_files(&dir, &new).is_err());

        fs::remove_file(dir.join("scene.glb")).expect("simulate damaged committed bundle");
        assert!(publish(&dir, &files)
            .expect_err("checkpoint already present")
            .contains("committed"));
        assert!(!dir.join("scene.glb").exists());
        assert_eq!(
            fs::read(dir.join(CHECKPOINT)).expect("marker retained"),
            files[CHECKPOINT]
        );
    }

    #[test]
    fn promotion_itself_never_replaces_an_existing_path() {
        let root = TestRoot::new();
        let path = root.0.join("scene.glb");
        fs::write(&path, b"other writer").expect("simulated collision after preflight");

        assert!(publish_artifact(&root.0, "scene.glb", b"new").is_err());
        assert_eq!(fs::read(path).expect("existing file retained"), b"other writer");
        assert_eq!(fs::read_dir(root.0.clone()).expect("list output").count(), 1);
    }

    #[test]
    fn path_outside_fixed_artifact_set_is_rejected_before_writes() {
        let root = TestRoot::new();
        let dir = root.0.join("output");
        let mut files = bundle();
        files.remove("scene.glb");
        files.insert("../unexpected", vec![1]);
        assert!(publish(&dir, &files).is_err());
        assert!(!dir.exists());
        assert!(!root.0.join("unexpected").exists());
    }

    #[cfg(unix)]
    #[test]
    fn dangling_artifact_and_ancestor_symlinks_are_not_followed() {
        use std::os::unix::fs::symlink;

        let root = TestRoot::new();
        let files = bundle();
        let dir = root.0.join("target");
        fs::create_dir(&dir).expect("target directory");
        let link = root.0.join("symlink");
        symlink(&dir, &link).expect("symlink ancestor");
        assert!(publish(&link.join("child"), &files).is_err());
        assert!(publish(&link.join(""), &files).is_err());
        assert!(!dir.join("child").exists());

        let victim = root.0.join("missing");
        symlink(&victim, dir.join("scene.glb")).expect("dangling artifact symlink");
        assert!(publish(&dir, &files).is_err());
        assert!(!victim.exists());
        assert!(!dir.join("recipe.json").exists());
    }
}
