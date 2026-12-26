//! Whole-directory, no-replace admission for VFX-only sequences. A late raster
//! refusal must not expose a partly successful sequence at the public path.
use super::store;
use std::{
    fs::{self, File},
    io,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

const PLATFORM: &str = "E_VFX_SEQUENCE_PLATFORM: fresh VFX publication needs a Linux/glibc local filesystem with atomic no-replace directory rename";
static NONCE: AtomicU64 = AtomicU64::new(0);

pub(super) struct VfxOutput {
    target: PathBuf,
    staging: Option<PathBuf>,
}

impl VfxOutput {
    /// A completed existing directory is read-only. A fresh destination has a
    /// private staging sibling; the final path is invisible until commit.
    pub fn open(dir: &Path, request: &[u8]) -> Result<Self, String> {
        let name = dir
            .file_name()
            .ok_or("E_VFX_SEQUENCE_TARGET: name a new sequence directory")?;
        let parent = dir
            .parent()
            .filter(|x| !x.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        let parent = fs::canonicalize(parent).map_err(|e| format!("E_VFX_SEQUENCE_PARENT: {e}"))?;
        if !parent.is_dir() {
            return Err("E_VFX_SEQUENCE_PARENT: choose an existing parent directory".into());
        }
        let target = parent.join(name);
        match fs::symlink_metadata(&target) {
            Ok(m) if m.file_type().is_dir() => {
                let within = store::get_file(&target.join("request.json"), request.len())
                    .map_err(|e| format!("E_VFX_SEQUENCE_EXISTS: {e}"))?;
                if within.as_deref() != Some(request)
                    || store::get_file(&target.join("render.json"), 32 * 1024)?.is_none()
                {
                    return Err("E_VFX_SEQUENCE_EXISTS: use a new directory; existing output is unrelated or incomplete".into());
                }
                return Ok(Self {
                    target,
                    staging: None,
                });
            }
            Ok(_) => {
                return Err(
                    "E_VFX_SEQUENCE_EXISTS: refusing non-directory or symbolic destination".into(),
                )
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => (),
            Err(e) => return Err(format!("E_VFX_SEQUENCE_TARGET: {e}")),
        }
        if !cfg!(all(target_os = "linux", target_env = "gnu")) {
            return Err(PLATFORM.into());
        }
        for _ in 0..64 {
            let name = format!(
                ".sculta-vfx-incomplete-{}-{}",
                std::process::id(),
                NONCE.fetch_add(1, Ordering::Relaxed)
            );
            let path = parent.join(name);
            let mut builder = fs::DirBuilder::new();
            #[cfg(unix)]
            {
                use std::os::unix::fs::DirBuilderExt;
                builder.mode(0o700);
            }
            match builder.create(&path) {
                Ok(()) => {
                    return Ok(Self {
                        target,
                        staging: Some(path),
                    })
                }
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => (),
                Err(e) => return Err(format!("E_VFX_SEQUENCE_STAGING: {e}")),
            }
        }
        Err("E_VFX_SEQUENCE_STAGING: no fresh private sibling available".into())
    }

    pub fn path(&self) -> &Path {
        self.staging.as_deref().unwrap_or(&self.target)
    }

    pub fn read_only(&self) -> bool {
        self.staging.is_none()
    }

    pub fn commit(&mut self) -> Result<(), String> {
        if let Some(path) = self.staging.as_ref() {
            File::open(path)
                .and_then(|f| f.sync_all())
                .map_err(|e| format!("E_VFX_SEQUENCE_SYNC: {e}"))?;
            rename_new(path, &self.target)?;
            self.staging = None;
            // The user-visible directory is complete now. Parent sync is best
            // effort; we do not claim crash/power-loss filesystem durability.
            if let Some(parent) = self.target.parent() {
                let _ = File::open(parent).and_then(|f| f.sync_all());
            }
        }
        Ok(())
    }
}

impl Drop for VfxOutput {
    fn drop(&mut self) {
        if let Some(path) = &self.staging {
            let _ = fs::remove_dir_all(path);
        }
    }
}

#[cfg(all(target_os = "linux", target_env = "gnu"))]
fn rename_new(from: &Path, to: &Path) -> Result<(), String> {
    use std::{
        ffi::{c_char, c_int, c_uint, CString},
        os::unix::ffi::OsStrExt,
    };
    unsafe extern "C" {
        fn renameat2(
            old_dirfd: c_int,
            old_path: *const c_char,
            new_dirfd: c_int,
            new_path: *const c_char,
            flags: c_uint,
        ) -> c_int;
    }
    const AT_FDCWD: c_int = -100;
    const RENAME_NOREPLACE: c_uint = 1;
    let a = CString::new(from.as_os_str().as_bytes())
        .map_err(|_| "E_VFX_SEQUENCE_TARGET: invalid staging path")?;
    let b = CString::new(to.as_os_str().as_bytes())
        .map_err(|_| "E_VFX_SEQUENCE_TARGET: invalid publish path")?;
    // SAFETY: live NUL-terminated paths. RENAME_NOREPLACE fails rather than
    // swapping or removing whatever another local process may have published.
    let rc = unsafe { renameat2(AT_FDCWD, a.as_ptr(), AT_FDCWD, b.as_ptr(), RENAME_NOREPLACE) };
    if rc != 0 {
        return Err(format!(
            "E_VFX_SEQUENCE_PUBLISH: {}",
            io::Error::last_os_error()
        ));
    }
    Ok(())
}

#[cfg(not(all(target_os = "linux", target_env = "gnu")))]
fn rename_new(_: &Path, _: &Path) -> Result<(), String> {
    Err(PLATFORM.into())
}
