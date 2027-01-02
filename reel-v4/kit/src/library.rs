//! Character, creature and prop files. A film names one with "use"; the file's keys are copied into the film before
//! it is read, so everything else works as if they had been written there. A file may start from another with "base".
//! Looked for in the film's folder under `library/`, then in `$REEL_LIBRARY`, then in the engine's own `library/`.
use crate::json::*;
use std::path::PathBuf;

fn roots(dir: &str) -> Vec<PathBuf> {
    let mut r = vec![PathBuf::from(dir).join("library")];
    if let Some(p) = std::env::var_os("REEL_LIBRARY") { r.push(PathBuf::from(p)) }
    // <engine>/target/release/reel -> <engine>/library
    if let Ok(e) = std::env::current_exe() { if let Some(p) = e.ancestors().nth(3) { r.push(p.join("library")) } }
    r
}
fn names(dir: &str, kinds: &[&str]) -> Vec<String> {
    let mut l = vec![];
    for r in roots(dir) { for k in kinds { if let Ok(d) = std::fs::read_dir(r.join(k)) { for e in d.flatten() { let p = e.path(); if p.extension().is_some_and(|x| x == "json") { if let Some(n) = p.file_stem() { l.push(n.to_string_lossy().to_string()) } } } } } }
    l.sort();
    l.dedup();
    l
}
fn find(dir: &str, kinds: &[&str], name: &str) -> Option<PathBuf> {
    if name.is_empty() || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-') { return None }
    roots(dir).iter().flat_map(|r| kinds.iter().map(move |k| r.join(k).join(format!("{name}.json")))).find(|p| p.is_file())
}
fn get<'a>(j: &'a J, k: &str) -> Option<&'a J> { match j { J::Obj(o) => o.iter().find(|q| q.0 == k).map(|q| &q.1), _ => None } }

/// `over` on top of `base`: objects key by key, costume parts by "name", everything else replaced.
fn merge(base: &J, over: &J, key: &str, at_: &str) -> J {
    match (base, over) {
        (J::Obj(a), J::Obj(b)) => {
            let mut o = a.clone();
            for (k, x) in b { match o.iter_mut().find(|q| q.0 == *k) { Some(q) => q.1 = merge(&q.1, x, k, at_), None => o.push((k.clone(), x.clone())) } }
            J::Obj(o)
        }
        (J::Arr(a), J::Arr(b)) if key == "costume" => {
            let mut o = a.clone();
            for x in b {
                let at = get(x, "name").and_then(|n| o.iter().position(|q| get(q, "name") == Some(n)));
                let gone = get(x, "remove") == Some(&J::Bool(true));
                match at { Some(i) if gone => { o.remove(i); } Some(i) => o[i] = merge(&o[i], x, "", at_), None if gone => fail(&format!("{at_}.costume"), &format!("\"remove\": there is no part called {} to remove", get(x, "name").map(|n| n.dump()).unwrap_or("(no name)".into()))), None => o.push(x.clone()) }
            }
            J::Arr(o)
        }
        _ => over.clone(),
    }
}
fn load(dir: &str, kinds: &[&str], name: &str, path: &str, seen: &mut Vec<String>) -> J {
    let Some(file) = find(dir, kinds, name) else {
        let all = names(dir, kinds);
        let l: Vec<&str> = all.iter().map(|s| s.as_str()).collect();
        fail(path, &format!("there is no file for \"{name}\".{} In the library: {}", nearest(name, &l).map(|n| format!(" Did you mean \"{n}\"?")).unwrap_or_default(), if l.is_empty() { "nothing yet".into() } else { l.join(", ") }))
    };
    let shown = file.display().to_string();
    if seen.contains(&shown) { fail(&shown, "\"base\" goes round in a circle") }
    seen.push(shown.clone());
    let text = std::fs::read_to_string(&file).unwrap_or_else(|e| fail(&shown, &e.to_string()));
    let j = parse(&text).unwrap_or_else(|e| fail(&shown, &e));
    let J::Obj(o) = &j else { fail(&shown, "expected { ... }") };
    let own = J::Obj(o.iter().filter(|q| q.0 != "base").cloned().collect());
    match get(&j, "base") {
        Some(J::Str(b)) => merge(&load(dir, kinds, b, &shown, seen), &own, "", &shown),
        Some(_) => fail(&shown, "\"base\" is the name of another file, in quotes"),
        None => own,
    }
}
/// One file of a kind, by name, with its "base" under it.
pub fn file(dir: &str, kind: &'static str, name: &str, path: &str) -> J { load(dir, &[kind], name, path, &mut vec![]) }
/// Every "use" under `things` or `hold` that no film model answers to.
fn wanted(j: &J, out: &mut Vec<String>) {
    match j {
        J::Obj(o) => for (k, x) in o { match x { J::Str(s) if k == "use" => out.push(s.clone()), _ => wanted(x, out) } },
        J::Arr(a) => for x in a { wanted(x, out) },
        _ => {}
    }
}
/// The film with every library name replaced by what its file says.
pub fn expand(j: &J, dir: &str) -> J {
    let mut film = j.clone();
    let J::Obj(top) = &mut film else { return film };
    if let Some(c) = top.iter_mut().find(|q| q.0 == "cast") { if let J::Obj(cast) = &mut c.1 {
        for (who, q) in cast.iter_mut() {
            let path = format!("film.cast.{who}");
            let Some(J::Str(name)) = get(q, "use").cloned() else { continue };
            let J::Obj(o) = q else { continue };
            let own = J::Obj(o.iter().filter(|x| x.0 != "use").cloned().collect());
            if let Some(f) = find(dir, &["characters", "creatures"], &name) { from_file(&path, &f.display().to_string(), match &own { J::Obj(o) => o.iter().map(|x| x.0.clone()).collect(), _ => vec![] }) }
            *q = merge(&load(dir, &["characters", "creatures"], &name, &path, &mut vec![]), &own, "", &path);
        }
    } }
    let mut used = vec![];
    for (k, x) in top.iter() { if k != "cast" && k != "models" { wanted(x, &mut used) } }
    used.sort();
    used.dedup();
    for name in used {
        if top.iter().any(|q| q.0 == "models" && get(&q.1, &name).is_some()) { continue }
        if find(dir, &["props"], &name).is_none() {
            let mut all = names(dir, &["props"]);
            if let Some((_, J::Obj(m))) = top.iter().find(|q| q.0 == "models") { all.extend(m.iter().map(|q| q.0.clone())) }
            let l: Vec<&str> = all.iter().map(|s| s.as_str()).collect();
            fail("film.things", &format!("there is no model or prop file called \"{name}\".{} Known: {}", nearest(&name, &l).map(|n| format!(" Did you mean \"{n}\"?")).unwrap_or_default(), if l.is_empty() { "none".into() } else { l.join(", ") }))
        }
        let p = load(dir, &["props"], &name, "film.things", &mut vec![]);
        let Some(parts) = get(&p, "parts") else { fail(&format!("library/props/{name}.json"), "a prop file needs \"parts\"") };
        match top.iter_mut().find(|q| q.0 == "models") {
            Some((_, J::Obj(m))) => m.push((name, parts.clone())),
            Some(_) => {}
            None => top.push(("models".into(), J::Obj(vec![(name, parts.clone())]))),
        }
    }
    film
}
