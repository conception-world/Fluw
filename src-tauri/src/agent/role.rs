use crate::chat_commands::blocking;
use serde::Serialize;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

const DIRS: [&str; 2] = [".claude/agents", ".fluw/agents"];
const OPERATORS: [&str; 3] = ["claude", "codex", "free"];

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Role {
    pub name: String,
    pub description: String,
    pub from: String,
    pub operator: Option<String>,
    pub model: Option<String>,
    pub body: String,
}

#[derive(Serialize, Clone, Debug, Default, PartialEq)]
pub struct RoleList {
    pub roles: Vec<Role>,
    pub problems: Vec<String>,
}

fn unquote(value: &str) -> &str {
    let value = value.trim();
    for quote in ['"', '\''] {
        if let Some(inner) = value.strip_prefix(quote).and_then(|v| v.strip_suffix(quote)) {
            return inner;
        }
    }
    value
}

fn valid_name(name: &str) -> bool {
    !name.is_empty() && name.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

struct Front {
    fields: Vec<(String, String)>,
    body: String,
}

impl Front {
    fn get(&self, key: &str) -> Option<String> {
        self.fields.iter().rev().find(|(k, _)| k == key).map(|(_, v)| unquote(v).to_string()).filter(|v| !v.is_empty())
    }
}

fn front(text: &str) -> Option<Front> {
    let mut lines = text.trim_start_matches('\u{feff}').lines();
    if lines.next().map(str::trim_end) != Some("---") {
        return None;
    }
    let mut fields: Vec<(String, String)> = Vec::new();
    let mut closed = false;
    for line in lines.by_ref() {
        let line = line.trim();
        if line == "---" {
            closed = true;
            break;
        }
        if let Some((key, value)) = line.split_once(':') {
            fields.push((key.trim().to_ascii_lowercase(), value.trim().to_string()));
        }
    }
    if !closed {
        return None;
    }
    let body = lines.collect::<Vec<_>>().join("\n").trim().to_string();
    Some(Front { fields, body })
}

fn md_files(dir: &Path) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_file() && p.extension().is_some_and(|e| e.eq_ignore_ascii_case("md")))
        .collect();
    files.sort();
    files
}

pub fn parse(file_name: &str, text: &str) -> Result<Role, String> {
    let head = front(text).ok_or_else(|| format!("{file_name}: missing frontmatter."))?;
    let stem = Path::new(file_name).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let name = head.get("name").unwrap_or(stem).to_lowercase();
    if !valid_name(&name) {
        return Err(format!("{file_name}: name must be lowercase letters, digits and - only."));
    }
    let operator = match head.get("operator").or_else(|| head.get("agent")).map(|a| a.to_lowercase()) {
        None => None,
        Some(a) if OPERATORS.contains(&a.as_str()) => Some(a),
        Some(_) => return Err(format!("{file_name}: agent must be claude, codex or free.")),
    };
    Ok(Role {
        name,
        description: head.get("description").unwrap_or_default(),
        from: String::new(),
        operator,
        model: head.get("model").filter(|m| m != "inherit"),
        body: head.body,
    })
}

pub fn list(root: &Path) -> RoleList {
    let mut found: BTreeMap<String, Role> = BTreeMap::new();
    let mut problems = Vec::new();
    for dir in DIRS {
        for path in md_files(&root.join(dir)) {
            let file_name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            let parsed = fs::read_to_string(&path)
                .map_err(|_| format!("{file_name}: couldn't read the file."))
                .and_then(|text| parse(&file_name, &text));
            match parsed {
                Ok(role) => {
                    found.insert(role.name.clone(), Role { from: format!("{dir}/{file_name}"), ..role });
                }
                Err(e) => problems.push(e),
            }
        }
    }
    RoleList { roles: found.into_values().collect(), problems }
}

#[tauri::command]
pub async fn role_list(project: String) -> Result<RoleList, String> {
    blocking(move || Ok(list(Path::new(&project)))).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_fields_and_the_operator_alias() {
        let role = parse("tester.md", "---\nname: tester\ndescription: Writes tests\nmodel: haiku\nagent: codex\n---\nYou write tests.\n\nUse TestEZ.\n").unwrap();
        assert_eq!(role.name, "tester");
        assert_eq!(role.description, "Writes tests");
        assert_eq!(role.model.as_deref(), Some("haiku"));
        assert_eq!(role.operator.as_deref(), Some("codex"));
        assert_eq!(role.body, "You write tests.\n\nUse TestEZ.");
        assert_eq!(parse("a.md", "---\noperator: Free\n---\n").unwrap().operator.as_deref(), Some("free"));
        let plain = parse("Designer.md", "\u{feff}---\nmodel: inherit\n---\nDraw.").unwrap();
        assert_eq!((plain.name.as_str(), plain.model, plain.operator), ("designer", None, None));
    }

    #[test]
    fn problems_name_the_file() {
        assert_eq!(parse("x.md", "---\nagent: gemini\n---\n").unwrap_err(), "x.md: agent must be claude, codex or free.");
        assert_eq!(parse("x.md", "Just text.").unwrap_err(), "x.md: missing frontmatter.");
        assert_eq!(parse("x.md", "---\nname: x\n").unwrap_err(), "x.md: missing frontmatter.");
        assert_eq!(parse("x.md", "---\nname: My Role\n---\n").unwrap_err(), "x.md: name must be lowercase letters, digits and - only.");
    }

    #[test]
    fn fluw_folder_wins_over_claude_folder() {
        let dir = tempfile::tempdir().unwrap();
        let claude = dir.path().join(".claude").join("agents");
        let fluw = dir.path().join(".fluw").join("agents");
        fs::create_dir_all(&claude).unwrap();
        fs::create_dir_all(&fluw).unwrap();
        fs::write(claude.join("tester.md"), "---\nname: tester\nmodel: opus\n---\nFrom Claude.").unwrap();
        fs::write(claude.join("reviewer.md"), "---\n---\nReviews.").unwrap();
        fs::write(fluw.join("tester.md"), "---\nname: tester\nmodel: haiku\n---\nFrom Fluw.").unwrap();
        fs::write(fluw.join("bad.md"), "---\nagent: x\n---\n").unwrap();
        fs::write(fluw.join("notes.txt"), "nothing").unwrap();
        let found = list(dir.path());
        let names: Vec<&str> = found.roles.iter().map(|r| r.name.as_str()).collect();
        assert_eq!(names, ["reviewer", "tester"]);
        let tester = &found.roles[1];
        assert_eq!((tester.model.as_deref(), tester.body.as_str(), tester.from.as_str()), (Some("haiku"), "From Fluw.", ".fluw/agents/tester.md"));
        assert_eq!(found.problems, ["bad.md: agent must be claude, codex or free."]);
        assert!(list(&dir.path().join("none")).roles.is_empty());
    }
}
