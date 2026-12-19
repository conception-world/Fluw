use super::{hidden, rel_path, resolve, space, Renamed, Tool, VAULT_LIMIT};
use crate::agent::runtime::write_atomic;
use crate::chat_commands::blocking;
use regex::{Captures, Regex};
use serde::Serialize;
use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::sync::LazyLock;

const MAX_BYTES: u64 = 2 * 1024 * 1024;
const MAX_HITS: usize = 200;
const CLIP: usize = 160;
const FILE_LIMIT: usize = 50_000;

static WIKI: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(!?)\[\[([^\[\]\n]+?)\]\]").unwrap());
static MDLINK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(!?)\[([^\]\n]*)\]\((<[^>\n]*>|[^)\s]*)\)").unwrap());
static TAG: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?:^|\s)#([\p{L}\p{N}_/\-]+)").unwrap());

#[derive(Serialize, Debug, PartialEq, Clone)]
pub struct IndexLink {
    pub target: String,
    pub line: u32,
    pub embed: bool,
}

#[derive(Serialize, Debug, PartialEq)]
pub struct IndexNote {
    pub path: String,
    pub name: String,
    pub links: Vec<IndexLink>,
    pub tags: Vec<String>,
}

#[derive(Serialize, Debug, PartialEq)]
pub struct Hit {
    pub path: String,
    pub line: u32,
    pub text: String,
}

struct Walk {
    files: Vec<String>,
    notes: usize,
}

fn walk(project: &Path, dir: &Path, out: &mut Walk) {
    let Ok(read) = fs::read_dir(dir) else { return };
    let mut entries: Vec<_> = read.flatten().collect();
    entries.sort_by_key(|e| e.file_name().to_string_lossy().to_lowercase());
    for entry in entries {
        let Ok(kind) = entry.file_type() else { continue };
        if hidden(&entry.file_name().to_string_lossy()) || kind.is_symlink() {
            continue;
        }
        if kind.is_dir() {
            walk(project, &entry.path(), out);
        } else if kind.is_file() {
            let rel = rel_path(project, &entry.path());
            if is_md(&rel) {
                if out.notes >= VAULT_LIMIT {
                    continue;
                }
                out.notes += 1;
            }
            out.files.push(rel);
        }
        if out.files.len() >= FILE_LIMIT {
            return;
        }
    }
}

pub(crate) fn files(project: &Path, tool: Tool) -> Vec<String> {
    let mut out = Walk { files: Vec::new(), notes: 0 };
    walk(project, &space(project).join(tool.folder()), &mut out);
    out.files
}

fn is_md(path: &str) -> bool {
    path.to_lowercase().ends_with(".md")
}

fn read_note(project: &Path, rel: &str) -> Option<(std::path::PathBuf, String)> {
    let (_, path) = resolve(project, rel).ok()?;
    if fs::metadata(&path).ok()?.len() > MAX_BYTES {
        return None;
    }
    let text = fs::read_to_string(&path).ok()?;
    Some((path, text))
}

fn notes(project: &Path, tool: Tool) -> impl Iterator<Item = (String, String)> + '_ {
    files(project, tool).into_iter().filter(|p| is_md(p)).filter_map(move |rel| read_note(project, &rel).map(|(_, text)| (rel, text)))
}

fn front_lines(lines: &[&str]) -> usize {
    if lines.first().map(|l| l.trim_end()) != Some("---") {
        return 0;
    }
    lines.iter().skip(1).position(|l| matches!(l.trim_end(), "---" | "...")).map_or(0, |i| i + 2)
}

fn clean_tag(raw: &str) -> Option<String> {
    let t = raw.trim().trim_matches(['"', '\'']).trim_start_matches('#').trim();
    (!t.is_empty()).then(|| t.to_string())
}

fn front_tags(lines: &[&str], end: usize, out: &mut Vec<(String, u32)>) {
    let mut listing = false;
    for (i, line) in lines.iter().enumerate().take(end.saturating_sub(1)).skip(1) {
        let n = i as u32 + 1;
        if listing {
            if let Some(item) = line.trim_start().strip_prefix("- ").or_else(|| (line.trim() == "-").then_some("")) {
                out.extend(clean_tag(item).map(|t| (t, n)));
                continue;
            }
            listing = false;
        }
        let Some((key, value)) = line.split_once(':') else { continue };
        if !matches!(key.trim(), "tags" | "tag") || line.starts_with([' ', '\t']) {
            continue;
        }
        let value = value.trim().trim_start_matches('[').trim_end_matches(']');
        if value.is_empty() {
            listing = true;
        }
        out.extend(value.split([',', ' ']).filter_map(clean_tag).map(|t| (t, n)));
    }
}

fn fence(line: &str) -> Option<&'static str> {
    let t = line.trim_start();
    if t.starts_with("```") {
        Some("```")
    } else if t.starts_with("~~~") {
        Some("~~~")
    } else {
        None
    }
}

fn outside_code(line: &str) -> String {
    line.split('`').enumerate().map(|(i, s)| if i % 2 == 0 { s.to_string() } else { " ".repeat(s.chars().count()) }).collect::<Vec<_>>().join(" ")
}

fn wiki_target(inner: &str) -> &str {
    let inner = inner.split('|').next().unwrap_or("").trim_end_matches('\\');
    inner.split('#').next().unwrap_or("").trim()
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let hex = |b: u8| (b as char).to_digit(16);
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(a), Some(b)) = (hex(bytes[i + 1]), hex(bytes[i + 2])) {
                out.push((a * 16 + b) as u8);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn local_target(raw: &str) -> Option<String> {
    let raw = raw.strip_prefix('<').and_then(|r| r.strip_suffix('>')).unwrap_or(raw);
    if raw.is_empty() || raw.starts_with('#') || raw.contains(':') {
        return None;
    }
    Some(percent_decode(raw.split('#').next().unwrap_or(""))).filter(|p| !p.is_empty())
}

fn md_target(raw: &str) -> Option<String> {
    local_target(raw).filter(|p| is_md(p))
}

struct Parsed {
    links: Vec<IndexLink>,
    tags: Vec<(String, u32)>,
}

fn parse(text: &str) -> Parsed {
    let lines: Vec<&str> = text.split('\n').map(|l| l.trim_end_matches('\r')).collect();
    let front = front_lines(&lines);
    let mut tags = Vec::new();
    front_tags(&lines, front, &mut tags);
    let mut links = Vec::new();
    let mut code: Option<&str> = None;
    for (i, raw) in lines.iter().enumerate() {
        let n = i as u32 + 1;
        if let Some(f) = fence(raw) {
            code = match code {
                None => Some(f),
                Some(open) if open == f => None,
                other => other,
            };
            continue;
        }
        if code.is_some() {
            continue;
        }
        let line = outside_code(raw);
        for c in WIKI.captures_iter(&line) {
            let target = wiki_target(&c[2]);
            if !target.is_empty() {
                links.push(IndexLink { target: target.to_string(), line: n, embed: !c[1].is_empty() });
            }
        }
        for c in MDLINK.captures_iter(&line) {
            if let Some(target) = md_target(&c[3]) {
                links.push(IndexLink { target, line: n, embed: !c[1].is_empty() });
            }
        }
        let heading = line.trim_start().starts_with('#') && line.trim_start().trim_start_matches('#').starts_with([' ', '\t']);
        if i < front || heading {
            continue;
        }
        for c in TAG.captures_iter(&line) {
            let t = &c[1];
            if t.chars().any(|ch| !ch.is_ascii_digit()) {
                tags.push((t.to_string(), n));
            }
        }
    }
    Parsed { links, tags }
}

fn name_of(path: &str) -> String {
    let file = path.rsplit('/').next().unwrap_or(path);
    if is_md(file) { file[..file.len() - 3].to_string() } else { file.to_string() }
}

pub fn index(project: &Path, tool: Tool) -> Vec<IndexNote> {
    notes(project, tool)
        .into_iter()
        .map(|(path, text)| {
            let parsed = parse(&text);
            let mut tags: Vec<String> = Vec::new();
            for (t, _) in parsed.tags {
                if !tags.iter().any(|k| k.eq_ignore_ascii_case(&t)) {
                    tags.push(t);
                }
            }
            IndexNote { name: name_of(&path), path, links: parsed.links, tags }
        })
        .collect()
}

fn lower(c: char) -> char {
    c.to_lowercase().next().unwrap_or(c)
}

fn find_ci(line: &[char], q: &[char]) -> Option<usize> {
    if q.is_empty() || q.len() > line.len() {
        return None;
    }
    let l: Vec<char> = line.iter().copied().map(lower).collect();
    l.windows(q.len()).position(|w| w == q)
}

fn clip(line: &str, q: &[char]) -> String {
    let chars: Vec<char> = line.trim().chars().collect();
    if chars.len() <= CLIP {
        return chars.into_iter().collect();
    }
    let at = find_ci(&chars, q).unwrap_or(0);
    let start = at.saturating_sub(CLIP.saturating_sub(q.len()) / 2).min(chars.len() - CLIP);
    chars[start..start + CLIP].iter().collect()
}

pub fn search(project: &Path, tool: Tool, query: &str) -> Vec<Hit> {
    let query = query.trim();
    let q: Vec<char> = query.chars().map(lower).collect();
    if q.is_empty() {
        return Vec::new();
    }
    let tag = query.strip_prefix('#').filter(|t| !t.is_empty() && !t.contains(char::is_whitespace)).map(str::to_lowercase);
    let mut out = Vec::new();
    for (path, text) in notes(project, tool) {
        let lines: Vec<&str> = text.split('\n').map(|l| l.trim_end_matches('\r')).collect();
        let found: Vec<u32> = match &tag {
            Some(t) => {
                let mut at: Vec<u32> = parse(&text).tags.into_iter().filter(|(k, _)| k.to_lowercase() == *t || k.to_lowercase().starts_with(&format!("{t}/"))).map(|(_, n)| n).collect();
                at.dedup();
                at
            }
            None => lines.iter().enumerate().filter(|(_, l)| find_ci(&l.chars().collect::<Vec<_>>(), &q).is_some()).map(|(i, _)| i as u32 + 1).collect(),
        };
        for n in found {
            out.push(Hit { path: path.clone(), line: n, text: clip(lines[n as usize - 1], &q) });
            if out.len() >= MAX_HITS {
                return out;
            }
        }
    }
    out
}

struct Paths<'a> {
    list: &'a [String],
    exact: HashMap<String, usize>,
    by_name: HashMap<String, Vec<usize>>,
}

impl<'a> Paths<'a> {
    fn new(list: &'a [String]) -> Self {
        let mut exact = HashMap::new();
        let mut by_name: HashMap<String, Vec<usize>> = HashMap::new();
        for (i, p) in list.iter().enumerate() {
            let l = p.to_lowercase();
            by_name.entry(l.rsplit('/').next().unwrap_or("").to_string()).or_default().push(i);
            exact.insert(l, i);
        }
        Paths { list, exact, by_name }
    }

    fn resolve(&self, target: &str, from: &str) -> Option<&'a str> {
        let t = target.trim().replace('\\', "/");
        let t = t.trim_start_matches('/');
        if t.is_empty() {
            return None;
        }
        let root = from.split('/').next()?;
        let dir = from.rsplit_once('/').map_or(root, |(d, _)| d);
        let wants = [t.to_lowercase(), format!("{}.md", t.to_lowercase())];
        for base in [root, dir] {
            for w in &wants {
                if let Some(&i) = normalize(&format!("{}/{w}", base.to_lowercase())).and_then(|p| self.exact.get(&p)) {
                    return Some(&self.list[i]);
                }
            }
        }
        let prefix = format!("{}/", root.to_lowercase());
        let from_dir: Vec<String> = dir.to_lowercase().split('/').map(str::to_string).collect();
        wants
            .iter()
            .flat_map(|w| {
                let name = w.rsplit('/').next().unwrap_or("").to_string();
                let tail = format!("/{w}");
                let prefix = prefix.as_str();
                self.by_name.get(&name).into_iter().flatten().filter(move |&&i| {
                    let l = self.list[i].to_lowercase();
                    l.starts_with(&prefix) && l.ends_with(&tail)
                })
            })
            .map(|&i| &self.list[i])
            .min_by_key(|p| {
                let shared = p.to_lowercase().split('/').zip(&from_dir).take_while(|(a, b)| a == b).count();
                (std::cmp::Reverse(shared), p.len(), p.to_string())
            })
            .map(String::as_str)
    }
}

fn normalize(path: &str) -> Option<String> {
    let mut out: Vec<&str> = Vec::new();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                out.pop()?;
            }
            p => out.push(p),
        }
    }
    Some(out.join("/"))
}

fn link_text(path: &str, after: &[String]) -> String {
    let inner = path.split_once('/').map_or(path, |(_, r)| r);
    let file = path.rsplit('/').next().unwrap_or(path).to_lowercase();
    let unique = after.iter().filter(|p| p.rsplit('/').next().unwrap_or("").to_lowercase() == file).count() <= 1;
    let text = if unique { path.rsplit('/').next().unwrap_or(path) } else { inner };
    if is_md(text) { text[..text.len() - 3].to_string() } else { text.to_string() }
}

fn md_link(path: &str, hash: &str, angle: bool) -> String {
    let inner = path.split_once('/').map_or(path, |(_, r)| r);
    if angle || inner.contains(['(', ')', '<', '>']) {
        format!("<{}{hash}>", inner.replace(['<', '>'], ""))
    } else {
        format!("{}{hash}", inner.replace('%', "%25").replace(' ', "%20"))
    }
}

struct Relink<'a> {
    before: Paths<'a>,
    after: Paths<'a>,
    moves: &'a dyn Fn(&str) -> String,
}

impl Relink<'_> {
    fn fix(&self, target: &str, old_note: &str, new_note: &str) -> Option<String> {
        let was = self.before.resolve(target, old_note)?;
        let want = (self.moves)(was);
        if self.after.resolve(target, new_note).is_some_and(|now| now == want) {
            return None;
        }
        Some(want)
    }

    fn line(&self, line: &str, old_note: &str, new_note: &str) -> String {
        let wiki = WIKI.replace_all(line, |c: &Captures| {
            let inner = &c[2];
            let cut = inner.find(['|', '#']).unwrap_or(inner.len());
            let target = &inner[..cut];
            let plain = target.trim_end_matches('\\');
            match self.fix(plain, old_note, new_note) {
                Some(want) => format!("{}[[{}{}{}]]", &c[1], link_text(&want, self.after.list), &target[plain.len()..], &inner[cut..]),
                None => c[0].to_string(),
            }
        });
        MDLINK
            .replace_all(&wiki, |c: &Captures| {
                let raw = &c[3];
                let angle = raw.starts_with('<');
                let hash = raw.find('#').map_or("", |i| raw[i..].trim_end_matches('>'));
                match local_target(raw).and_then(|t| self.fix(&t, old_note, new_note)) {
                    Some(want) => format!("{}[{}]({})", &c[1], &c[2], md_link(&want, hash, angle)),
                    None => c[0].to_string(),
                }
            })
            .into_owned()
    }

    fn text(&self, text: &str, old_note: &str, new_note: &str) -> String {
        let mut code: Option<&str> = None;
        let mut out = String::with_capacity(text.len());
        for line in text.split_inclusive('\n') {
            if let Some(f) = fence(line) {
                code = match code {
                    None => Some(f),
                    Some(open) if open == f => None,
                    other => other,
                };
                out.push_str(line);
            } else if code.is_some() {
                out.push_str(line);
            } else {
                let parts: Vec<String> = line.split('`').enumerate().map(|(i, s)| if i % 2 == 0 { self.line(s, old_note, new_note) } else { s.to_string() }).collect();
                out.push_str(&parts.join("`"));
            }
        }
        out
    }
}

pub(crate) fn relink(project: &Path, before: &[String], from: &str, to: &str, write: &dyn Fn(&Path, &[u8]) -> std::io::Result<()>) -> (usize, Vec<String>) {
    let moved = |p: &str| -> String {
        if p == from {
            to.to_string()
        } else if let Some(rest) = p.strip_prefix(&format!("{from}/")) {
            format!("{to}/{rest}")
        } else {
            p.to_string()
        }
    };
    let after: Vec<String> = before.iter().map(|p| moved(p)).collect();
    let job = Relink { before: Paths::new(before), after: Paths::new(&after), moves: &moved };
    let mut changed = 0;
    let mut failed = Vec::new();
    for (old_note, new_note) in before.iter().zip(&after).filter(|(p, _)| is_md(p)) {
        let Some((path, text)) = read_note(project, new_note) else { continue };
        let next = job.text(&text, old_note, new_note);
        if next == text {
            continue;
        }
        match write(&path, next.as_bytes()) {
            Ok(()) => changed += 1,
            Err(_) => failed.push(new_note.clone()),
        }
    }
    (changed, failed)
}

pub(crate) fn relocate_with(project: &Path, tool: Tool, from: &str, to: &str, op: impl FnOnce() -> Result<(), String>) -> Result<Renamed, String> {
    let before = (tool == Tool::Vault).then(|| {
        let mut list = files(project, tool);
        if !list.iter().any(|p| p == from || p.starts_with(&format!("{from}/"))) {
            list.push(from.to_string());
        }
        list
    });
    op()?;
    let (links, failed) = before.map_or((0, Vec::new()), |b| relink(project, &b, from, to, &|p, b| write_atomic(p, b)));
    Ok(Renamed { path: to.to_string(), links, failed })
}

#[tauri::command]
pub async fn space_index(project: String, tool: Tool) -> Result<Vec<IndexNote>, String> {
    blocking(move || Ok(index(Path::new(&project), tool))).await
}

#[tauri::command]
pub async fn space_search(project: String, tool: Tool, query: String) -> Result<Vec<Hit>, String> {
    blocking(move || Ok(search(Path::new(&project), tool, &query))).await
}

#[cfg(test)]
mod tests {
    use super::super::{create, move_to_dir, new_at, rename, rename_in_project, Renamed};
    use super::*;

    fn vault(files: &[(&str, &str)]) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        create(dir.path(), &[Tool::Vault]).unwrap();
        for (rel, text) in files {
            let path = dir.path().join("Workspace/Vault").join(rel);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
        dir
    }

    fn read(dir: &tempfile::TempDir, rel: &str) -> String {
        fs::read_to_string(dir.path().join("Workspace/Vault").join(rel)).unwrap()
    }

    fn link(target: &str, line: u32, embed: bool) -> IndexLink {
        IndexLink { target: target.into(), line, embed }
    }

    #[test]
    fn indexes_links_embeds_aliases_and_headings() {
        let dir = vault(&[
            ("Lore/Heroes.md", "See [[Islands]] and [[Shop UI|the shop]].\n![[shop.png]] then [[Rebirth flow#Costs|costs]]\n[local](Lore/Islands%20map.md#top) [web](https://x.com/a.md)\n"),
            ("Islands.md", ""),
            (".obsidian/x.md", "[[Hidden]]"),
            ("shop.png", "x"),
        ]);
        let got = index(dir.path(), Tool::Vault);
        assert_eq!(got.iter().map(|n| n.path.as_str()).collect::<Vec<_>>(), ["Vault/Islands.md", "Vault/Lore/Heroes.md"]);
        let heroes = &got[1];
        assert_eq!(heroes.name, "Heroes");
        assert_eq!(heroes.links, [link("Islands", 1, false), link("Shop UI", 1, false), link("shop.png", 2, true), link("Rebirth flow", 2, false), link("Lore/Islands map.md", 3, false)]);
    }

    #[test]
    fn tags_skip_code_and_headings_and_read_frontmatter() {
        let dir = vault(&[
            ("a.md", "---\ntags: [shop, \"#ui\"]\n---\n# Title #nope\nBody #economy and `#inline` and #123\n```\n#incode\n```\n#nested/tag\n"),
            ("b.md", "---\ntitle: x\ntags:\n  - lore\n  - heroes\n---\ntext\n"),
        ]);
        let got = index(dir.path(), Tool::Vault);
        assert_eq!(got[0].tags, ["shop", "ui", "economy", "nested/tag"]);
        assert_eq!(got[1].tags, ["lore", "heroes"]);
    }

    #[test]
    fn big_files_are_skipped() {
        let big = "x".repeat(2 * 1024 * 1024 + 1);
        let dir = vault(&[("big.md", &big), ("small.md", "[[big]]")]);
        let got = index(dir.path(), Tool::Vault);
        assert_eq!(got.iter().map(|n| n.path.as_str()).collect::<Vec<_>>(), ["Vault/small.md"]);
    }

    #[test]
    fn search_is_case_insensitive_and_clips_around_the_term() {
        let long = format!("{} Rebirth shrine {}", "a".repeat(300), "b".repeat(300));
        let dir = vault(&[("a.md", &format!("first line\nthe REBIRTH cost\n{long}\n")), ("b.md", "nothing here")]);
        let got = search(dir.path(), Tool::Vault, "rebirth");
        assert_eq!(got.len(), 2);
        assert_eq!(got[0], Hit { path: "Vault/a.md".into(), line: 2, text: "the REBIRTH cost".into() });
        assert_eq!(got[1].line, 3);
        assert_eq!(got[1].text.chars().count(), 160);
        assert!(got[1].text.contains("Rebirth shrine"));
        assert!(search(dir.path(), Tool::Vault, "  ").is_empty());
    }

    #[test]
    fn search_caps_results() {
        let text = "hit\n".repeat(300);
        let dir = vault(&[("a.md", &text)]);
        assert_eq!(search(dir.path(), Tool::Vault, "HIT").len(), 200);
    }

    #[test]
    fn search_by_tag_finds_inline_and_frontmatter_tags() {
        let dir = vault(&[("a.md", "---\ntags: [shop]\n---\nx\n"), ("b.md", "the #Shop screen\n"), ("c.md", "#shopping\n`#shop`\n")]);
        let got = search(dir.path(), Tool::Vault, "#shop");
        assert_eq!(got, [Hit { path: "Vault/a.md".into(), line: 2, text: "tags: [shop]".into() }, Hit { path: "Vault/b.md".into(), line: 1, text: "the #Shop screen".into() }]);
    }

    #[test]
    fn search_ignores_gitignore() {
        let dir = vault(&[("a.md", "secret plan")]);
        fs::write(dir.path().join(".gitignore"), "Workspace/\n").unwrap();
        assert_eq!(search(dir.path(), Tool::Vault, "plan").len(), 1);
    }

    #[test]
    fn rename_rewrites_simple_alias_embed_and_heading_links() {
        let dir = vault(&[
            ("Shop.md", "x"),
            ("a.md", "See [[Shop]].\n"),
            ("b.md", "See [[Shop|the shop]] and [[shop#Prices]] and [[Shop#Prices|p]].\r\n"),
            ("c.md", "![[Shop]]\n```\n[[Shop]]\n```\n`[[Shop]]`\n"),
            ("d.md", "[m](Shop.md#top)\n"),
        ]);
        let got = rename(dir.path(), "Vault/Shop.md", "Store").unwrap();
        assert_eq!((got.path.as_str(), got.links), ("Vault/Store.md", 4));
        assert_eq!(read(&dir, "a.md"), "See [[Store]].\n");
        assert_eq!(read(&dir, "b.md"), "See [[Store|the shop]] and [[Store#Prices]] and [[Store#Prices|p]].\r\n");
        assert_eq!(read(&dir, "c.md"), "![[Store]]\n```\n[[Shop]]\n```\n`[[Shop]]`\n");
        assert_eq!(read(&dir, "d.md"), "[m](Store.md#top)\n");
    }

    #[test]
    fn a_repeated_name_becomes_a_path() {
        let dir = vault(&[("Lore/Heroes.md", "x"), ("Ideas/Draft.md", "x"), ("a.md", "[[Draft]]\n"), ("b.md", "[[Heroes]]\n")]);
        let got = rename(dir.path(), "Vault/Ideas/Draft.md", "Heroes").unwrap();
        assert_eq!((got.path.as_str(), got.links), ("Vault/Ideas/Heroes.md", 1));
        assert_eq!(read(&dir, "a.md"), "[[Ideas/Heroes]]\n");
        assert_eq!(read(&dir, "b.md"), "[[Heroes]]\n");
    }

    #[test]
    fn a_new_file_that_would_take_over_a_link_turns_it_into_a_path() {
        let dir = vault(&[("Lore/Heroes.md", "x"), ("Draft.md", "x"), ("b.md", "[[Heroes]]\n")]);
        assert_eq!(rename(dir.path(), "Vault/Draft.md", "Heroes").unwrap().links, 1);
        assert_eq!(read(&dir, "b.md"), "[[Lore/Heroes]]\n");
    }

    #[test]
    fn moving_into_a_folder_relinks_and_refuses_bad_targets() {
        let dir = vault(&[("Draft.md", "x"), ("Ab/Draft.md", "x"), ("Lore/x.md", "x"), ("a.md", "[[Draft]] [[Ab/Draft]]\n"), ("b.md", "[[x]]\n")]);
        let got = move_to_dir(dir.path(), "Vault/Draft.md", "Vault/Lore").unwrap();
        assert_eq!((got.path.as_str(), got.links), ("Vault/Lore/Draft.md", 1));
        assert_eq!(read(&dir, "a.md"), "[[Lore/Draft]] [[Ab/Draft]]\n");
        assert_eq!(move_to_dir(dir.path(), "Vault/Lore", "Vault").unwrap(), Renamed { path: "Vault/Lore".into(), links: 0, failed: vec![] });
        assert!(move_to_dir(dir.path(), "Vault/Lore", "Vault/Lore").unwrap_err().contains("into itself"));
        assert!(move_to_dir(dir.path(), "Vault/Lore/Draft.md", "Vault/Nope").is_err());
        assert!(move_to_dir(dir.path(), "Vault/Lore/Draft.md", "Vault/.obsidian").is_err());
        assert!(move_to_dir(dir.path(), "Vault/Lore/Draft.md", "Notes").is_err());
        for bad in ["Vault/..", "Vault/../..", "Vault/Lore/../..", "..", "Vault/../Notes"] {
            assert!(move_to_dir(dir.path(), "Vault/Lore/Draft.md", bad).is_err(), "{bad:?}");
        }
        assert!(dir.path().join("Workspace/Vault/Lore/Draft.md").is_file());
        fs::write(dir.path().join("Workspace/Vault/Draft.md"), "y").unwrap();
        assert!(move_to_dir(dir.path(), "Vault/Lore/Draft.md", "Vault").unwrap_err().contains("already exists"));
    }

    #[test]
    fn renaming_an_attachment_and_a_note_elsewhere_leaves_unrelated_bytes() {
        let untouched = "No links here, just [[Missing]] and #tag\r\n";
        let dir = vault(&[("shop.png", "x"), ("a.md", "![[shop.png]]\n"), ("b.md", untouched)]);
        let stamp = fs::metadata(dir.path().join("Workspace/Vault/b.md")).unwrap().modified().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(20));
        let got = rename(dir.path(), "Vault/shop.png", "store").unwrap();
        assert_eq!((got.path.as_str(), got.links), ("Vault/store.png", 1));
        assert_eq!(read(&dir, "a.md"), "![[store.png]]\n");
        assert_eq!(read(&dir, "b.md"), untouched);
        assert_eq!(fs::metadata(dir.path().join("Workspace/Vault/b.md")).unwrap().modified().unwrap(), stamp);
    }

    #[test]
    fn notes_outside_the_vault_dont_relink() {
        let dir = tempfile::tempdir().unwrap();
        create(dir.path(), &[Tool::Notes]).unwrap();
        fs::write(dir.path().join("Workspace/Notes/a.md"), "x").unwrap();
        fs::write(dir.path().join("Workspace/Notes/b.md"), "[[a]]").unwrap();
        assert_eq!(rename(dir.path(), "Notes/a.md", "c").unwrap().links, 0);
        assert_eq!(fs::read_to_string(dir.path().join("Workspace/Notes/b.md")).unwrap(), "[[a]]");
    }

    #[test]
    fn markdown_links_to_attachments_and_files_are_rewritten() {
        let dir = vault(&[
            ("References/shop.png", "x"),
            ("doc.pdf", "x"),
            ("a.md", "![alt](References/shop.png) [spec](doc.pdf) [web](https://x.com/doc.pdf) [top](#doc)\n"),
        ]);
        assert_eq!(rename(dir.path(), "Vault/References/shop.png", "store (old)").unwrap().links, 1);
        assert_eq!(read(&dir, "a.md"), "![alt](<References/store (old).png>) [spec](doc.pdf) [web](https://x.com/doc.pdf) [top](#doc)\n");
        assert_eq!(rename(dir.path(), "Vault/doc.pdf", "spec v2").unwrap().links, 1);
        assert_eq!(read(&dir, "a.md"), "![alt](<References/store (old).png>) [spec](spec%20v2.pdf) [web](https://x.com/doc.pdf) [top](#doc)\n");
    }

    #[test]
    fn an_escaped_table_pipe_keeps_working() {
        let dir = vault(&[("Shop.md", "x"), ("a.md", "| [[Shop\\|the shop]] |\n")]);
        assert_eq!(index(dir.path(), Tool::Vault)[0].links, [link("Shop", 1, false)]);
        assert_eq!(rename(dir.path(), "Vault/Shop.md", "Store").unwrap().links, 1);
        assert_eq!(read(&dir, "a.md"), "| [[Store\\|the shop]] |\n");
    }

    #[test]
    fn tilde_and_unclosed_fences_keep_their_links() {
        let dir = vault(&[("Shop.md", "x"), ("a.md", "~~~\n[[Shop]]\n```\n[[Shop]]\n~~~\n[[Shop]]\n```\n[[Shop]]\n")]);
        assert_eq!(rename(dir.path(), "Vault/Shop.md", "Store").unwrap().links, 1);
        assert_eq!(read(&dir, "a.md"), "~~~\n[[Shop]]\n```\n[[Shop]]\n~~~\n[[Store]]\n```\n[[Shop]]\n");
    }

    #[test]
    fn notes_that_cant_be_written_are_reported() {
        let dir = vault(&[("Shop.md", "x"), ("a.md", "[[Shop]]\n"), ("b.md", "[[Shop]]\n")]);
        let before = files(dir.path(), Tool::Vault);
        fs::rename(dir.path().join("Workspace/Vault/Shop.md"), dir.path().join("Workspace/Vault/Store.md")).unwrap();
        let locked = |p: &Path, b: &[u8]| if p.ends_with("b.md") { Err(std::io::Error::other("locked")) } else { write_atomic(p, b) };
        assert_eq!(relink(dir.path(), &before, "Vault/Shop.md", "Vault/Store.md", &locked), (1, vec!["Vault/b.md".to_string()]));
        assert_eq!(read(&dir, "b.md"), "[[Shop]]\n");
    }

    #[test]
    fn the_note_cap_ignores_attachments() {
        let mut list: Vec<(String, String)> = (0..VAULT_LIMIT + 10).map(|n| (format!("img/{n:05}.png"), String::new())).collect();
        list.push(("zz.md".into(), "x".into()));
        let refs: Vec<(&str, &str)> = list.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
        let dir = vault(&refs);
        assert_eq!(index(dir.path(), Tool::Vault).len(), 1);
    }

    #[test]
    fn new_notes_go_through_the_workspace_checks() {
        let dir = vault(&[]);
        assert_eq!(new_at(dir.path(), "Vault/Ideas/Prestige").unwrap(), "Vault/Ideas/Prestige.md");
        assert!(dir.path().join("Workspace/Vault/Ideas/Prestige.md").is_file());
        assert!(new_at(dir.path(), "Vault/Ideas/Prestige").unwrap_err().contains("already exists"));
        for bad in ["Vault/.obsidian/x", "Vault/CON", "Vault/a/nul.txt", "Vault/../x", "Vault/a:b", "Vault/ x", "Vault/x."] {
            assert!(new_at(dir.path(), bad).is_err(), "{bad:?}");
        }
        assert!(!dir.path().join("Workspace/Vault/.obsidian/x.md").exists());
    }

    #[test]
    fn renames_from_the_files_tree_relink_inside_the_vault() {
        let dir = vault(&[("Shop.md", "x"), ("a.md", "[[Shop]]\n")]);
        let p = dir.path();
        let move_it = || fs::rename(p.join("Workspace/Vault/Shop.md"), p.join("Workspace/Vault/Store.md")).map_err(|e| e.to_string());
        let got = rename_in_project(p, "Workspace/Vault/Shop.md", "Workspace/Vault/Store.md", move_it).unwrap();
        assert_eq!((got.path.as_str(), got.links), ("Workspace/Vault/Store.md", 1));
        assert_eq!(read(&dir, "a.md"), "[[Store]]\n");
        let got = rename_in_project(p, "src/a.luau", "src/b.luau", || Ok(())).unwrap();
        assert_eq!(got.links, 0);
    }
}
