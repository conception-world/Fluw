use crate::free::admin::redact;
use serde_json::Value;

pub const LIMIT: usize = 90;
const MATERIAL: usize = 4000;
const ASKED: usize = 1000;
const ASK: &str = "Summarize in one line of at most 12 words what the assistant did and what is left. English, no period at the end. Reply with the line only.";

fn cut(text: &str) -> String {
    text.chars().take(LIMIT).collect()
}

fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn base(path: &str) -> &str {
    path.rsplit(['/', '\\']).next().unwrap_or(path)
}

pub fn first_sentence(text: &str) -> String {
    let line = text
        .lines()
        .map(|l| l.trim().trim_start_matches(['#', '-', '*', '>', ' ']).replace("**", "").replace('`', ""))
        .find(|l| !l.is_empty())
        .unwrap_or_default();
    let end = [". ", "! ", "? "].iter().filter_map(|p| line.find(p)).min().map_or(line.len(), |i| i + 1);
    cut(line[..end].trim_end_matches('.').trim())
}

pub fn waiting(request: &Value) -> String {
    let input = &request["input"];
    let text = |pointer: &str| input.pointer(pointer).and_then(Value::as_str).unwrap_or("");
    let said = match request["tool_name"].as_str().unwrap_or("") {
        "Bash" => format!("Asks to run {}", one_line(text("/command"))),
        "Edit" | "MultiEdit" | "Write" => format!("Asks to edit {}", base(text("/file_path"))),
        "NotebookEdit" => format!("Asks to edit {}", base(text("/notebook_path"))),
        "ApplyPatch" => format!("Asks to edit {}", base(text("/changes/0/path"))),
        "AskUserQuestion" => one_line(text("/questions/0/question")),
        "ExitPlanMode" => "Plan ready for your approval".into(),
        "mcp__fluw__present_images" => match input["paths"].as_array().map_or(0, Vec::len) {
            1 => "1 image ready to pick".into(),
            n => format!("{n} images ready to pick"),
        },
        "mcp__fluw__present_model" => format!("{} ready to review", base(text("/path"))),
        tool => format!("Asks to use {}", tool.trim_start_matches("mcp__").replace("__", " ")),
    };
    cut(&said)
}

fn last_said(transcript: &[Value]) -> &str {
    let start = transcript.iter().rposition(|l| l["type"] == "fluw_user");
    let mut said = "";
    for line in &transcript[start.unwrap_or(0)..] {
        match line["type"].as_str() {
            Some("assistant") if !line["parent_tool_use_id"].is_string() => {
                for block in line.pointer("/message/content").and_then(Value::as_array).into_iter().flatten() {
                    if let Some(text) = block["text"].as_str().filter(|t| block["type"] == "text" && !t.trim().is_empty()) {
                        said = text;
                    }
                }
            }
            Some("result") => {
                if let Some(text) = line["result"].as_str().filter(|t| !t.trim().is_empty()) {
                    said = text;
                }
            }
            _ => {}
        }
    }
    said
}

pub fn material(transcript: &[Value]) -> (String, String) {
    let start = transcript.iter().rposition(|l| l["type"] == "fluw_user");
    let asked: String = start.and_then(|i| transcript[i]["text"].as_str()).unwrap_or("").chars().take(ASKED).collect();
    let said = last_said(transcript);
    let room = MATERIAL - asked.chars().count();
    let skip = said.chars().count().saturating_sub(room);
    (asked, said.chars().skip(skip).collect())
}

pub fn prompt(asked: &str, said: &str) -> String {
    format!("{ASK}\n\nUser asked:\n{asked}\n\nAssistant said:\n{said}")
}

pub fn same_turn(a: &[Value], b: &[Value]) -> bool {
    material(a) == material(b)
}

pub fn line(transcript: &[Value], ask: Option<impl FnOnce(&str) -> Result<String, String>>, secrets: &[&str]) -> String {
    let (asked, said) = material(transcript);
    if said.is_empty() {
        return String::new();
    }
    let opening = first_sentence(last_said(transcript));
    let made = ask
        .and_then(|ask| ask(&prompt(&asked, &said)).ok())
        .and_then(|reply| reply.lines().map(str::trim).find(|l| !l.is_empty()).map(|l| l.trim_end_matches('.').to_string()));
    cut(&redact(&made.unwrap_or(opening), secrets))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn ask(tool: &str, input: Value) -> Value {
        json!({"subtype": "can_use_tool", "tool_name": tool, "input": input})
    }

    fn said(text: &str) -> Value {
        json!({"type": "assistant", "message": {"content": [{"type": "text", "text": text}]}})
    }

    fn turn(asked: &str, answer: &str) -> Vec<Value> {
        vec![json!({"type": "fluw_user", "text": "old ask"}), said("Old answer."), json!({"type": "fluw_user", "text": asked}), said("Looking."), said(answer), json!({"type": "result", "result": ""})]
    }

    #[test]
    fn first_sentence_takes_the_opening_line_without_the_period_and_cuts_at_90() {
        assert_eq!(first_sentence("Fixed the sort. Then ran the tests."), "Fixed the sort");
        assert_eq!(first_sentence("\n\n## **Done!** All green"), "Done!");
        assert_eq!(first_sentence("- Moved `Robux.Price` to shared\nsecond line"), "Moved Robux.Price to shared");
        assert_eq!(first_sentence("Version 1.2 is out"), "Version 1.2 is out");
        assert_eq!(first_sentence(""), "");
        assert_eq!(first_sentence(&"word ".repeat(40)).chars().count(), LIMIT);
    }

    #[test]
    fn waiting_says_what_the_agent_asks_for() {
        assert_eq!(waiting(&ask("Bash", json!({"command": "selene\n  src/new.luau"}))), "Asks to run selene src/new.luau");
        assert_eq!(waiting(&ask("Edit", json!({"file_path": "D:\\Game\\src\\Shop.luau"}))), "Asks to edit Shop.luau");
        assert_eq!(waiting(&ask("Write", json!({"file_path": "src/a/b.ts"}))), "Asks to edit b.ts");
        assert_eq!(waiting(&ask("ApplyPatch", json!({"changes": [{"path": "src/lib.rs"}]}))), "Asks to edit lib.rs");
        assert_eq!(waiting(&ask("AskUserQuestion", json!({"questions": [{"question": "Which shop layout?"}]}))), "Which shop layout?");
        assert_eq!(waiting(&ask("ExitPlanMode", json!({"plan": "x"}))), "Plan ready for your approval");
        assert_eq!(waiting(&ask("mcp__roblox__execute_luau", json!({}))), "Asks to use roblox execute_luau");
        assert_eq!(waiting(&ask("mcp__fluw__present_images", json!({"paths": ["a.png", "b.png", "c.png"]}))), "3 images ready to pick");
        assert_eq!(waiting(&ask("mcp__fluw__present_images", json!({"paths": ["a.png"]}))), "1 image ready to pick");
        assert_eq!(waiting(&ask("mcp__fluw__present_model", json!({"path": "D:\\Art\\chest.glb"}))), "chest.glb ready to review");
        let long = waiting(&ask("Bash", json!({"command": "x".repeat(200)})));
        assert!(long.starts_with("Asks to run xxx") && long.chars().count() == LIMIT);
    }

    #[test]
    fn material_is_the_last_ask_and_the_last_answer_within_4000() {
        assert_eq!(material(&turn("Fix the sort", "Sorted by score.")), ("Fix the sort".to_string(), "Sorted by score.".to_string()));
        let (asked, answer) = material(&turn(&"a".repeat(3000), &format!("{}END", "b".repeat(5000))));
        assert_eq!(asked.chars().count() + answer.chars().count(), 4000);
        assert!(answer.ends_with("END"));
        let mut errored = turn("Go", "");
        errored.push(json!({"type": "result", "is_error": true, "result": "API Error: overloaded"}));
        assert_eq!(material(&errored).1, "API Error: overloaded");
        let sub = json!({"type": "assistant", "parent_tool_use_id": "t1", "message": {"content": [{"type": "text", "text": "subagent"}]}});
        assert_eq!(material(&[json!({"type": "fluw_user", "text": "Go"}), said("Main."), sub]).1, "Main.");
    }

    #[test]
    fn the_fallback_opens_at_the_start_of_a_long_answer_not_at_the_cut() {
        let t = turn("Go", &format!("Opening sentence. {}", "filler words ".repeat(500)));
        assert_eq!(line(&t, None::<fn(&str) -> Result<String, String>>, &[]), "Opening sentence");
    }

    #[test]
    fn same_turn_tells_an_old_transcript_from_a_newer_one() {
        let old = turn("Go", "First.");
        let mut newer = old.clone();
        assert!(same_turn(&old, &newer));
        newer.push(json!({"type": "fluw_usage"}));
        assert!(same_turn(&old, &newer));
        newer.extend(turn("Again", "Second."));
        assert!(!same_turn(&old, &newer));
    }

    #[test]
    fn prompt_is_the_exact_text() {
        assert_eq!(
            prompt("Fix it", "Fixed."),
            "Summarize in one line of at most 12 words what the assistant did and what is left. English, no period at the end. Reply with the line only.\n\nUser asked:\nFix it\n\nAssistant said:\nFixed."
        );
    }

    #[test]
    fn line_uses_the_free_answer_and_falls_back_to_the_first_sentence() {
        let t = turn("Fix the sort", "Sorted by score. Tests pass.");
        let mut sent = String::new();
        let made = line(&t, Some(|p: &str| {
            sent = p.to_string();
            Ok("  Sorted leaderboard by score, nothing left.\nextra".to_string())
        }), &[]);
        assert_eq!(made, "Sorted leaderboard by score, nothing left");
        assert!(sent.ends_with("User asked:\nFix the sort\n\nAssistant said:\nSorted by score. Tests pass."));
        assert_eq!(line(&t, None::<fn(&str) -> Result<String, String>>, &[]), "Sorted by score");
        assert_eq!(line(&t, Some(|_: &str| Err("boom".to_string())), &[]), "Sorted by score");
        assert_eq!(line(&t, Some(|_: &str| Ok("  \n".to_string())), &[]), "Sorted by score");
        assert_eq!(line(&t, Some(|_: &str| Ok("y".repeat(200))), &[]).chars().count(), LIMIT);
    }

    #[test]
    fn line_never_carries_a_secret() {
        let t = turn("Use key freellmapi-abc123", "Set freellmapi-abc123 in the env. Done.");
        assert_eq!(line(&t, None::<fn(&str) -> Result<String, String>>, &["freellmapi-abc123"]), "Set ••• in the env");
        assert_eq!(line(&t, Some(|_: &str| Ok("Stored freellmapi-abc123".to_string())), &["freellmapi-abc123", ""]), "Stored •••");
    }

    #[test]
    fn nothing_said_makes_no_call_and_no_line() {
        let called = std::cell::Cell::new(false);
        assert_eq!(line(&[json!({"type": "fluw_user", "text": "Go"})], Some(|_: &str| {
            called.set(true);
            Ok("x".to_string())
        }), &[]), "");
        assert!(!called.get());
    }
}
