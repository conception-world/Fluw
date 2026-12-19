use crate::chats::ChatMeta;
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};

const MODES: [&str; 4] = ["default", "acceptEdits", "plan", "auto"];

#[derive(Default)]
pub struct Turn {
    pending: HashMap<String, (u64, u64)>,
    pub stopping: bool,
    raw_commands: Vec<Value>,
    fallback: Vec<Value>,
    skills: Vec<String>,
    hidden: Vec<String>,
    resting: Option<String>,
}

impl Turn {
    fn merged_commands(&self) -> Vec<Value> {
        let raw = if self.raw_commands.is_empty() { &self.fallback } else { &self.raw_commands };
        commands_of(&json!({ "response": { "commands": raw } }), &self.skills, &self.hidden)
    }
}

pub struct Effect {
    pub meta_changed: bool,
    pub record: bool,
    pub catalog: Option<Value>,
    pub turn_end: bool,
    pub init_done: bool,
}

fn text_lines(text: &str) -> u64 {
    let trimmed = text.trim_end_matches('\n');
    if trimmed.is_empty() { 0 } else { trimmed.split('\n').count() as u64 }
}

fn str_of<'a>(value: &'a Value, key: &str) -> &'a str {
    value.get(key).and_then(Value::as_str).unwrap_or("")
}

fn patch_counts(changes: &Value) -> (u64, u64) {
    changes.as_array().into_iter().flatten().fold((0, 0), |(a, r), change| {
        let diff = str_of(change, "diff");
        match change.pointer("/kind/type").and_then(Value::as_str) {
            Some("add") => (a + text_lines(diff), r),
            Some("delete") => (a, r + text_lines(diff)),
            _ => {
                let plus = diff.lines().filter(|l| l.starts_with('+') && !l.starts_with("+++")).count() as u64;
                let minus = diff.lines().filter(|l| l.starts_with('-') && !l.starts_with("---")).count() as u64;
                (a + plus, r + minus)
            }
        }
    })
}

pub fn counts(tool: &str, input: &Value) -> (u64, u64) {
    match tool {
        "ApplyPatch" => patch_counts(&input["changes"]),
        "Edit" => (text_lines(str_of(input, "new_string")), text_lines(str_of(input, "old_string"))),
        "MultiEdit" => input
            .get("edits")
            .and_then(Value::as_array)
            .map(|edits| {
                edits.iter().fold((0, 0), |(a, r), edit| {
                    (a + text_lines(str_of(edit, "new_string")), r + text_lines(str_of(edit, "old_string")))
                })
            })
            .unwrap_or((0, 0)),
        "Write" => (text_lines(str_of(input, "content")), 0),
        _ => (0, 0),
    }
}

pub fn models_of(response: &Value) -> Vec<Value> {
    let Some(models) = response.pointer("/response/models").and_then(Value::as_array) else { return Vec::new() };
    models
        .iter()
        .filter(|m| m.get("disabled").and_then(Value::as_bool) != Some(true))
        .filter_map(|m| {
            let value = str_of(m, "value");
            if value.is_empty() || value == "default" {
                return None;
            }
            let name = str_of(m, "displayName");
            Some(json!({
                "value": value,
                "displayName": if name.is_empty() { value } else { name },
                "description": str_of(m, "description"),
                "efforts": m.get("supportedEffortLevels").cloned().unwrap_or_else(|| json!([])),
            }))
        })
        .collect()
}

pub fn commands_of(response: &Value, skills: &[String], hidden: &[String]) -> Vec<Value> {
    let Some(commands) = response.pointer("/response/commands").and_then(Value::as_array) else { return Vec::new() };
    let mut seen: HashSet<String> = HashSet::new();
    let mut out = Vec::new();
    for c in commands {
        let name = str_of(c, "name").trim_start_matches('/').to_string();
        if name.is_empty() || hidden.contains(&name) || !seen.insert(name.clone()) {
            continue;
        }
        let kind = if c.get("builtin").and_then(Value::as_bool) == Some(true) {
            "builtin"
        } else if name.starts_with("mcp__") || name.ends_with(" (MCP)") {
            "mcp"
        } else if c.get("plugin").map_or(false, Value::is_string) || name.contains(':') {
            "plugin"
        } else if skills.contains(&name) {
            "skill"
        } else {
            "command"
        };
        let menu = str_of(c, "menuDescription");
        let description = if menu.is_empty() { str_of(c, "description") } else { menu };
        out.push(json!({ "name": name, "description": description, "hint": str_of(c, "argumentHint"), "kind": kind }));
    }
    out
}

fn names(value: Option<&Value>) -> Vec<String> {
    value
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(|v| v.as_str().map(String::from)).collect())
        .unwrap_or_default()
}

fn usage_total(message: &Value) -> u64 {
    ["input_tokens", "cache_read_input_tokens", "cache_creation_input_tokens"]
        .iter()
        .map(|k| message.pointer(&format!("/usage/{k}")).and_then(Value::as_u64).unwrap_or(0))
        .sum()
}

pub fn apply(meta: &mut ChatMeta, turn: &mut Turn, line: &Value) -> Effect {
    let before = meta.clone();
    let mut effect = Effect { meta_changed: false, record: true, catalog: None, turn_end: false, init_done: false };
    let kind = str_of(line, "type");
    match kind {
        "stream_event" => effect.record = false,
        "control_response" => {
            let response = line.get("response").cloned().unwrap_or(Value::Null);
            let ok = str_of(&response, "subtype") != "error";
            match str_of(&response, "request_id") {
                "fluw-init" => {
                    effect.record = false;
                    effect.init_done = true;
                    if ok {
                        turn.raw_commands = response
                            .pointer("/response/commands")
                            .and_then(Value::as_array)
                            .cloned()
                            .unwrap_or_default();
                        let mut catalog = json!({ "models": models_of(&response) });
                        let commands = turn.merged_commands();
                        if !commands.is_empty() {
                            catalog["commands"] = Value::Array(commands);
                        }
                        effect.catalog = Some(catalog);
                    }
                }
                "fluw-usage" => effect.record = false,
                "fluw-remote" => {
                    meta.remote_url = if ok {
                        response.pointer("/response/session_url").and_then(Value::as_str).map(String::from)
                    } else {
                        None
                    };
                }
                _ => {}
            }
        }
        "system" if str_of(line, "subtype") == "init" => {
            if let Some(id) = line.get("session_id").and_then(Value::as_str) {
                meta.session_id = Some(id.to_string());
            }
            if let Some(model) = line.get("model").and_then(Value::as_str) {
                meta.active_model = model.to_string();
            }
            let mode = str_of(line, "permissionMode");
            if MODES.contains(&mode) {
                meta.mode = mode.to_string();
            }
            if line.get("slash_commands").is_some() || line.get("skills").is_some() {
                turn.fallback = names(line.get("slash_commands")).into_iter().map(|n| json!({ "name": n })).collect();
                turn.skills = names(line.get("skills"));
                turn.hidden = names(line.get("terminal_slash_commands"));
                effect.catalog = Some(json!({ "commands": turn.merged_commands() }));
            }
        }
        "assistant" => {
            let message = line.get("message").cloned().unwrap_or(Value::Null);
            let context = usage_total(&message);
            if context > 0 && !line.get("parent_tool_use_id").is_some_and(Value::is_string) {
                meta.context_tokens = context;
            }
            for block in message.get("content").and_then(Value::as_array).into_iter().flatten() {
                let name = str_of(block, "name");
                if str_of(block, "type") == "tool_use" && matches!(name, "Edit" | "MultiEdit" | "Write" | "ApplyPatch") {
                    let input = block.get("input").cloned().unwrap_or(Value::Null);
                    turn.pending.insert(str_of(block, "id").to_string(), counts(name, &input));
                }
            }
        }
        "user" => {
            let blocks = line.pointer("/message/content").and_then(Value::as_array).cloned().unwrap_or_default();
            for block in blocks.iter().filter(|b| str_of(b, "type") == "tool_result") {
                if let Some((added, removed)) = turn.pending.remove(str_of(block, "tool_use_id")) {
                    if block.get("is_error").and_then(Value::as_bool) != Some(true) {
                        meta.added += added;
                        meta.removed += removed;
                    }
                }
            }
        }
        "control_request" if line.pointer("/request/subtype").and_then(Value::as_str) == Some("can_use_tool") => {
            if meta.status != "waiting" {
                turn.resting = Some(meta.summary.clone());
            }
            meta.status = "waiting".into();
            meta.summary = super::summary::waiting(&line["request"]);
        }
        "result" => {
            let usage = line
                .get("model_usage_since_last_result")
                .filter(|v| v.is_object())
                .or_else(|| line.get("modelUsage"))
                .and_then(Value::as_object);
            for model in usage.into_iter().flat_map(|m| m.values()) {
                meta.cost_usd += model.get("costUSD").and_then(Value::as_f64).unwrap_or(0.0);
                meta.context_window = meta.context_window.max(model.get("contextWindow").and_then(Value::as_u64).unwrap_or(0));
            }
            effect.turn_end = true;
            let errored = line.get("is_error").and_then(Value::as_bool) == Some(true);
            meta.status = if turn.stopping || !errored { "idle" } else { "error" }.into();
            turn.stopping = false;
            meta.unread = true;
        }
        "fluw_usage" => {
            effect.record = false;
            meta.context_tokens = line.get("contextTokens").and_then(Value::as_u64).unwrap_or(meta.context_tokens);
            meta.context_window = line.get("contextWindow").and_then(Value::as_u64).unwrap_or(meta.context_window);
        }
        "fluw_user" => {
            meta.status = "running".into();
            meta.unread = false;
        }
        "fluw_reply" if meta.status == "waiting" => meta.status = "running".into(),
        "system" if str_of(line, "subtype") == "task_notification" => meta.status = "running".into(),
        "fluw_exit" => {
            if meta.status == "running" || meta.status == "waiting" {
                meta.status = "idle".into();
            }
            meta.remote_url = None;
        }
        "fluw_error" => meta.status = "error".into(),
        _ => {}
    }
    if before.status == "waiting" && meta.status != "waiting" {
        if let Some(summary) = turn.resting.take() {
            meta.summary = summary;
        }
    }
    effect.meta_changed = *meta != before;
    effect
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fresh() -> ChatMeta {
        serde_json::from_value(json!({
            "id": "c-1", "title": "New chat", "created": 1, "sessionId": null, "status": "idle",
            "unread": false, "model": "", "activeModel": "", "mode": "acceptEdits", "effort": "",
            "ultracode": false, "operator": "claude", "added": 0, "removed": 0, "contextTokens": 0,
            "contextWindow": 0, "costUsd": 0.0, "remoteUrl": null
        }))
        .unwrap()
    }

    fn run(meta: &mut ChatMeta, turn: &mut Turn, line: Value) -> Effect {
        apply(meta, turn, &line)
    }

    #[test]
    fn init_records_session_and_model() {
        let (mut m, mut t) = (fresh(), Turn::default());
        let e = run(&mut m, &mut t, json!({"type":"system","subtype":"init","session_id":"s1","model":"claude-haiku-5-5","permissionMode":"plan",
            "skills":["makeui"],"slash_commands":["compact","makeui","theme"],"terminal_slash_commands":["theme"]}));
        assert_eq!(m.session_id.as_deref(), Some("s1"));
        assert_eq!(m.active_model, "claude-haiku-5-5");
        assert_eq!(m.mode, "plan");
        assert!(e.meta_changed && e.record);
        let commands = e.catalog.unwrap()["commands"].clone();
        assert_eq!(commands.as_array().unwrap().len(), 2);
        assert_eq!(commands[1]["kind"], "skill");
        assert_eq!(commands[0]["description"], "");
    }

    #[test]
    fn fluw_init_then_system_init_merges_catalog() {
        let (mut m, mut t) = (fresh(), Turn::default());
        run(&mut m, &mut t, json!({"type":"control_response","response":{"subtype":"success","request_id":"fluw-init","response":{
            "commands":[{"name":"compact","description":"Compact","builtin":true},{"name":"theme","builtin":true},{"name":"myskill","description":"S"}],"models":[]}}}));
        let e = run(&mut m, &mut t, json!({"type":"system","subtype":"init","skills":["myskill"],"terminal_slash_commands":["theme"],"slash_commands":["compact","theme","myskill"]}));
        let commands = e.catalog.unwrap()["commands"].clone();
        assert_eq!(commands.as_array().unwrap().len(), 2);
        assert_eq!(commands[0]["description"], "Compact");
        assert_eq!(commands[0]["kind"], "builtin");
        assert_eq!(commands[1]["kind"], "skill");
        assert_eq!(commands[1]["description"], "S");
    }

    #[test]
    fn error_fluw_init_has_no_catalog() {
        let (mut m, mut t) = (fresh(), Turn::default());
        let e = run(&mut m, &mut t, json!({"type":"control_response","response":{"subtype":"error","request_id":"fluw-init","error":"x"}}));
        assert!(e.init_done && e.catalog.is_none() && !e.record);
    }

    #[test]
    fn init_ignores_unknown_mode() {
        let (mut m, mut t) = (fresh(), Turn::default());
        run(&mut m, &mut t, json!({"type":"system","subtype":"init","permissionMode":"bypassPermissions"}));
        assert_eq!(m.mode, "acceptEdits");
    }

    #[test]
    fn assistant_updates_context() {
        let (mut m, mut t) = (fresh(), Turn::default());
        run(&mut m, &mut t, json!({"type":"assistant","message":{"id":"m","content":[],"usage":{"input_tokens":2,"cache_creation_input_tokens":72739,"cache_read_input_tokens":10,"output_tokens":16}}}));
        assert_eq!(m.context_tokens, 72751);
    }

    fn edit_flow(is_error: bool) -> ChatMeta {
        let (mut m, mut t) = (fresh(), Turn::default());
        run(&mut m, &mut t, json!({"type":"assistant","message":{"content":[{"type":"tool_use","id":"t1","name":"Edit","input":{"file_path":"a","old_string":"x","new_string":"y\nz\n"}}]}}));
        run(&mut m, &mut t, json!({"type":"user","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"t1","content":"ok","is_error":is_error}]}}));
        m
    }

    #[test]
    fn accepted_edit_counts_lines() {
        let m = edit_flow(false);
        assert_eq!((m.added, m.removed), (2, 1));
    }

    #[test]
    fn failed_edit_counts_nothing() {
        let m = edit_flow(true);
        assert_eq!((m.added, m.removed), (0, 0));
    }

    #[test]
    fn write_counts_added_only() {
        let (mut m, mut t) = (fresh(), Turn::default());
        run(&mut m, &mut t, json!({"type":"assistant","message":{"content":[{"type":"tool_use","id":"w","name":"Write","input":{"file_path":"a","content":"a\nb\nc"}}]}}));
        run(&mut m, &mut t, json!({"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"w","content":"ok"}]}}));
        assert_eq!((m.added, m.removed), (3, 0));
        assert_eq!(counts("MultiEdit", &json!({"edits":[{"old_string":"a","new_string":"b\nc"},{"old_string":"","new_string":"d"}]})), (3, 1));
    }

    #[test]
    fn result_sums_cost_and_takes_max_window() {
        let (mut m, mut t) = (fresh(), Turn::default());
        m.status = "running".into();
        let e = run(&mut m, &mut t, json!({"type":"result","subtype":"success","is_error":false,
            "model_usage_since_last_result":{"a":{"costUSD":0.01,"contextWindow":200000},"b":{"costUSD":0.0186,"contextWindow":1000000}}}));
        assert!((m.cost_usd - 0.0286).abs() < 1e-9);
        assert_eq!(m.context_window, 1000000);
        assert!(e.turn_end && m.unread);
        assert_eq!(m.status, "idle");
    }

    #[test]
    fn result_falls_back_to_model_usage() {
        let (mut m, mut t) = (fresh(), Turn::default());
        run(&mut m, &mut t, json!({"type":"result","modelUsage":{"a":{"costUSD":0.5,"contextWindow":10}}}));
        assert_eq!(m.cost_usd, 0.5);
    }

    #[test]
    fn result_after_stop_is_idle_even_with_error() {
        let (mut m, mut t) = (fresh(), Turn::default());
        t.stopping = true;
        run(&mut m, &mut t, json!({"type":"result","subtype":"error_during_execution","is_error":true}));
        assert_eq!(m.status, "idle");
        assert!(!t.stopping);
    }

    #[test]
    fn result_error_is_error() {
        let (mut m, mut t) = (fresh(), Turn::default());
        run(&mut m, &mut t, json!({"type":"result","is_error":true}));
        assert_eq!(m.status, "error");
    }

    #[test]
    fn permission_request_waits() {
        let (mut m, mut t) = (fresh(), Turn::default());
        run(&mut m, &mut t, json!({"type":"control_request","request_id":"a","request":{"subtype":"can_use_tool","tool_name":"Write","input":{}}}));
        assert_eq!(m.status, "waiting");
    }

    #[test]
    fn waiting_shows_the_request_and_leaving_brings_the_turn_summary_back() {
        let (mut m, mut t) = (fresh(), Turn::default());
        m.summary = "Sorted the leaderboard".into();
        run(&mut m, &mut t, json!({"type":"fluw_user","text":"go"}));
        let ask = |tool: &str, input: Value| json!({"type":"control_request","request_id":"a","request":{"subtype":"can_use_tool","tool_name":tool,"input":input}});
        run(&mut m, &mut t, ask("Bash", json!({"command":"selene src"})));
        assert_eq!((m.status.as_str(), m.summary.as_str()), ("waiting", "Asks to run selene src"));
        run(&mut m, &mut t, ask("ExitPlanMode", json!({})));
        assert_eq!(m.summary, "Plan ready for your approval");
        run(&mut m, &mut t, json!({"type":"fluw_reply","requestId":"a","allow":true}));
        assert_eq!((m.status.as_str(), m.summary.as_str()), ("running", "Sorted the leaderboard"));
        run(&mut m, &mut t, ask("AskUserQuestion", json!({"questions":[{"question":"Which layout?"}]})));
        assert_eq!(m.summary, "Which layout?");
        run(&mut m, &mut t, json!({"type":"fluw_exit"}));
        assert_eq!((m.status.as_str(), m.summary.as_str()), ("idle", "Sorted the leaderboard"));
        run(&mut m, &mut t, json!({"type":"fluw_reply","requestId":"late","allow":true,"answer":{"action":"send"}}));
        assert_eq!(m.status, "idle");
    }

    #[test]
    fn subagent_usage_does_not_touch_context() {
        let (mut m, mut t) = (fresh(), Turn::default());
        run(&mut m, &mut t, json!({"type":"assistant","message":{"content":[],"usage":{"input_tokens":100}}}));
        run(&mut m, &mut t, json!({"type":"assistant","parent_tool_use_id":"toolu_1","message":{"content":[],"usage":{"input_tokens":5}}}));
        assert_eq!(m.context_tokens, 100);
        run(&mut m, &mut t, json!({"type":"assistant","parent_tool_use_id":null,"message":{"content":[],"usage":{"input_tokens":7}}}));
        assert_eq!(m.context_tokens, 7);
    }

    #[test]
    fn exit_clears_remote_url_and_notice_keeps_status() {
        let (mut m, mut t) = (fresh(), Turn::default());
        m.remote_url = Some("https://x".into());
        m.status = "running".into();
        run(&mut m, &mut t, json!({"type":"fluw_notice","text":"Model didn't change"}));
        assert_eq!(m.status, "running");
        run(&mut m, &mut t, json!({"type":"fluw_exit"}));
        assert_eq!((m.status.as_str(), m.remote_url.clone()), ("idle", None));
    }

    #[test]
    fn stream_event_is_not_recorded() {
        let (mut m, mut t) = (fresh(), Turn::default());
        let e = run(&mut m, &mut t, json!({"type":"stream_event","event":{}}));
        assert!(!e.record && !e.meta_changed);
    }

    #[test]
    fn fluw_init_has_models_without_default() {
        let (mut m, mut t) = (fresh(), Turn::default());
        let e = run(&mut m, &mut t, json!({"type":"control_response","response":{"subtype":"success","request_id":"fluw-init","response":{
            "commands":[{"name":"compact","description":"d","argumentHint":"","builtin":true}],
            "models":[{"value":"default","displayName":"Default"},
                      {"value":"opus","displayName":"Opus","description":"x","supportedEffortLevels":["low","max"]},
                      {"value":"off","disabled":true},{"value":"sonnet"}]}}}));
        assert!(!e.record && e.init_done);
        let catalog = e.catalog.unwrap();
        let models = catalog["models"].as_array().unwrap();
        assert_eq!(models.len(), 2);
        assert_eq!(models[0]["efforts"], json!(["low", "max"]));
        assert_eq!(models[1]["displayName"], "sonnet");
        assert_eq!(catalog["commands"][0]["kind"], "builtin");
    }

    #[test]
    fn remote_url_set_and_cleared() {
        let (mut m, mut t) = (fresh(), Turn::default());
        run(&mut m, &mut t, json!({"type":"control_response","response":{"subtype":"success","request_id":"fluw-remote","response":{"session_url":"https://x"}}}));
        assert_eq!(m.remote_url.as_deref(), Some("https://x"));
        run(&mut m, &mut t, json!({"type":"control_response","response":{"subtype":"error","request_id":"fluw-remote","error":"no"}}));
        assert_eq!(m.remote_url, None);
    }

    #[test]
    fn synthetic_lines_drive_status() {
        let (mut m, mut t) = (fresh(), Turn::default());
        run(&mut m, &mut t, json!({"type":"fluw_user","text":"hi"}));
        assert_eq!(m.status, "running");
        run(&mut m, &mut t, json!({"type":"fluw_exit"}));
        assert_eq!(m.status, "idle");
        run(&mut m, &mut t, json!({"type":"fluw_error","text":"x"}));
        assert_eq!(m.status, "error");
        run(&mut m, &mut t, json!({"type":"fluw_exit"}));
        assert_eq!(m.status, "error");
    }

    #[test]
    fn commands_of_classifies_five_kinds() {
        let response = json!({"response":{"commands":[
            {"name":"/compact","description":"c","argumentHint":"[x]","builtin":true},
            {"name":"mcp__a__b","description":"m"},
            {"name":"plug:cmd","description":"p"},
            {"name":"myskill","description":"s","menuDescription":"menu"},
            {"name":"other","description":"o"},
            {"name":"theme","builtin":true},
            {"name":"other"},
            {"name":""}]}});
        let out = commands_of(&response, &["myskill".to_string()], &["theme".to_string()]);
        let kinds: Vec<&str> = out.iter().map(|c| c["kind"].as_str().unwrap()).collect();
        assert_eq!(kinds, ["builtin", "mcp", "plugin", "skill", "command"]);
        assert_eq!(out[0]["name"], "compact");
        assert_eq!(out[0]["hint"], "[x]");
        assert_eq!(out[3]["description"], "menu");
    }

    #[test]
    fn finished_background_task_starts_a_turn() {
        let (mut m, mut t) = (fresh(), Turn::default());
        run(&mut m, &mut t, json!({"type":"system","subtype":"task_notification","status":"completed"}));
        assert_eq!(m.status, "running");
        run(&mut m, &mut t, json!({"type":"result","subtype":"success","is_error":false}));
        assert_eq!(m.status, "idle");
    }
    #[test]
    fn usage_line_sets_context_without_recording() {
        let (mut m, mut t) = (fresh(), Turn::default());
        let e = run(&mut m, &mut t, json!({"type":"fluw_usage","contextTokens":900,"contextWindow":272000}));
        assert!(!e.record && e.meta_changed);
        assert_eq!((m.context_tokens, m.context_window), (900, 272_000));
    }

    #[test]
    fn apply_patch_counts_diff_lines() {
        let (mut m, mut t) = (fresh(), Turn::default());
        let changes = json!([
            {"path": "a.luau", "kind": {"type": "update"}, "diff": "--- a\n+++ b\n-1\n+2\n+3"},
            {"path": "b.luau", "kind": {"type": "add"}, "diff": "x\ny\n"}
        ]);
        run(&mut m, &mut t, json!({"type":"assistant","message":{"content":[{"type":"tool_use","id":"p1","name":"ApplyPatch","input":{"changes":changes}}]}}));
        run(&mut m, &mut t, json!({"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"p1","content":"Applied.","is_error":false}]}}));
        assert_eq!((m.added, m.removed), (4, 1));
    }
}
