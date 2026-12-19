use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::Path;
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use tauri::State;

use crate::store::DataDir;

const DAY_MS: i64 = 86_400_000;
const KEEP_DAYS: i64 = 30;
const SHOWN_DAYS: i64 = 7;

static PRUNED_ON: Mutex<i64> = Mutex::new(i64::MIN);

#[derive(Serialize, Deserialize, Debug, PartialEq)]
pub struct UsageDay {
    pub day: String,
    pub usd: f64,
}

fn civil(days: i64) -> String {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}")
}

fn lines(path: &Path) -> Vec<(i64, f64)> {
    let text = fs::read_to_string(path).unwrap_or_default();
    text.lines()
        .filter_map(|l| serde_json::from_str::<Value>(l).ok())
        .filter_map(|v| Some((v.get("at")?.as_i64()?, v.get("usd")?.as_f64()?)))
        .collect()
}

pub fn add(path: &Path, usd: f64, at_ms: i64) {
    if usd <= 0.0 {
        return;
    }
    let mut pruned = PRUNED_ON.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let today = at_ms.div_euclid(DAY_MS);
    if *pruned != today {
        *pruned = today;
        let keep: String = lines(path)
            .into_iter()
            .filter(|(at, _)| at_ms - at <= KEEP_DAYS * DAY_MS)
            .map(|(at, usd)| format!("{{\"at\":{at},\"usd\":{usd}}}\n"))
            .collect();
        let _ = fs::write(path, keep);
    }
    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(file, "{{\"at\":{at_ms},\"usd\":{usd}}}");
    }
}

pub fn days(path: &Path, now_ms: i64, offset_min: i64) -> Vec<UsageDay> {
    let local = |ms: i64| (ms - offset_min * 60_000).div_euclid(DAY_MS);
    let today = local(now_ms);
    let mut out: Vec<UsageDay> = (today - SHOWN_DAYS + 1..=today).map(|d| UsageDay { day: civil(d), usd: 0.0 }).collect();
    for (at, usd) in lines(path) {
        let back = today - local(at);
        if (0..SHOWN_DAYS).contains(&back) {
            out[(SHOWN_DAYS - 1 - back) as usize].usd += usd;
        }
    }
    out
}

#[tauri::command]
pub fn cost_days(data: State<'_, DataDir>, offset_min: i64) -> Vec<UsageDay> {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0);
    days(&data.path("costs.jsonl"), now, offset_min)
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOON: i64 = 1_766_000_000_000;

    #[test]
    fn sums_per_local_day_and_empty_days_are_zero() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("costs.jsonl");
        add(&path, 1.5, NOON);
        add(&path, 0.25, NOON + 1000);
        add(&path, 2.0, NOON - 2 * DAY_MS);
        let out = days(&path, NOON, 0);
        assert_eq!(out.len(), 7);
        assert_eq!(out[6].usd, 1.75);
        assert_eq!(out[4].usd, 2.0);
        assert_eq!(out[5].usd, 0.0);
        assert_eq!(out[0].usd, 0.0);
        assert_eq!(out[6].day, "2025-12-17");
    }

    #[test]
    fn local_offset_moves_the_day_boundary() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("costs.jsonl");
        let midnight_utc = NOON.div_euclid(DAY_MS) * DAY_MS + 60_000;
        add(&path, 1.0, midnight_utc);
        let utc = days(&path, midnight_utc, 0);
        let west = days(&path, midnight_utc, 180);
        assert_eq!(utc[6].usd, 1.0);
        assert_eq!(west[6].usd, 1.0);
        assert_ne!(utc[6].day, west[6].day);
    }

    #[test]
    fn old_lines_are_pruned_on_write() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("costs.jsonl");
        fs::write(&path, format!("{{\"at\":{},\"usd\":9}}\n", NOON - 40 * DAY_MS)).unwrap();
        *PRUNED_ON.lock().unwrap() = i64::MIN;
        add(&path, 1.0, NOON);
        let kept = lines(&path);
        assert_eq!(kept.len(), 1);
        assert_eq!(kept[0].1, 1.0);
    }
}
