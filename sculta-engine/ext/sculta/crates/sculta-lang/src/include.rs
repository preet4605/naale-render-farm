//! `include "file.sculta"` preprocessing.

use std::fs;
use std::path::{Component, Path, PathBuf};

const MAX_INCLUDE_DEPTH: usize = 8;
const MAX_EXPANDED_BYTES: usize = 16 * 1024 * 1024;

fn ierr(msg: impl AsRef<str>) -> String {
    let clean = msg.as_ref().replace('\n', " ").replace('\r', " ");
    format!("include: {clean}")
}

fn is_include_keyword(trimmed: &str) -> bool {
    if !trimmed.starts_with("include") {
        return false;
    }
    let rest = &trimmed["include".len()..];
    rest.is_empty() || rest.starts_with(char::is_whitespace) || rest.starts_with('"')
}

fn parse_include_path(trimmed: &str) -> Result<&str, String> {
    let rest = trimmed["include".len()..].trim_start();
    if !rest.starts_with('"') {
        return Err("malformed include line (expected quoted path)".into());
    }
    let close = match rest[1..].find('"') {
        Some(i) => i + 1,
        None => return Err("malformed include line (unterminated path)".into()),
    };
    if close == 1 {
        return Err("include path must not be empty".into());
    }
    let path = &rest[1..close];
    let tail = rest[close + 1..].trim_start();
    if !tail.is_empty() && !tail.starts_with('#') {
        return Err(format!("malformed trailing text on include line: {tail}"));
    }
    Ok(path)
}

fn validate_relative_path(path_str: &str) -> Result<PathBuf, String> {
    let p = Path::new(path_str);
    for comp in p.components() {
        if matches!(comp, Component::Prefix(_) | Component::RootDir) {
            return Err(format!("absolute include path rejected: {path_str}"));
        }
    }
    if p.is_absolute() {
        return Err(format!("absolute include path rejected: {path_str}"));
    }
    Ok(p.to_path_buf())
}

fn push_line(
    out: &mut String,
    started: &mut bool,
    total: &mut usize,
    line: &str,
) -> Result<(), String> {
    let sep = if *started { 1 } else { 0 };
    let add = sep + line.len();
    if total.checked_add(add).map_or(true, |n| n > MAX_EXPANDED_BYTES) {
        return Err(ierr("expanded source exceeds 2 MiB limit"));
    }
    if *started {
        out.push('\n');
    }
    out.push_str(line);
    *started = true;
    *total += add;
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn expand_into(
    src: &str,
    current_dir: &Path,
    allowed_roots: &[PathBuf],
    allow_fs: bool,
    depth: usize,
    stack: &mut Vec<PathBuf>,
    out: &mut String,
    started: &mut bool,
    total: &mut usize,
) -> Result<(), String> {
    if depth > MAX_INCLUDE_DEPTH {
        return Err(ierr(format!(
            "maximum include depth {MAX_INCLUDE_DEPTH} exceeded"
        )));
    }
    for raw in src.split('\n') {
        let line = raw.strip_suffix('\r').unwrap_or(raw);
        let trimmed = line.trim_start();
        if trimmed.starts_with('#') || !is_include_keyword(trimmed) {
            push_line(out, started, total, line)?;
            continue;
        }
        if !allow_fs {
            return Err("include: filesystem access is disabled".into());
        }
        let path_str = parse_include_path(trimmed).map_err(|e| ierr(e))?;
        let rel = validate_relative_path(path_str).map_err(|e| ierr(e))?;
        if depth + 1 > MAX_INCLUDE_DEPTH {
            return Err(ierr(format!(
                "maximum include depth {MAX_INCLUDE_DEPTH} exceeded by '{path_str}'"
            )));
        }

        let joined = current_dir.join(&rel);
        let target = fs::canonicalize(&joined)
            .map_err(|e| ierr(format!("cannot resolve include '{path_str}': {e}")))?;
        if !allowed_roots.iter().any(|root| target.starts_with(root)) {
            return Err(ierr(format!(
                "include path '{path_str}' escapes allowed roots"
            )));
        }
        if let Some(pos) = stack.iter().position(|p| p == &target) {
            let mut chain: Vec<String> = stack[pos..]
                .iter()
                .map(|p| p.display().to_string())
                .collect();
            chain.push(target.display().to_string());
            return Err(ierr(format!("cycle detected: {}", chain.join(" -> "))));
        }

        let meta = fs::metadata(&target)
            .map_err(|e| ierr(format!("cannot inspect include '{path_str}': {e}")))?;
        if !meta.is_file() {
            return Err(ierr(format!("include '{path_str}' is not a regular file")));
        }
        if meta.len() > MAX_EXPANDED_BYTES as u64 {
            return Err(ierr("expanded source exceeds 2 MiB limit"));
        }
        let content = fs::read_to_string(&target)
            .map_err(|e| ierr(format!("failed to read include '{path_str}': {e}")))?;
        if content.len() > MAX_EXPANDED_BYTES {
            return Err(ierr("expanded source exceeds 2 MiB limit"));
        }

        push_line(
            out,
            started,
            total,
            &format!("# --- begin include {path_str} ---"),
        )?;
        let parent = target
            .parent()
            .unwrap_or(current_dir)
            .to_path_buf();
        stack.push(target);
        let result = expand_into(
            &content,
            &parent,
            allowed_roots,
            allow_fs,
            depth + 1,
            stack,
            out,
            started,
            total,
        );
        stack.pop();
        result?;
        push_line(
            out,
            started,
            total,
            &format!("# --- end include {path_str} ---"),
        )?;
    }
    Ok(())
}

/// Expand lines of the form `include "relative/path.sculta"` (leading whitespace allowed, nothing
/// else on the line except an optional trailing `# comment`) by inlining the file text. Paths
/// resolve relative to `base_dir`; the canonicalized target must be inside one of `roots` (when
/// `roots` is empty, inside `base_dir`); absolute paths and `..` escaping are rejected. Cycles are
/// an error naming the chain; max depth 8; max total expanded size 2 MiB; included files may
/// themselves include (paths relative to their own directory). Returns the expanded source where
/// each included file is wrapped in `# --- begin include <name> ---` and
/// `# --- end include <name> ---` comment lines. If `allow_fs` is false and any include line
/// exists, returns `Err("include: filesystem access is disabled")`.
pub fn expand_includes(
    src: &str,
    base_dir: &Path,
    roots: &[PathBuf],
    allow_fs: bool,
) -> Result<String, String> {
    let allowed_roots: Vec<PathBuf> = if roots.is_empty() {
        match base_dir.canonicalize() {
            Ok(p) => vec![p],
            Err(_) => Vec::new(),
        }
    } else {
        roots.iter().filter_map(|r| r.canonicalize().ok()).collect()
    };
    let initial_dir = base_dir
        .canonicalize()
        .unwrap_or_else(|_| base_dir.to_path_buf());

    let mut out = String::new();
    let mut started = false;
    let mut total = 0usize;
    let mut stack = Vec::new();
    expand_into(
        src,
        &initial_dir,
        &allowed_roots,
        allow_fs,
        0,
        &mut stack,
        &mut out,
        &mut started,
        &mut total,
    )?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

    struct TempDir {
        path: PathBuf,
    }

    impl TempDir {
        fn new(tag: &str) -> Self {
            let n = TEMP_COUNTER.fetch_add(1, Ordering::SeqCst);
            let path = std::env::temp_dir().join(format!(
                "sculta_include_test_{tag}_{}_{}",
                std::process::id(),
                n
            ));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(&path).unwrap();
            Self { path }
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.path);
        }
    }

    #[test]
    fn include_inlines_file() {
        let t = TempDir::new("inline");
        fs::write(t.path.join("part.sculta"), "width = 2\nheight = 3\n").unwrap();
        let src = "// header\ninclude \"part.sculta\" # load part\ntail = 1\n";
        let out = expand_includes(src, &t.path, &[], true).unwrap();
        assert!(out.contains("# --- begin include part.sculta ---"), "{out}");
        assert!(out.contains("width = 2"), "{out}");
        assert!(out.contains("height = 3"), "{out}");
        assert!(out.contains("# --- end include part.sculta ---"), "{out}");
        assert!(out.contains("tail = 1"), "{out}");
        assert!(!out.contains("include \"part.sculta\""), "{out}");
    }

    #[test]
    fn include_nested_relative_to_file_dir() {
        let t = TempDir::new("nested");
        let sub = t.path.join("sub");
        fs::create_dir_all(&sub).unwrap();
        fs::write(sub.join("b.sculta"), "b_marker = 42\n").unwrap();
        fs::write(
            sub.join("a.sculta"),
            "a_marker = 1\ninclude \"b.sculta\"\n",
        )
        .unwrap();
        let out = expand_includes("include \"sub/a.sculta\"\n", &t.path, &[], true).unwrap();
        assert!(out.contains("a_marker = 1"), "{out}");
        assert!(out.contains("b_marker = 42"), "{out}");
        assert!(out.contains("# --- begin include sub/a.sculta ---"), "{out}");
        assert!(out.contains("# --- begin include b.sculta ---"), "{out}");
    }

    #[test]
    fn include_cycle_detected() {
        let t = TempDir::new("cycle");
        fs::write(t.path.join("a.sculta"), "include \"b.sculta\"\n").unwrap();
        fs::write(t.path.join("b.sculta"), "include \"a.sculta\"\n").unwrap();
        let err = expand_includes("include \"a.sculta\"\n", &t.path, &[], true).unwrap_err();
        assert!(err.contains("cycle"), "{err}");
        assert!(err.starts_with("include:"), "{err}");
        assert!(!err.contains('\n'), "{err}");
    }

    #[test]
    fn include_rejects_path_escape() {
        let t = TempDir::new("escape");
        let base = t.path.join("base");
        fs::create_dir_all(&base).unwrap();
        fs::write(t.path.join("outside.sculta"), "secret = 1\n").unwrap();
        let err =
            expand_includes("include \"../outside.sculta\"\n", &base, &[], true).unwrap_err();
        assert!(err.starts_with("include:"), "{err}");
        assert!(err.contains("escape"), "{err}");
    }

    #[test]
    fn include_rejects_absolute() {
        let t = TempDir::new("absolute");
        let f = t.path.join("abs.sculta");
        fs::write(&f, "x = 1\n").unwrap();
        let src = format!("include \"{}\"\n", f.display());
        let err = expand_includes(&src, &t.path, &[], true).unwrap_err();
        assert!(err.starts_with("include:"), "{err}");
        assert!(err.contains("absolute"), "{err}");
    }

    #[test]
    fn include_disabled_when_no_fs() {
        let t = TempDir::new("nofs");
        let err = expand_includes("include \"missing.sculta\"\n", &t.path, &[], false)
            .unwrap_err();
        assert_eq!(err, "include: filesystem access is disabled");

        let ok = expand_includes("x = 1\n# include \"missing.sculta\"\n", &t.path, &[], false)
            .unwrap();
        assert!(ok.contains("x = 1"), "{ok}");
        assert!(ok.contains("# include \"missing.sculta\""), "{ok}");
    }

    #[test]
    fn include_ignores_commented_line() {
        let t = TempDir::new("commented");
        let src = "# include \"missing.sculta\"\n   # include \"also_missing\"\nactual = 1\n";
        let out = expand_includes(src, &t.path, &[], true).unwrap();
        assert!(out.contains("actual = 1"), "{out}");
        assert!(out.contains("# include \"missing.sculta\""), "{out}");
        assert!(!out.contains("# --- begin include"), "{out}");
    }

    #[test]
    fn include_depth_limit() {
        let t = TempDir::new("depth");
        for i in 0..9 {
            let content = if i < 8 {
                format!("include \"f{}.sculta\"\n", i + 1)
            } else {
                "leaf = 1\n".to_string()
            };
            fs::write(t.path.join(format!("f{i}.sculta")), content).unwrap();
        }
        let err = expand_includes("include \"f0.sculta\"\n", &t.path, &[], true).unwrap_err();
        assert!(err.contains("depth"), "{err}");
        assert!(err.starts_with("include:"), "{err}");
    }

    #[test]
    fn include_roots_enforced() {
        let t = TempDir::new("roots");
        let allowed = t.path.join("allowed");
        fs::create_dir_all(&allowed).unwrap();
        fs::write(t.path.join("outside.sculta"), "outside = 1\n").unwrap();
        fs::write(allowed.join("inside.sculta"), "inside = 1\n").unwrap();
        let roots = vec![allowed.clone()];

        let err = expand_includes(
            "include \"outside.sculta\"\n",
            &t.path,
            &roots,
            true,
        )
        .unwrap_err();
        assert!(err.starts_with("include:"), "{err}");
        assert!(err.contains("outside"), "{err}");

        let out = expand_includes(
            "include \"allowed/inside.sculta\"\n",
            &t.path,
            &roots,
            true,
        )
        .unwrap();
        assert!(out.contains("inside = 1"), "{out}");
    }

    #[test]
    fn include_rejects_directory() {
        let t = TempDir::new("dir");
        fs::create_dir_all(t.path.join("subdir")).unwrap();
        let err = expand_includes("include \"subdir\"\n", &t.path, &[], true).unwrap_err();
        assert!(err.starts_with("include:"), "{err}");
        assert!(err.contains("not a regular file"), "{err}");
    }
}
