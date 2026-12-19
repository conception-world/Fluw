use crate::files::secret;
use ignore::WalkBuilder;
use ignore::overrides::OverrideBuilder;
use regex::RegexBuilder;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;

pub const MAX_RESULTS: usize = 2000;
const MAX_FILE_BYTES: u64 = 2 * 1024 * 1024;
const SNIFF: usize = 8 * 1024;
const LEAD_UNITS: u32 = 10;
const TEXT_CHARS: usize = 240;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchQuery {
    pub text: String,
    pub regex: bool,
    pub case_sensitive: bool,
    pub include: String,
}

#[derive(Serialize, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Match {
    pub line: u32,
    pub col: u32,
    pub len: u32,
    pub shift: u32,
    pub text: String,
}

#[derive(Serialize, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct FileMatches {
    pub path: String,
    pub matches: Vec<Match>,
}

#[derive(Serialize, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct SearchResult {
    pub files: Vec<FileMatches>,
    pub truncated: bool,
}

fn utf16(s: &str) -> u32 {
    s.encode_utf16().count() as u32
}

fn snippet(line: &str, start: usize, end: usize) -> Match {
    let lead = (line.len() - line.trim_start().len()).min(start);
    let before = utf16(&line[..start]);
    let target = utf16(&line[..lead]).max(before.saturating_sub(LEAD_UNITS));
    let mut shift = 0;
    let mut from = 0;
    for (i, c) in line.char_indices() {
        if shift >= target {
            break;
        }
        shift += c.len_utf16() as u32;
        from = i + c.len_utf8();
    }
    Match {
        line: 0,
        col: before + 1,
        len: utf16(&line[start..end]),
        shift,
        text: line[from..].chars().take(TEXT_CHARS).collect(),
    }
}

fn overrides(root: &Path, include: &str) -> Result<Option<ignore::overrides::Override>, String> {
    let mut builder = OverrideBuilder::new(root);
    let mut any = false;
    for part in include.split(',') {
        let part = part.trim().trim_start_matches("./").trim_end_matches('/');
        if part.is_empty() {
            continue;
        }
        any = true;
        builder.add(part).map_err(|e| e.to_string())?;
        builder.add(&format!("{part}/**")).map_err(|e| e.to_string())?;
    }
    if !any {
        return Ok(None);
    }
    builder.build().map(Some).map_err(|e| e.to_string())
}

pub fn search(root: &Path, query: &SearchQuery) -> Result<SearchResult, String> {
    let mut result = SearchResult::default();
    if query.text.is_empty() {
        return Ok(result);
    }
    let pattern = if query.regex { query.text.clone() } else { regex::escape(&query.text) };
    let re = RegexBuilder::new(&pattern).case_insensitive(!query.case_sensitive).build().map_err(|e| e.to_string())?;
    let mut walk = WalkBuilder::new(root);
    walk.require_git(false);
    if let Some(over) = overrides(root, &query.include)? {
        walk.overrides(over);
    }
    let mut paths: Vec<_> = walk
        .build()
        .flatten()
        .filter(|e| e.file_type().is_some_and(|t| t.is_file()) && !secret(&e.file_name().to_string_lossy()))
        .map(|e| e.into_path())
        .collect();
    paths.sort();
    let mut total = 0;
    for path in paths {
        if fs::metadata(&path).map_or(true, |m| m.len() > MAX_FILE_BYTES) {
            continue;
        }
        let Ok(bytes) = fs::read(&path) else { continue };
        if bytes[..bytes.len().min(SNIFF)].contains(&0) {
            continue;
        }
        let Ok(text) = String::from_utf8(bytes) else { continue };
        let Ok(rel) = path.strip_prefix(root) else { continue };
        let rel = rel.components().map(|c| c.as_os_str().to_string_lossy()).collect::<Vec<_>>().join("/");
        let mut matches = Vec::new();
        for (index, line) in text.lines().enumerate() {
            for m in re.find_iter(line).filter(|m| m.start() != m.end()) {
                if total == MAX_RESULTS {
                    result.truncated = true;
                    break;
                }
                total += 1;
                matches.push(Match { line: index as u32 + 1, ..snippet(line, m.start(), m.end()) });
            }
            if result.truncated {
                break;
            }
        }
        if !matches.is_empty() {
            result.files.push(FileMatches { path: rel, matches });
        }
        if result.truncated {
            break;
        }
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn q(text: &str, regex: bool, case_sensitive: bool, include: &str) -> SearchQuery {
        SearchQuery { text: text.into(), regex, case_sensitive, include: include.into() }
    }

    fn project(files: &[(&str, &str)]) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        for (rel, text) in files {
            let path = dir.path().join(rel);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
        dir
    }

    fn paths(r: &SearchResult) -> Vec<&str> {
        r.files.iter().map(|f| f.path.as_str()).collect()
    }

    #[test]
    fn literal_escapes_and_ignores_case_by_default() {
        let dir = project(&[("a.luau", "Hello(\nhello(\nhelloX\n")]);
        let r = search(dir.path(), &q("hello(", false, false, "")).unwrap();
        assert_eq!(r.files[0].matches.len(), 2);
        assert_eq!(r.files[0].matches[0], Match { line: 1, col: 1, len: 6, shift: 0, text: "Hello(".into() });
    }

    #[test]
    fn case_sensitive_narrows() {
        let dir = project(&[("a.luau", "Hello\nhello\n")]);
        let r = search(dir.path(), &q("hello", false, true, "")).unwrap();
        assert_eq!(r.files[0].matches.len(), 1);
        assert_eq!(r.files[0].matches[0].line, 2);
    }

    #[test]
    fn regex_and_invalid_regex() {
        let dir = project(&[("a.luau", "local a1 = 1\nlocal b = 2\n")]);
        let r = search(dir.path(), &q(r"local \w\d", true, false, "")).unwrap();
        assert_eq!(r.files[0].matches.len(), 1);
        assert!(search(dir.path(), &q("(", true, false, "")).is_err());
    }

    #[test]
    fn columns_count_utf16_units() {
        let dir = project(&[("a.luau", "ação = foo\n😀x\n")]);
        let r = search(dir.path(), &q("foo", false, true, "")).unwrap();
        assert_eq!((r.files[0].matches[0].col, r.files[0].matches[0].len), (8, 3));
        let r = search(dir.path(), &q("x", false, true, "")).unwrap();
        assert_eq!((r.files[0].matches[0].line, r.files[0].matches[0].col), (2, 3));
    }

    #[test]
    fn long_lines_are_cut_around_the_match() {
        let line = format!("{}needle{}", "é".repeat(100), "z".repeat(500));
        let dir = project(&[("a.txt", &line)]);
        let m = &search(dir.path(), &q("needle", false, true, "")).unwrap().files[0].matches[0];
        assert_eq!(m.col, 101);
        assert_eq!(m.shift, 90);
        assert_eq!(m.text.chars().count(), TEXT_CHARS);
        let start = (m.col - 1 - m.shift) as usize;
        assert_eq!(start, 10);
        assert_eq!(&m.text.chars().skip(start).take(6).collect::<String>(), "needle");
    }

    #[test]
    fn indentation_is_trimmed_into_shift() {
        let dir = project(&[("a.txt", "\t\tfoo\n")]);
        let m = &search(dir.path(), &q("foo", false, true, "")).unwrap().files[0].matches[0];
        assert_eq!((m.col, m.shift, m.text.as_str()), (3, 2, "foo"));
    }

    #[test]
    fn include_by_folder_and_glob_and_list() {
        let dir = project(&[("src/server/a.luau", "alvo"), ("src/client/b.luau", "alvo"), ("docs/c.md", "alvo")]);
        assert_eq!(paths(&search(dir.path(), &q("alvo", false, false, "src/server")).unwrap()), ["src/server/a.luau"]);
        assert_eq!(paths(&search(dir.path(), &q("alvo", false, false, "*.luau")).unwrap()), ["src/client/b.luau", "src/server/a.luau"]);
        assert_eq!(paths(&search(dir.path(), &q("alvo", false, false, "docs, src/client")).unwrap()), ["docs/c.md", "src/client/b.luau"]);
        assert_eq!(search(dir.path(), &q("alvo", false, false, "")).unwrap().files.len(), 3);
    }

    #[test]
    fn respects_gitignore() {
        let dir = project(&[(".gitignore", "out/\n"), ("out/a.luau", "alvo"), ("src/b.luau", "alvo")]);
        assert_eq!(paths(&search(dir.path(), &q("alvo", false, false, "")).unwrap()), ["src/b.luau"]);
    }

    #[test]
    fn skips_binary_and_large_files() {
        let dir = project(&[("big.txt", &"alvo\n".repeat(500_000)), ("ok.txt", "alvo")]);
        fs::write(dir.path().join("bin.dat"), b"alvo\0\x01\x02").unwrap();
        assert_eq!(paths(&search(dir.path(), &q("alvo", false, false, "")).unwrap()), ["ok.txt"]);
    }

    #[test]
    fn stops_at_the_limit() {
        let dir = project(&[("a.txt", &"x\n".repeat(MAX_RESULTS + 5)), ("b.txt", "x")]);
        let r = search(dir.path(), &q("x", false, true, "")).unwrap();
        assert_eq!(r.files.iter().map(|f| f.matches.len()).sum::<usize>(), MAX_RESULTS);
        assert!(r.truncated);
        assert_eq!(r.files.len(), 1);
    }

    #[test]
    fn match_stays_near_the_start_of_the_text() {
        let dir = project(&[("a.txt", &format!("    {}needle", "a".repeat(35)))]);
        let m = &search(dir.path(), &q("needle", false, true, "")).unwrap().files[0].matches[0];
        assert_eq!(m.col, 40);
        assert!(m.col - 1 - m.shift <= 10);
        assert!(m.text.contains("needle"));
    }

    #[test]
    fn match_inside_the_indentation_keeps_its_highlight() {
        let dir = project(&[("a.txt", "\t\tfoo\n")]);
        let m = &search(dir.path(), &q(r"^\t", true, true, "")).unwrap().files[0].matches[0];
        assert_eq!((m.col, m.shift, m.len, m.text.as_str()), (1, 0, 1, "\t\tfoo"));
        let m = &search(dir.path(), &q(r"\s+", true, true, "")).unwrap().files[0].matches[0];
        assert!(m.shift <= m.col - 1);
    }
}
