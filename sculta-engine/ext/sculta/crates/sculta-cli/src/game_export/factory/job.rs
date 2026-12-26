//! Native, single-writer job transactions on a local Linux filesystem.
//! A verified cache directory is published before its state pointer. The only
//! legal orphan after a crash is a complete, verifiable immutable object;
//! unpublished staging is never treated as an approval or as a cache hit.

use super::{compile, demo, Recipe};
use crate::game_export::storage;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File, OpenOptions};
use std::io::{self, BufRead, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

const JOB_SCHEMA: &str = "sculta.asset-factory.job.v1";
const SEAL_SCHEMA: &str = "sculta.asset-factory.seal.v1";
const PACK_SCHEMA: &str = "sculta.asset-factory.pack.v1";
// Change the key namespace when the native compiler contract changes.
const KEY_PREFIX: &str = "factory-v1-";
const SEAL_FILE: &str = "factory-seal.json";
const RECIPE_FILE: &str = "recipe.json";
const STATE_FILE: &str = "state.json";
const CACHE: &str = "cache";
const STAGING: &str = ".staging";
const LOCK_FILE: &str = ".writer.lock";
const PAYLOAD_FILES_MAX: usize = 32;
const REQUIRED: &[&str] = &[
    RECIPE_FILE,
    "manifest.json",
    "report.json",
    "bake-layout.json",
    "high.glb",
    "flat-lod0.glb",
    "lod0.glb",
    "lod1.glb",
    "lod2.glb",
    "lod0-normal.png",
    "lod1-normal.png",
    "lod2-normal.png",
];
const PAYLOAD_BYTES_MAX: u64 = 256 * 1024 * 1024;
const PLATFORM: &str = "asset factory requires Linux/glibc and a local filesystem with flock, fsync and atomic no-replace directory rename";
static NONCE: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
enum Status {
    Pending,
    Rejected,
    Approved,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Fingerprint {
    bytes: u64,
    checksum: String,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Asset {
    recipe: Recipe,
    status: Status,
    build_key: String,
    // Retained when a failed recipe is revised, until the next receipt is committed.
    artifact_key: Option<String>,
    rejection: Option<Value>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Artifact {
    asset_id: String,
    status: Status,
    seal: Fingerprint,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Event {
    seq: usize,
    event: String,
    asset_id: Option<String>,
    build_key: Option<String>,
    detail: Option<Value>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct State {
    schema: String,
    profile: String,
    queue: Vec<String>,
    assets: BTreeMap<String, Asset>,
    // All committed receipts, including rejected drafts superseded by a revision.
    artifacts: BTreeMap<String, Artifact>,
    events: Vec<Event>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Seal {
    schema: String,
    asset_id: String,
    build_key: String,
    status: Status,
    rejection: Option<Value>,
    files: BTreeMap<String, Fingerprint>,
}

struct Bundle {
    seal: Seal,
    stamp: Fingerprint,
    files: BTreeMap<String, Vec<u8>>,
}

fn fingerprint(bytes: &[u8]) -> Fingerprint {
    // Bounded local integrity check, not a signature or security boundary.
    Fingerprint {
        bytes: bytes.len() as u64,
        checksum: format!("{:016x}", crate::fnv1a64(bytes)),
    }
}

fn build_key(bytes: &[u8]) -> String {
    format!("{KEY_PREFIX}{:016x}", crate::fnv1a64(bytes))
}

fn valid_key(key: &str) -> bool {
    key.strip_prefix(KEY_PREFIX).is_some_and(|suffix| {
        suffix.len() == 16
            && suffix
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    })
}

fn safe_name(name: &str) -> bool {
    name.len() <= 96
        && name
            .as_bytes()
            .first()
            .is_some_and(u8::is_ascii_alphanumeric)
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
}

fn os_error(action: &str, path: &Path, err: &io::Error) -> String {
    format!("{action} {}: {err}", path.display())
}

fn existing(path: &Path) -> Result<bool, String> {
    match fs::symlink_metadata(path) {
        Ok(_) => Ok(true),
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(err) => Err(os_error("read path metadata", path, &err)),
    }
}

fn real_directory(path: &Path) -> Result<(), String> {
    let meta = fs::symlink_metadata(path).map_err(|e| os_error("open directory", path, &e))?;
    if !meta.is_dir() {
        return Err(format!("expected a real directory at {}", path.display()));
    }
    Ok(())
}

fn canonical_directory(path: &Path) -> Result<PathBuf, String> {
    real_directory(path)?;
    let abs = fs::canonicalize(path).map_err(|e| os_error("resolve directory", path, &e))?;
    if abs.to_str().is_none() {
        return Err("factory paths must be valid UTF-8".into());
    }
    Ok(abs)
}

fn new_path(arg: &str) -> Result<PathBuf, String> {
    let path = Path::new(arg);
    let name = path.file_name().ok_or("expected a fresh named directory")?;
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    // Resolve parent aliases before ruling out any target inside the job.
    let parent =
        fs::canonicalize(parent).map_err(|e| os_error("resolve output parent", parent, &e))?;
    let target = canonical_directory(&parent)?.join(name);
    if existing(&target)? {
        return Err(format!("refusing to overwrite {}", target.display()));
    }
    Ok(target)
}

fn fresh_dir(path: &Path) -> Result<(), String> {
    fs::create_dir(path).map_err(|e| os_error("create directory", path, &e))
}

fn sync_dir(path: &Path) -> Result<(), String> {
    File::open(path)
        .and_then(|dir| dir.sync_all())
        .map_err(|e| os_error("sync directory", path, &e))
}

fn nonce_name(prefix: &str) -> String {
    format!(
        "{prefix}{}-{}",
        std::process::id(),
        NONCE.fetch_add(1, Ordering::Relaxed)
    )
}

// Own temporary directories only. Their pathname becomes nonexistent on publish.
struct Scratch(PathBuf);

impl Scratch {
    fn new(parent: &Path, prefix: &str) -> Result<Self, String> {
        for _ in 0..32 {
            let dir = parent.join(nonce_name(prefix));
            match fs::create_dir(&dir) {
                Ok(()) => return Ok(Self(dir)),
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(os_error("create staging directory", &dir, &e)),
            }
        }
        Err("could not allocate a fresh staging directory".into())
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[cfg(all(target_os = "linux", target_env = "gnu"))]
mod local {
    use super::*;
    use std::ffi::CString;
    use std::os::fd::AsRawFd;
    use std::os::unix::ffi::OsStrExt;

    unsafe extern "C" {
        fn flock(fd: std::ffi::c_int, operation: std::ffi::c_int) -> std::ffi::c_int;
        fn renameat2(
            old_dirfd: std::ffi::c_int,
            old_path: *const std::ffi::c_char,
            new_dirfd: std::ffi::c_int,
            new_path: *const std::ffi::c_char,
            flags: std::ffi::c_uint,
        ) -> std::ffi::c_int;
    }

    pub(super) fn lock(dir: &Path) -> Result<File, String> {
        let path = dir.join(LOCK_FILE);
        let meta = fs::symlink_metadata(&path).map_err(|e| os_error("open job lock", &path, &e))?;
        if !meta.is_file() {
            return Err("expected a regular job lock file".into());
        }
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .open(&path)
            .map_err(|e| os_error("open job lock", &path, &e))?;
        const LOCK_EX: std::ffi::c_int = 2;
        const LOCK_NB: std::ffi::c_int = 4;
        loop {
            // SAFETY: the live File owns this fd throughout the call and lock lifetime.
            if unsafe { flock(file.as_raw_fd(), LOCK_EX | LOCK_NB) } == 0 {
                return Ok(file);
            }
            let e = io::Error::last_os_error();
            match e.kind() {
                io::ErrorKind::Interrupted => continue,
                io::ErrorKind::WouldBlock => {
                    return Err("job is busy: another native writer holds the lock".into())
                }
                _ => return Err(os_error("acquire job lock", &path, &e)),
            }
        }
    }

    pub(super) fn move_new(from: &Path, to: &Path) -> Result<(), String> {
        const AT_FDCWD: std::ffi::c_int = -100;
        const RENAME_NOREPLACE: std::ffi::c_uint = 1;
        let old =
            CString::new(from.as_os_str().as_bytes()).map_err(|_| "invalid staging pathname")?;
        let new =
            CString::new(to.as_os_str().as_bytes()).map_err(|_| "invalid destination pathname")?;
        // SAFETY: both pointers are live NUL-terminated paths; AT_FDCWD is the Linux
        // sentinel and RENAME_NOREPLACE guarantees this call cannot replace a target.
        if unsafe {
            renameat2(
                AT_FDCWD,
                old.as_ptr(),
                AT_FDCWD,
                new.as_ptr(),
                RENAME_NOREPLACE,
            )
        } != 0
        {
            let e = io::Error::last_os_error();
            return Err(os_error("publish without replacing", to, &e));
        }
        Ok(())
    }
}

#[cfg(not(all(target_os = "linux", target_env = "gnu")))]
mod local {
    use super::*;

    pub(super) fn lock(_: &Path) -> Result<File, String> {
        Err(PLATFORM.into())
    }

    pub(super) fn move_new(_: &Path, _: &Path) -> Result<(), String> {
        Err(PLATFORM.into())
    }
}

fn checked_path(dir: &str) -> Result<PathBuf, String> {
    let dir = canonical_directory(Path::new(dir))?;
    real_directory(&dir.join(CACHE))?;
    real_directory(&dir.join(STAGING))?;
    Ok(dir)
}

fn event(
    state: &mut State,
    name: &str,
    asset_id: Option<&str>,
    build_key: Option<&str>,
    detail: Option<Value>,
) {
    state.events.push(Event {
        seq: state.events.len() + 1,
        event: name.into(),
        asset_id: asset_id.map(str::to_owned),
        build_key: build_key.map(str::to_owned),
        detail,
    });
}

fn save_state(dir: &Path, state: &State) -> Result<(), String> {
    let bytes = storage::json(state)?;
    if bytes.len() as u64 > storage::SMALL {
        return Err("job audit reached maximum supported size".into());
    }
    let stage = dir.join(STAGING);
    let tmp = stage.join(nonce_name("state-"));
    storage::fresh_file(&tmp, &bytes)?;
    if let Err(e) = fs::rename(&tmp, dir.join(STATE_FILE)) {
        let _ = fs::remove_file(&tmp);
        return Err(os_error(
            "atomically update job state",
            &dir.join(STATE_FILE),
            &e,
        ));
    }
    sync_dir(dir)?;
    sync_dir(&stage)
}

fn status_and_diagnostic_valid(status: Status, rejection: Option<&Value>) -> bool {
    match status {
        Status::Pending | Status::Approved => rejection.is_none(),
        Status::Rejected => rejection.is_some_and(Value::is_object),
    }
}

fn check_payload(names: impl Iterator<Item = (String, u64)>) -> Result<BTreeSet<String>, String> {
    let mut total = 0u64;
    let mut set = BTreeSet::new();
    for (name, size) in names {
        if !safe_name(&name)
            || name == SEAL_FILE
            || size == 0
            || size > storage::LARGE
            || set.len() >= PAYLOAD_FILES_MAX
        {
            return Err(format!(
                "invalid sealed payload file: {name} ({size} bytes)"
            ));
        }
        total = total.checked_add(size).ok_or("payload size overflow")?;
        if total > PAYLOAD_BYTES_MAX || !set.insert(name) {
            return Err("payload too large or duplicate file name".into());
        }
    }
    if let Some(missing) = REQUIRED.iter().find(|name| !set.contains(**name)) {
        return Err(format!(
            "incomplete sealed artifact payload: missing {missing}"
        ));
    }
    Ok(set)
}

fn verify_bundle(
    dir: &Path,
    key: &str,
    asset_id: &str,
    expected_recipe: Option<&Recipe>,
) -> Result<Bundle, String> {
    real_directory(dir)?;
    let seal_bytes = storage::read(&dir.join(SEAL_FILE), storage::SMALL)?;
    let stamp = fingerprint(&seal_bytes);
    let seal: Seal = storage::decode(&seal_bytes, SEAL_FILE)?;
    if seal.schema != SEAL_SCHEMA
        || !valid_key(key)
        || seal.build_key != key
        || seal.asset_id != asset_id
        || seal.status == Status::Pending
        || !status_and_diagnostic_valid(seal.status, seal.rejection.as_ref())
    {
        return Err(format!("invalid artifact seal: {}", dir.display()));
    }
    let mut expected = check_payload(seal.files.iter().map(|(name, fp)| (name.clone(), fp.bytes)))?;
    expected.insert(SEAL_FILE.into());
    let mut count = 0;
    for entry in fs::read_dir(dir).map_err(|e| os_error("list artifact", dir, &e))? {
        let entry = entry.map_err(|e| os_error("read artifact entry", dir, &e))?;
        let name = entry
            .file_name()
            .into_string()
            .map_err(|_| "non-UTF-8 artifact entry")?;
        if !expected.remove(&name) {
            return Err(format!(
                "unexpected file in sealed artifact: {}",
                entry.path().display()
            ));
        }
        count += 1;
    }
    if !expected.is_empty() || count != seal.files.len() + 1 {
        return Err(format!("sealed artifact missing files: {}", dir.display()));
    }
    let mut files = BTreeMap::new();
    for (name, pristine) in &seal.files {
        let bytes = storage::read(&dir.join(name), pristine.bytes)?;
        if &fingerprint(&bytes) != pristine {
            return Err(format!(
                "artifact checksum mismatch: {}",
                dir.join(name).display()
            ));
        }
        files.insert(name.clone(), bytes);
    }
    let recipe_bytes = files
        .get(RECIPE_FILE)
        .ok_or("seal missing canonical recipe")?;
    let recipe: Recipe = storage::decode(recipe_bytes, RECIPE_FILE)?;
    recipe.validate()?;
    if recipe.id() != asset_id
        || build_key(recipe_bytes) != key
        || storage::json(&recipe)? != *recipe_bytes
    {
        return Err("sealed recipe is noncanonical or has wrong identity".into());
    }
    if let Some(expected) = expected_recipe {
        if storage::json(expected)? != *recipe_bytes {
            return Err(format!(
                "build-key collision or recipe mismatch at {key}; no files replaced"
            ));
        }
    }
    files.insert(SEAL_FILE.into(), seal_bytes);
    Ok(Bundle { seal, stamp, files })
}

fn prepare_bundle(
    recipe: &Recipe,
    key: &str,
    mut compiled: compile::Compiled,
) -> Result<BTreeMap<String, Vec<u8>>, String> {
    if compiled.files.contains_key(RECIPE_FILE) || compiled.files.contains_key(SEAL_FILE) {
        return Err("native compiler used a filename reserved by the job controller".into());
    }
    let canonical = storage::json(recipe)?;
    if build_key(&canonical) != key {
        return Err("native compiler recipe/build-key mismatch".into());
    }
    compiled.files.insert(RECIPE_FILE.into(), canonical);
    check_payload(
        compiled
            .files
            .iter()
            .map(|(name, bytes)| (name.clone(), bytes.len() as u64)),
    )?;
    let status = if compiled.rejection.is_some() {
        Status::Rejected
    } else {
        Status::Approved
    };
    if !status_and_diagnostic_valid(status, compiled.rejection.as_ref()) {
        return Err("native compiler returned a malformed diagnostic".into());
    }
    let seal = Seal {
        schema: SEAL_SCHEMA.into(),
        asset_id: recipe.id().into(),
        build_key: key.into(),
        status,
        rejection: compiled.rejection,
        files: compiled
            .files
            .iter()
            .map(|(name, bytes)| (name.clone(), fingerprint(bytes)))
            .collect(),
    };
    compiled
        .files
        .insert(SEAL_FILE.into(), storage::json(&seal)?);
    Ok(compiled.files)
}

fn write_bundle(dir: &Path, files: &BTreeMap<String, Vec<u8>>) -> Result<(), String> {
    for (name, bytes) in files.iter().filter(|(name, _)| name.as_str() != SEAL_FILE) {
        storage::fresh_file(&dir.join(name), bytes)?;
    }
    storage::fresh_file(
        &dir.join(SEAL_FILE),
        files.get(SEAL_FILE).ok_or("package seal absent")?,
    )?;
    sync_dir(dir)
}

fn load_state(dir: &Path) -> Result<State, String> {
    let bytes = storage::read(&dir.join(STATE_FILE), storage::SMALL)?;
    let state: State = storage::decode(&bytes, STATE_FILE)?;
    if state.schema != JOB_SCHEMA || !matches!(state.profile.as_str(), "demo" | "fault") {
        return Err("unknown factory job schema or profile".into());
    }
    let known: Vec<_> = demo(false).iter().map(Recipe::id).collect();
    if !state.queue.iter().map(String::as_str).eq(known)
        || state.assets.len() != state.queue.len()
        || !state
            .events
            .iter()
            .enumerate()
            .all(|(i, event)| event.seq == i + 1)
    {
        return Err("factory job queue or event history is invalid".into());
    }
    for asset_id in &state.queue {
        let asset = state.assets.get(asset_id).ok_or("missing asset in state")?;
        asset.recipe.validate()?;
        if !safe_name(asset_id)
            || asset.recipe.id() != asset_id
            || asset.build_key != build_key(&storage::json(&asset.recipe)?)
            || !status_and_diagnostic_valid(asset.status, asset.rejection.as_ref())
        {
            return Err(format!(
                "invalid canonical recipe or asset state for {asset_id}"
            ));
        }
        if let Some(key) = &asset.artifact_key {
            let record = state.artifacts.get(key).ok_or("missing artifact receipt")?;
            if record.asset_id != *asset_id
                || (asset.status == Status::Pending
                    && (record.status != Status::Rejected || *key == asset.build_key))
                || (asset.status != Status::Pending
                    && (record.status != asset.status || *key != asset.build_key))
            {
                return Err(format!("inconsistent artifact pointer for {asset_id}"));
            }
        } else if asset.status != Status::Pending {
            return Err(format!("missing sealed artifact pointer for {asset_id}"));
        }
    }
    for (key, record) in &state.artifacts {
        if !valid_key(key) {
            return Err(format!("invalid historical artifact key: {key}"));
        }
        let asset = state
            .assets
            .get(&record.asset_id)
            .ok_or("historical artifact has unknown asset")?;
        let current = asset.artifact_key.as_ref() == Some(key) && asset.status != Status::Pending;
        let verified = verify_bundle(
            &dir.join(CACHE).join(key),
            key,
            &record.asset_id,
            current.then_some(&asset.recipe),
        )?;
        if verified.stamp != record.seal
            || verified.seal.status != record.status
            || (current && asset.rejection != verified.seal.rejection)
        {
            return Err(format!(
                "sealed artifact differs from immutable receipt: {key}"
            ));
        }
    }
    Ok(state)
}

fn report(
    dir: &Path,
    state: &State,
    command: &str,
    executed: Vec<String>,
) -> Result<Value, String> {
    let mut result = serde_json::to_value(state).map_err(|e| format!("encode job report: {e}"))?;
    let obj = result
        .as_object_mut()
        .ok_or("job report is not an object")?;
    let status = if state.assets.values().all(|a| a.status == Status::Approved) {
        "complete"
    } else if state.assets.values().any(|a| a.status == Status::Rejected) {
        "needs-revision"
    } else {
        "pending"
    };
    obj.insert("command".into(), json!(command));
    obj.insert("status".into(), json!(status));
    obj.insert("executed_assets".into(), json!(executed));
    obj.insert("job_dir".into(), json!(dir));
    obj.insert("state_path".into(), json!(dir.join(STATE_FILE)));
    Ok(result)
}

fn init(path: &str, profile: &str) -> Result<Value, String> {
    if !matches!(profile, "demo" | "fault") {
        return Err("factory init profile must be demo or fault".into());
    }
    let recipes = demo(profile == "fault");
    let mut state = State {
        schema: JOB_SCHEMA.into(),
        profile: profile.into(),
        queue: Vec::new(),
        assets: BTreeMap::new(),
        artifacts: BTreeMap::new(),
        events: Vec::new(),
    };
    for recipe in recipes {
        recipe.validate()?;
        let asset_id = recipe.id();
        if !safe_name(asset_id) || state.assets.contains_key(asset_id) {
            return Err(format!("nonunique or unsafe native asset ID {asset_id}"));
        }
        let build_key = build_key(&storage::json(&recipe)?);
        state.queue.push(asset_id.into());
        state.assets.insert(
            asset_id.into(),
            Asset {
                recipe,
                status: Status::Pending,
                build_key,
                artifact_key: None,
                rejection: None,
            },
        );
    }
    event(
        &mut state,
        "job-initialized",
        None,
        None,
        Some(json!({"profile": profile})),
    );
    let target = new_path(path)?;
    let parent = target.parent().ok_or("job directory has no parent")?;
    let scratch = Scratch::new(parent, ".sculta-factory-init-")?;
    for name in [CACHE, STAGING] {
        let subdir = scratch.0.join(name);
        fresh_dir(&subdir)?;
        sync_dir(&subdir)?;
    }
    storage::fresh_file(
        &scratch.0.join(LOCK_FILE),
        b"sculta-factory local advisory lock\n",
    )?;
    storage::fresh_file(&scratch.0.join(STATE_FILE), &storage::json(&state)?)?;
    sync_dir(&scratch.0)?;
    local::move_new(&scratch.0, &target)?;
    sync_dir(parent)?;
    report(&target, &state, "init", Vec::new())
}

fn owned_stage(name: &str, prefix: &str) -> bool {
    name.strip_prefix(prefix)
        .and_then(|suffix| suffix.split_once('-'))
        .is_some_and(|(pid, nonce)| pid.parse::<u32>().is_ok() && nonce.parse::<u64>().is_ok())
}

fn discard_staging(dir: &Path) -> Result<Vec<String>, String> {
    // Called only under the process-owned flock. Never clean cache/ or arbitrary paths.
    let stage = dir.join(STAGING);
    let mut known = Vec::new();
    for entry in fs::read_dir(&stage).map_err(|e| os_error("list job staging", &stage, &e))? {
        let entry = entry.map_err(|e| os_error("read staging entry", &stage, &e))?;
        let path = entry.path();
        let kind = entry
            .file_type()
            .map_err(|e| os_error("inspect staging entry", &path, &e))?;
        let name = entry
            .file_name()
            .into_string()
            .map_err(|_| "non-UTF-8 staging entry")?;
        if !(kind.is_dir() && owned_stage(&name, "candidate-")
            || kind.is_file() && owned_stage(&name, "state-"))
        {
            return Err(format!(
                "unrecognized staging entry; left untouched: {}",
                path.display()
            ));
        }
        known.push((name, path, kind.is_dir()));
    }
    known.sort_by(|a, b| a.0.cmp(&b.0));
    let mut discarded = Vec::new();
    for (name, path, is_dir) in known {
        if is_dir {
            fs::remove_dir_all(&path)
        } else {
            fs::remove_file(&path)
        }
        .map_err(|e| os_error("discard unpublished staging", &path, &e))?;
        discarded.push(name);
    }
    if !discarded.is_empty() {
        sync_dir(&stage)?;
    }
    Ok(discarded)
}

fn wait_for_publish(probe: &Value) -> Result<(), String> {
    {
        let mut out = io::stdout().lock();
        serde_json::to_writer(&mut out, probe)
            .map_err(|e| format!("emit review-ready event: {e}"))?;
        out.write_all(b"\n")
            .and_then(|()| out.flush())
            .map_err(|e| format!("flush review-ready event: {e}"))?;
    }
    let mut input = String::new();
    let mut limited = io::stdin().lock().take(32);
    limited
        .read_line(&mut input)
        .map_err(|e| format!("read review decision: {e}"))?;
    if input != "publish\n" {
        return Err("review did not approve publication; expected the exact line 'publish'".into());
    }
    Ok(())
}

fn record_artifact(
    dir: &Path,
    state: &mut State,
    asset_id: &str,
    key: &str,
    bundle: Bundle,
    cache_reused: bool,
) -> Result<(), String> {
    let Bundle { seal, stamp, .. } = bundle;
    if let Some(pristine) = state.artifacts.get(key) {
        if pristine.seal != stamp || pristine.status != seal.status || pristine.asset_id != asset_id
        {
            return Err(format!("attempt to replace a historical artifact: {key}"));
        }
    } else {
        state.artifacts.insert(
            key.into(),
            Artifact {
                asset_id: asset_id.into(),
                status: seal.status,
                seal: stamp,
            },
        );
    }
    let asset = state
        .assets
        .get_mut(asset_id)
        .ok_or("asset disappeared before publication")?;
    if asset.status != Status::Pending || asset.build_key != key {
        return Err("asset changed before publication".into());
    }
    asset.status = seal.status;
    asset.artifact_key = Some(key.into());
    asset.rejection = seal.rejection.clone();
    let outcome = if seal.status == Status::Approved {
        "asset-approved"
    } else {
        "asset-rejected"
    };
    event(
        state,
        outcome,
        Some(asset_id),
        Some(key),
        Some(json!({
            "cache_reused": cache_reused,
            "artifact_key": key,
            "rejection": seal.rejection,
        })),
    );
    save_state(dir, state)
}

fn run_job(path: &str, command: &str, review: Option<&str>) -> Result<Value, String> {
    let dir = checked_path(path)?;
    let _guard = local::lock(&dir)?;
    let mut state = load_state(&dir)?;
    if let Some(id) = review {
        if state.assets.get(id).map(|asset| asset.status) != Some(Status::Pending) {
            return Err("review-before-publish requires a pending asset in this job".into());
        }
    }
    let discarded = discard_staging(&dir)?;
    if !discarded.is_empty() {
        event(
            &mut state,
            "unpublished-staging-discarded",
            None,
            None,
            Some(json!(discarded)),
        );
        save_state(&dir, &state)?;
    }
    let mut executed = Vec::new();
    for asset_id in state.queue.clone() {
        let asset = state
            .assets
            .get(&asset_id)
            .ok_or("asset missing from queue")?;
        if asset.status != Status::Pending {
            continue;
        }
        let key = asset.build_key.clone();
        let recipe = asset.recipe.clone();
        let wants_review = review == Some(asset_id.as_str());
        let cache_dir = dir.join(CACHE).join(&key);
        if existing(&cache_dir)? {
            // This can happen if the process died after the verified directory rename
            // but before the state rename. Match the complete recipe, not just its key.
            let verified = verify_bundle(&cache_dir, &key, &asset_id, Some(&recipe))?;
            if wants_review {
                return Err(
                    "this candidate is already sealed in cache; resume without review to adopt it"
                        .into(),
                );
            }
            record_artifact(&dir, &mut state, &asset_id, &key, verified, true)?;
            continue;
        }
        event(
            &mut state,
            "build-started",
            Some(&asset_id),
            Some(&key),
            Some(json!({"command": command})),
        );
        save_state(&dir, &state)?;
        executed.push(asset_id.clone());
        let compiled = match compile::build(&recipe) {
            Ok(compiled) => compiled,
            Err(err) => {
                event(
                    &mut state,
                    "build-error",
                    Some(&asset_id),
                    Some(&key),
                    Some(json!({"error": &err})),
                );
                save_state(&dir, &state)?;
                return Err(format!("native build {asset_id}: {err}"));
            }
        };
        let expected = prepare_bundle(&recipe, &key, compiled)?;
        let staging_dir = dir.join(STAGING);
        let scratch = Scratch::new(&staging_dir, "candidate-")?;
        write_bundle(&scratch.0, &expected)?;
        sync_dir(&staging_dir)?;
        let mut verified = verify_bundle(&scratch.0, &key, &asset_id, Some(&recipe))?;
        if verified.files != expected {
            return Err("staging readback differs from native compiler bytes".into());
        }
        if wants_review {
            let stage_name = scratch
                .0
                .file_name()
                .and_then(|name| name.to_str())
                .ok_or("invalid staging name")?;
            event(
                &mut state,
                "review-ready",
                Some(&asset_id),
                Some(&key),
                Some(json!({
                    "candidate": stage_name,
                    "candidate_status": verified.seal.status,
                    "seal": &verified.stamp,
                })),
            );
            save_state(&dir, &state)?;
            wait_for_publish(&json!({
                "event": "review-ready",
                "asset_id": &asset_id,
                "build_key": &key,
                "stage_dir": &scratch.0,
                "cache_dir": &cache_dir,
                "state_path": dir.join(STATE_FILE),
                "candidate_status": verified.seal.status,
                "seal": &verified.stamp,
            }))?;
            verified = verify_bundle(&scratch.0, &key, &asset_id, Some(&recipe))?;
            if verified.files != expected {
                return Err("staging changed during native review; nothing published".into());
            }
        }
        local::move_new(&scratch.0, &cache_dir)?;
        sync_dir(&dir.join(CACHE))?;
        sync_dir(&staging_dir)?;
        record_artifact(&dir, &mut state, &asset_id, &key, verified, false)?;
    }
    report(&dir, &state, command, executed)
}

fn revise(path: &str, asset_id: &str, source: &str, expect: &str) -> Result<Value, String> {
    let dir = checked_path(path)?;
    let _guard = local::lock(&dir)?;
    let mut state = load_state(&dir)?;
    let old = state.assets.get(asset_id).ok_or("unknown asset in job")?;
    if old.status != Status::Rejected {
        return Err(
            "only a rejected asset may be revised; approved artifacts cannot be replaced".into(),
        );
    }
    if expect != old.build_key {
        return Err(format!(
            "stale revision: expected current build key {}",
            old.build_key
        ));
    }
    let bytes = storage::read(Path::new(source), storage::SMALL)?;
    let recipe: Recipe = storage::decode(&bytes, "replacement factory recipe")?;
    recipe.validate()?;
    if recipe.id() != asset_id {
        return Err(format!(
            "replacement recipe is for {}, not {asset_id}",
            recipe.id()
        ));
    }
    let canonical = storage::json(&recipe)?;
    if canonical == storage::json(&old.recipe)? {
        return Err("replacement recipe did not change".into());
    }
    let key = build_key(&canonical);
    if key == old.build_key {
        return Err("build-key collision: different canonical recipe has same key".into());
    }
    let new_cache = dir.join(CACHE).join(&key);
    if existing(&new_cache)? {
        verify_bundle(&new_cache, &key, asset_id, Some(&recipe))?;
    }
    let old_key = old.build_key.clone();
    let artifact_key = old.artifact_key.clone();
    state.assets.insert(
        asset_id.into(),
        Asset {
            recipe,
            status: Status::Pending,
            build_key: key.clone(),
            artifact_key,
            rejection: None,
        },
    );
    event(
        &mut state,
        "asset-revised",
        Some(asset_id),
        Some(&key),
        Some(json!({
            "prior_build_key": old_key,
        })),
    );
    save_state(&dir, &state)?;
    report(&dir, &state, "revise", Vec::new())
}

fn export(path: &str, output: &str) -> Result<Value, String> {
    let dir = checked_path(path)?;
    let _guard = local::lock(&dir)?;
    let state = load_state(&dir)?;
    if state
        .assets
        .values()
        .any(|asset| asset.status != Status::Approved)
    {
        return Err("cannot export a partial job; all assets must be approved".into());
    }
    let target = new_path(output)?;
    if target.starts_with(&dir) {
        return Err("portable export must be outside the input job".into());
    }
    let parent = target.parent().ok_or("export directory has no parent")?;
    let scratch = Scratch::new(parent, ".sculta-factory-export-")?;
    let mut index = BTreeMap::new();
    for asset_id in &state.queue {
        let asset = state
            .assets
            .get(asset_id)
            .ok_or("asset missing in export")?;
        let key = &asset.build_key;
        let source = dir.join(CACHE).join(key);
        let dest = scratch.0.join(asset_id);
        let bundle = verify_bundle(&source, key, asset_id, Some(&asset.recipe))?;
        fresh_dir(&dest)?;
        write_bundle(&dest, &bundle.files)?;
        let exported = verify_bundle(&dest, key, asset_id, Some(&asset.recipe))?;
        if exported.files != bundle.files {
            return Err(format!("portable export bytes differ for {asset_id}"));
        }
        index.insert(
            asset_id.clone(),
            json!({
                "directory": asset_id,
                "build_key": key,
                "seal_file": SEAL_FILE,
                "seal": bundle.stamp,
            }),
        );
    }
    let manifest = storage::json(&json!({
        "schema": PACK_SCHEMA,
        "units": "m",
        "order": state.queue,
        "assets": index,
    }))?;
    let index_path = scratch.0.join("manifest.json");
    storage::fresh_file(&index_path, &manifest)?;
    if storage::read(&index_path, storage::SMALL)? != manifest {
        return Err("portable manifest did not verify on readback".into());
    }
    sync_dir(&scratch.0)?;
    local::move_new(&scratch.0, &target)?;
    sync_dir(parent)?;
    Ok(json!({
        "command": "export",
        "status": "complete",
        "job_dir": dir,
        "output_dir": target,
        "manifest_path": target.join("manifest.json"),
        "assets": index,
        "executed_assets": [],
    }))
}

pub(super) fn run(args: &[String]) -> Result<Value, String> {
    if !cfg!(all(target_os = "linux", target_env = "gnu")) {
        return Err(PLATFORM.into());
    }
    let args: Vec<_> = args.iter().map(String::as_str).collect();
    match args.as_slice() {
        ["init", path] => init(path, "demo"),
        ["init", path, profile] => init(path, profile),
        ["run", path] => run_job(path, "run", None),
        ["run", path, "--review-before-publish", id] => run_job(path, "run", Some(id)),
        ["resume", path] => run_job(path, "resume", None),
        ["inspect", path] => {
            // Immutable contents are published before a single atomic state pointer;
            // inspect can safely read the last committed snapshot while a writer waits.
            let dir = checked_path(path)?;
            let state = load_state(&dir)?;
            report(&dir, &state, "inspect", Vec::new())
        }
        ["revise", path, id, source, "--expect", key] => revise(path, id, source, key),
        ["export", path, out] => export(path, out),
        _ => Err("factory expects init JOB [demo|fault], run JOB [--review-before-publish ASSET], resume JOB, inspect JOB, revise JOB ASSET NEW-RECIPE.json --expect OLD-BUILD-KEY, or export JOB NEW-DIR".into()),
    }
}

#[cfg(all(test, target_os = "linux", target_env = "gnu"))]
mod tests {
    use super::*;

    fn temp() -> Scratch {
        Scratch::new(&std::env::temp_dir(), "sculta-native-job-test-").expect("temp directory")
    }

    fn cli(args: &[&str]) -> Result<Value, String> {
        run(&args.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>())
    }

    fn fake_compilation(id: &str, rejection: Option<Value>) -> compile::Compiled {
        // Tests isolate the journal/seal, while the independent CLI witness uses
        // the actual native geometry compiler on all three asset families.
        let files = REQUIRED
            .iter()
            .copied()
            .filter(|&name| name != RECIPE_FILE)
            .map(|name| {
                (
                    name.to_owned(),
                    format!("{id} test payload for {name}").into_bytes(),
                )
            })
            .collect();
        compile::Compiled { files, rejection }
    }

    fn seal_test_asset(
        dir: &Path,
        state: &mut State,
        id: &str,
        reject: bool,
        journal: bool,
    ) -> String {
        let asset = &state.assets[id];
        let key = asset.build_key.clone();
        let diag = reject.then(|| json!({"code":"test-fixture", "feature":"tread-04"}));
        let files =
            prepare_bundle(&asset.recipe, &key, fake_compilation(id, diag)).expect("prepare");
        let bundle_dir = dir.join(CACHE).join(&key);
        fresh_dir(&bundle_dir).expect("cache dir");
        write_bundle(&bundle_dir, &files).expect("write sealed");
        let verified = verify_bundle(&bundle_dir, &key, id, Some(&asset.recipe)).expect("verified");
        assert_eq!(verified.files, files);
        if journal {
            record_artifact(dir, state, id, &key, verified, false).expect("journal");
        }
        key
    }

    #[test]
    fn init_is_atomic_and_writer_lock_is_process_owned() {
        let tmp = temp();
        let dir = tmp.0.join("job");
        let path = dir.to_str().expect("job path");
        let created = cli(&["init", path, "fault"]).expect("init");
        assert_eq!(
            created["queue"],
            json!(["corner-wall", "floor-tile", "curved-stair"])
        );
        assert_eq!(created["status"], "pending");
        assert!(cli(&["init", path])
            .expect_err("no overwrite")
            .contains("refusing to overwrite"));
        let guard = local::lock(&dir).expect("first lock");
        assert!(cli(&["run", path])
            .expect_err("same job busy")
            .contains("job is busy"));
        assert_eq!(
            cli(&["inspect", path]).expect("read snapshot")["status"],
            "pending"
        );
        drop(guard);
        assert!(local::lock(&dir).is_ok());
    }

    #[test]
    fn sealed_unjournaled_object_resumes_without_rebuilding_and_export_copies_bytes() {
        let tmp = temp();
        let dir = tmp.0.join("job");
        let path = dir.to_str().expect("job path");
        cli(&["init", path]).expect("init");
        let mut state = load_state(&dir).expect("new verified job");
        seal_test_asset(&dir, &mut state, "corner-wall", false, true);
        seal_test_asset(&dir, &mut state, "floor-tile", false, true);
        let key = seal_test_asset(&dir, &mut state, "curved-stair", false, false);
        let stage = dir.join(STAGING).join("candidate-12345-0");
        fresh_dir(&stage).expect("unpublished stage");
        storage::fresh_file(&stage.join("partial.glb"), b"partial").expect("partial area");
        let resumed = cli(&["resume", path]).expect("resume from earlier verified rename");
        assert_eq!(resumed["status"], "complete");
        assert_eq!(resumed["executed_assets"], json!([]));
        assert_eq!(resumed["assets"]["curved-stair"]["artifact_key"], key);
        assert!(!stage.exists());
        assert!(resumed["events"]
            .as_array()
            .expect("events")
            .iter()
            .any(|item| {
                item["event"] == "asset-approved"
                    && item["asset_id"] == "curved-stair"
                    && item["detail"]["cache_reused"] == true
            }));
        let output = tmp.0.join("portable");
        let exported =
            cli(&["export", path, output.to_str().expect("export path")]).expect("portable pack");
        assert_eq!(exported["status"], "complete");
        let before = storage::read(&dir.join(CACHE).join(&key).join(SEAL_FILE), storage::SMALL)
            .expect("cache");
        let after = storage::read(&output.join("curved-stair").join(SEAL_FILE), storage::SMALL)
            .expect("export");
        assert_eq!(before, after);
    }

    #[test]
    fn revisions_are_rejected_only_and_old_receipts_stay_bound_after_repair() {
        let tmp = temp();
        let dir = tmp.0.join("job");
        let path = dir.to_str().expect("job path");
        cli(&["init", path, "fault"]).expect("init");
        let mut state = load_state(&dir).expect("fresh job");
        let wall = seal_test_asset(&dir, &mut state, "corner-wall", false, true);
        seal_test_asset(&dir, &mut state, "floor-tile", false, true);
        let failed = seal_test_asset(&dir, &mut state, "curved-stair", true, true);
        let original = storage::read(&dir.join(STATE_FILE), storage::SMALL).expect("initial state");
        let source = tmp.0.join("repair.json");
        storage::fresh_file(
            &source,
            &storage::json(&demo(false)[2]).expect("serialize repair"),
        )
        .expect("write repair");
        let src = source.to_str().expect("valid path");
        assert!(cli(&["revise", path, "corner-wall", src, "--expect", &wall]).is_err());
        assert!(cli(&["revise", path, "curved-stair", src, "--expect", "stale-key"]).is_err());
        assert_eq!(
            storage::read(&dir.join(STATE_FILE), storage::SMALL).expect("unchanged state"),
            original
        );
        let revised = cli(&["revise", path, "curved-stair", src, "--expect", &failed])
            .expect("targeted revise");
        assert_eq!(revised["assets"]["curved-stair"]["status"], "pending");
        assert_eq!(revised["assets"]["curved-stair"]["artifact_key"], failed);
        assert_eq!(revised["assets"]["corner-wall"]["artifact_key"], wall);
        assert!(cli(&["export", path, tmp.0.join("out").to_str().expect("target")]).is_err());
        let mut state = load_state(&dir).expect("revised state");
        seal_test_asset(&dir, &mut state, "curved-stair", false, true);
        let archived = dir.join(CACHE).join(&failed).join("lod0.glb");
        // An external test mutation, not a public job operation. Even the
        // superseded draft must remain byte-bound; silently trusting it is a bug.
        fs::write(&archived, b"corrupt an archived draft").expect("test corruption");
        assert!(cli(&["inspect", path]).is_err());
        assert!(cli(&["resume", path]).is_err());
    }
}
