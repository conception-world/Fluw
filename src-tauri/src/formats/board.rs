use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Card {
    pub id: String,
    pub text: String,
    pub done: bool,
    pub tags: Vec<String>,
    pub links: Vec<String>,
    pub chat: Option<String>,
    pub by_agent: bool,
    pub mark: Option<char>,
    pub trail: String,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Column {
    pub id: String,
    pub title: String,
    pub cards: Vec<Card>,
    pub head: Vec<String>,
    pub tail: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Board {
    pub frontmatter: String,
    pub columns: Vec<Column>,
    pub settings: String,
    pub eol: String,
    pub final_newline: bool,
}

impl Default for Board {
    fn default() -> Self {
        Board { frontmatter: String::new(), columns: vec![], settings: String::new(), eol: "\n".into(), final_newline: true }
    }
}

#[derive(Debug, Clone, Default)]
pub struct CardPatch {
    pub text: Option<String>,
    pub done: Option<bool>,
    pub chat: Option<Option<String>>,
    pub by_agent: Option<bool>,
}

const SETTINGS_MARK: &str = "%% kanban:settings";
const COMMENT_OPEN: &str = "<!--fluw";

fn is_card_start(line: &str) -> bool {
    let b = line.as_bytes();
    b.len() >= 5 && line.starts_with("- [") && b[4] == b']' && (b.len() == 5 || b[5] == b' ')
}

fn is_id(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-')
}

fn parse_card(first: &str, rest: &[String]) -> Card {
    let mark = first.as_bytes()[3] as char;
    let done = mark != ' ';
    let tail_part = first.get(5..).unwrap_or("");
    let mut body = tail_part.trim().to_string();
    let trail = tail_part[tail_part.trim_end().len()..].to_string();
    let mut id = String::new();
    if let Some(pos) = body.rfind(" ^") {
        if is_id(&body[pos + 2..]) {
            id = body[pos + 2..].to_string();
            body.truncate(pos);
        }
    } else if let Some(stripped) = body.strip_prefix('^') {
        if is_id(stripped) {
            id = stripped.to_string();
            body.clear();
        }
    }
    let mut chat = None;
    let mut by_agent = false;
    if let Some(start) = body.rfind(COMMENT_OPEN) {
        if body.ends_with("-->") {
            let inner = &body[start + COMMENT_OPEN.len()..body.len() - 3];
            for token in inner.split_whitespace() {
                if let Some(v) = token.strip_prefix("chat=") {
                    chat = Some(v.to_string());
                } else if token == "agent" {
                    by_agent = true;
                }
            }
            body.truncate(start);
            body = body.trim_end().to_string();
        }
    }
    let mut text = body;
    for line in rest {
        text.push('\n');
        text.push_str(line);
    }
    let mut card = Card { id, text, done, chat, by_agent, mark: Some(mark), trail, ..Card::default() };
    refresh_card(&mut card);
    card
}

fn refresh_card(card: &mut Card) {
    card.tags.clear();
    card.links.clear();
    for line in card.text.lines() {
        let mut rest = line;
        while let Some(start) = rest.find("[[") {
            let after = &rest[start + 2..];
            let Some(end) = after.find("]]") else { break };
            let target = after[..end].split('|').next().unwrap_or("").trim();
            if !target.is_empty() && !card.links.iter().any(|l| l == target) {
                card.links.push(target.to_string());
            }
            rest = &after[end + 2..];
        }
    }
    let first = card.text.split('\n').next().unwrap_or("");
    let mut outside = String::new();
    let mut depth = false;
    let chars: Vec<char> = first.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '[' && chars.get(i + 1) == Some(&'[') {
            depth = true;
            i += 2;
            continue;
        }
        if depth && chars[i] == ']' && chars.get(i + 1) == Some(&']') {
            depth = false;
            i += 2;
            continue;
        }
        if !depth {
            outside.push(chars[i]);
        }
        i += 1;
    }
    for word in outside.split_whitespace() {
        if let Some(tag) = word.strip_prefix('#') {
            if !tag.is_empty() && !tag.chars().all(|c| c.is_ascii_digit()) && !card.tags.iter().any(|t| t == tag) {
                card.tags.push(tag.trim_end_matches(|c: char| ",.;:!?)".contains(c)).to_string());
            }
        }
    }
}

pub fn parse(text: &str) -> Board {
    let eol = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let mut lines: Vec<String> = text.split('\n').map(|l| l.strip_suffix('\r').unwrap_or(l).to_string()).collect();
    let settings_at = lines.iter().position(|l| l.trim_end() == SETTINGS_MARK);
    let mut final_newline = true;
    let settings = match settings_at {
        Some(at) => {
            let s = lines[at..].join("\n");
            lines.truncate(at);
            s
        }
        None => {
            if lines.last().is_some_and(|l| l.is_empty()) {
                lines.pop();
            } else {
                final_newline = false;
            }
            String::new()
        }
    };
    let first_heading = lines.iter().position(|l| l.starts_with("## ")).unwrap_or(lines.len());
    let mut frontmatter = lines[..first_heading].join("\n");
    if first_heading > 0 {
        frontmatter.push('\n');
    }
    let mut columns: Vec<Column> = Vec::new();
    let mut body: Vec<Vec<String>> = Vec::new();
    for line in &lines[first_heading..] {
        if let Some(title) = line.strip_prefix("## ") {
            columns.push(Column { title: title.to_string(), ..Column::default() });
            body.push(Vec::new());
        } else {
            body.last_mut().unwrap().push(line.clone());
        }
    }
    for (column, lines) in columns.iter_mut().zip(body) {
        let starts: Vec<usize> = lines.iter().enumerate().filter(|(_, l)| is_card_start(l)).map(|(i, _)| i).collect();
        let Some(&first) = starts.first() else {
            column.head = lines;
            continue;
        };
        column.head = lines[..first].to_vec();
        let mut end = lines.len();
        while end > first && lines[end - 1].trim().is_empty() {
            end -= 1;
        }
        column.tail = lines[end..].to_vec();
        for (n, &start) in starts.iter().enumerate() {
            let stop = starts.get(n + 1).copied().unwrap_or(end);
            column.cards.push(parse_card(&lines[start], &lines[start + 1..stop]));
        }
    }
    Board { frontmatter, columns, settings, eol: eol.into(), final_newline }
}

fn card_lines(card: &Card) -> Vec<String> {
    let mut parts = card.text.split('\n');
    let first = parts.next().unwrap_or("");
    let mark = match card.mark {
        Some(m) if (m != ' ') == card.done => m,
        _ if card.done => 'x',
        _ => ' ',
    };
    let mut head = format!("- [{mark}]");
    if !first.is_empty() {
        head.push(' ');
        head.push_str(first);
    }
    if card.chat.is_some() || card.by_agent {
        head.push_str(" <!--fluw");
        if let Some(chat) = &card.chat {
            head.push_str(&format!(" chat={chat}"));
        }
        if card.by_agent {
            head.push_str(" agent");
        }
        head.push_str("-->");
    }
    if !card.id.is_empty() {
        head.push_str(&format!(" ^{}", card.id));
    }
    head.push_str(&card.trail);
    let mut out = vec![head];
    out.extend(parts.map(String::from));
    out
}

pub fn serialize(board: &Board) -> String {
    let mut lines: Vec<String> = Vec::new();
    let mut out = board.frontmatter.replace("\r\n", "\n");
    for column in &board.columns {
        lines.push(format!("## {}", column.title));
        lines.extend(column.head.iter().cloned());
        for card in &column.cards {
            lines.extend(card_lines(card));
        }
        lines.extend(column.tail.iter().cloned());
    }
    for line in &lines {
        out.push_str(line);
        out.push('\n');
    }
    if board.settings.is_empty() && !board.final_newline && out.ends_with('\n') {
        out.pop();
    }
    out.push_str(&board.settings.replace("\r\n", "\n"));
    if board.eol == "\r\n" { out.replace('\n', "\r\n") } else { out }
}

pub fn ensure_ids_with(board: &mut Board, mut make: impl FnMut() -> String) -> usize {
    let mut taken: std::collections::HashSet<String> =
        board.columns.iter().flat_map(|c| c.cards.iter()).map(|c| c.id.clone()).collect();
    let mut added = 0;
    for column in &mut board.columns {
        for card in &mut column.cards {
            refresh_card(card);
            if card.id.is_empty() {
                let mut id = make();
                while taken.contains(&id) {
                    id = make();
                }
                taken.insert(id.clone());
                card.id = id;
                added += 1;
            }
        }
        if column.id.is_empty() {
            column.id = column.title.clone();
        }
    }
    added
}

pub fn new_id() -> String {
    const ALPHABET: &[u8] = b"abcdefghijklmnopqrstuvwxyz0123456789";
    let bytes = super::random_bytes::<6>();
    bytes.iter().map(|b| ALPHABET[*b as usize % ALPHABET.len()] as char).collect()
}

pub fn ensure_ids(board: &mut Board) -> usize {
    ensure_ids_with(board, new_id)
}

fn column_index(board: &Board, title: &str) -> Result<usize, String> {
    board.columns.iter().position(|c| c.title == title).ok_or_else(|| {
        let names: Vec<&str> = board.columns.iter().map(|c| c.title.as_str()).collect();
        format!("No column named \"{title}\". Columns: {}", names.join(", "))
    })
}

fn indent_continuation(text: &str) -> String {
    let mut lines = text.trim_end().split('\n').map(str::to_string);
    let mut out = vec![lines.next().unwrap_or_default().replace('\r', "")];
    for line in lines {
        let line = line.replace('\r', "");
        out.push(if line.is_empty() || line.starts_with(char::is_whitespace) { line } else { format!("    {line}") });
    }
    out.join("\n")
}

fn open_column(column: &mut Column) {
    if column.cards.is_empty() && column.head.is_empty() {
        column.head = vec![String::new()];
    }
    if column.cards.is_empty() && column.tail.is_empty() {
        column.tail = vec![String::new(), String::new()];
    }
}

pub fn add_card(board: &Board, column_title: &str, text: &str) -> Result<(Board, String), String> {
    let mut next = board.clone();
    let at = column_index(&next, column_title)?;
    ensure_ids(&mut next);
    let mut card = Card { text: indent_continuation(text), ..Card::default() };
    let taken: std::collections::HashSet<String> =
        next.columns.iter().flat_map(|c| c.cards.iter()).map(|c| c.id.clone()).collect();
    let mut id = new_id();
    while taken.contains(&id) {
        id = new_id();
    }
    card.id = id.clone();
    refresh_card(&mut card);
    let column = &mut next.columns[at];
    open_column(column);
    column.cards.push(card);
    Ok((next, id))
}

fn find(board: &Board, id: &str) -> Result<(usize, usize), String> {
    for (c, column) in board.columns.iter().enumerate() {
        if let Some(k) = column.cards.iter().position(|card| card.id == id) {
            return Ok((c, k));
        }
    }
    Err(format!("No card with id \"{id}\""))
}

pub fn move_card(board: &Board, id: &str, column_title: &str, index: usize) -> Result<Board, String> {
    let mut next = board.clone();
    let to = column_index(&next, column_title)?;
    let (c, k) = find(&next, id)?;
    let card = next.columns[c].cards.remove(k);
    open_column(&mut next.columns[to]);
    let cards = &mut next.columns[to].cards;
    cards.insert(index.min(cards.len()), card);
    Ok(next)
}

pub fn update_card(board: &Board, id: &str, patch: &CardPatch) -> Result<Board, String> {
    let mut next = board.clone();
    let (c, k) = find(&next, id)?;
    let card = &mut next.columns[c].cards[k];
    if let Some(text) = &patch.text {
        card.text = indent_continuation(text);
    }
    if let Some(done) = patch.done {
        card.done = done;
    }
    if let Some(chat) = &patch.chat {
        card.chat = chat.clone();
    }
    if let Some(by_agent) = patch.by_agent {
        card.by_agent = by_agent;
    }
    refresh_card(card);
    Ok(next)
}

#[cfg(test)]
mod tests {
    use super::*;

    const OBSIDIAN: &str = "---\n\nkanban-plugin: board\n\n---\n\n## Backlog\n\n- [ ] Shop UI #ui [[Shop UI]] ^k3f9a2\n    second line\n- [x] Pets ^aaaaaa\n\n\n## Doing\n\n**Complete**\n\n- [ ] Map\n\n\n\n%% kanban:settings\n```\n{\"kanban-plugin\":\"board\",\"list-collapse\":[false,false]}\n```\n%%\n";

    fn counter() -> impl FnMut() -> String {
        let mut n = 0;
        move || {
            n += 1;
            format!("id{n:04}")
        }
    }

    #[test]
    fn round_trip_is_byte_exact() {
        let board = parse(OBSIDIAN);
        assert_eq!(serialize(&board), OBSIDIAN);
        assert_eq!(board.columns.len(), 2);
        assert_eq!(board.columns[0].cards[0].tags, vec!["ui"]);
        assert_eq!(board.columns[0].cards[0].links, vec!["Shop UI"]);
        assert_eq!(board.columns[0].cards[0].text, "Shop UI #ui [[Shop UI]]\n    second line");
        assert!(board.columns[0].cards[1].done);
        assert!(board.settings.starts_with("%% kanban:settings"));
        let crlf = OBSIDIAN.replace('\n', "\r\n");
        assert_eq!(serialize(&parse(&crlf)), crlf);
    }

    #[test]
    fn missing_ids_are_generated() {
        let mut board = parse(OBSIDIAN);
        assert_eq!(board.columns[1].cards[0].id, "");
        assert_eq!(ensure_ids_with(&mut board, counter()), 1);
        assert_eq!(board.columns[1].cards[0].id, "id0001");
        assert!(serialize(&board).contains("- [ ] Map ^id0001\n"));
        let mut real = parse(OBSIDIAN);
        ensure_ids(&mut real);
        let id = &real.columns[1].cards[0].id;
        assert_eq!(id.len(), 6);
        assert!(id.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit()));
    }

    #[test]
    fn fluw_comment_round_trips() {
        let text = "## A\n\n- [ ] Shop UI #ui [[Shop UI]] <!--fluw chat=c-12 agent--> ^k3f9a2\n\n";
        let board = parse(text);
        let card = &board.columns[0].cards[0];
        assert_eq!(card.chat.as_deref(), Some("c-12"));
        assert!(card.by_agent);
        assert_eq!(card.id, "k3f9a2");
        assert_eq!(card.text, "Shop UI #ui [[Shop UI]]");
        assert_eq!(serialize(&board), text);
    }

    #[test]
    fn add_card_appends_and_reports_id() {
        let board = parse(OBSIDIAN);
        let (next, id) = add_card(&board, "Backlog", "New thing\nmore").unwrap();
        assert_eq!(next.columns[0].cards.last().unwrap().id, id);
        assert!(serialize(&next).contains("- [ ] New thing ^"));
        assert!(serialize(&next).contains("\n    more\n"));
        let err = add_card(&board, "Nope", "x").unwrap_err();
        assert_eq!(err, "No column named \"Nope\". Columns: Backlog, Doing");
        assert_eq!(serialize(&parse(&serialize(&next))), serialize(&next));
    }

    #[test]
    fn add_card_to_empty_column_stays_stable() {
        let board = parse("## Empty\n\n## B\n\n");
        let (next, _) = add_card(&board, "Empty", "x").unwrap();
        let text = serialize(&next);
        assert_eq!(serialize(&parse(&text)), text);
        assert_eq!(parse(&text).columns[0].cards.len(), 1);
    }

    #[test]
    fn move_card_between_columns() {
        let board = parse(OBSIDIAN);
        let next = move_card(&board, "k3f9a2", "Doing", 0).unwrap();
        assert_eq!(next.columns[0].cards.len(), 1);
        assert_eq!(next.columns[1].cards[0].id, "k3f9a2");
        let same = move_card(&board, "k3f9a2", "Backlog", 99).unwrap();
        assert_eq!(same.columns[0].cards[1].id, "k3f9a2");
        assert!(move_card(&board, "zzz", "Doing", 0).is_err());
        assert!(move_card(&board, "k3f9a2", "Nope", 0).unwrap_err().contains("Backlog, Doing"));
    }

    #[test]
    fn exact_edge_cases() {
        for text in ["## A\n\n- [ ] x", "## A\n\n- [ ] x  \n", "## A\n\n- [X] a ^abc12d  \n- [-] b\n- [ ] \n- [ ]\n"] {
            assert_eq!(serialize(&parse(text)), text);
        }
        let mut board = parse("## A\n\n- [-] b\n");
        board.columns[0].cards[0].done = false;
        assert!(serialize(&board).contains("- [ ] b"));
        board.columns[0].cards[0].done = true;
        assert!(serialize(&board).contains("- [-] b"));
    }

    #[test]
    fn move_into_empty_column_keeps_blank_before_heading() {
        let board = parse("## A\n\n- [ ] one ^aaaaaa\n\n\n## Empty\n\n## C\n\n");
        let next = move_card(&board, "aaaaaa", "Empty", 0).unwrap();
        let text = serialize(&next);
        assert!(text.contains("- [ ] one ^aaaaaa\n\n\n## C"));
        assert_eq!(serialize(&parse(&text)), text);
    }

    #[test]
    fn update_card_patches_fields() {
        let board = parse(OBSIDIAN);
        let patch = CardPatch { text: Some("Renamed #x".into()), done: Some(true), chat: Some(Some("c-1".into())), by_agent: Some(true) };
        let next = update_card(&board, "k3f9a2", &patch).unwrap();
        let card = &next.columns[0].cards[0];
        assert_eq!(card.tags, vec!["x"]);
        assert!(serialize(&next).contains("- [x] Renamed #x <!--fluw chat=c-1 agent--> ^k3f9a2\n"));
        assert!(update_card(&board, "nope", &patch).is_err());
    }
}
