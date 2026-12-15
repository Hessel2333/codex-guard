//! Only local rollout evidence. Never return chat text, tool output, or instruction bodies.
use super::{
    check_target,
    config::{self, err},
    context, storage, Selection, Target,
};
use crate::error::AppError;
use serde::Serialize;
use serde_json::Value;
use std::{
    collections::HashSet,
    fs::{self, File},
    io::{BufRead, BufReader, Read},
    path::{Path, PathBuf},
    time::UNIX_EPOCH,
};

const MAX_LINE: u64 = 8 * 1024 * 1024;
const MAX_LOG: u64 = 192 * 1024 * 1024;
const RECENT: usize = 15;

#[derive(Serialize, Debug)]
pub struct Candidate {
    id: String,
    project: String,
    modified: u64,
    open: bool,
}
#[derive(Serialize, Debug)]
pub struct Report {
    candidates: Vec<Candidate>,
    selected: Option<String>,
    source: &'static str,
    checked_at: u64,
    turn: Option<Turn>,
}
#[derive(Serialize, Debug, Default)]
struct Turn {
    timestamp: String,
    instruction: &'static str,
    effort: Option<String>,
    approval: Option<String>,
    sandbox: Option<String>,
}
struct Rollout {
    item: Candidate,
    path: PathBuf,
}

fn valid_id(s: &str) -> bool {
    s.len() == 36
        && s.bytes().enumerate().all(|(i, c)| {
            if matches!(i, 8 | 13 | 18 | 23) {
                c == b'-'
            } else {
                c.is_ascii_hexdigit()
            }
        })
}
fn file_id(path: &Path) -> Option<&str> {
    let stem = path
        .file_name()?
        .to_str()?
        .strip_prefix("rollout-")?
        .strip_suffix(".jsonl")?;
    let id = stem.get(stem.len().checked_sub(36)?..)?;
    (valid_id(id) && stem.strip_suffix(id)?.ends_with('-')).then_some(id)
}

fn io_error(_: std::io::Error) -> AppError {
    err(
        "SESSION_READ",
        "无法读取会话记录",
        "请确认目录可读，并在 Codex 中发送一条消息后重试。",
    )
}
fn invalid() -> AppError {
    err(
        "SESSION_INCOMPLETE",
        "会话记录不完整，无法核对",
        "记录可能仍在写入，或使用了其他格式。稍后请重新检测。",
    )
}
fn read_line(reader: &mut impl BufRead, buf: &mut Vec<u8>) -> Result<Option<Value>, AppError> {
    buf.clear();
    let n = reader
        .take(MAX_LINE + 1)
        .read_until(b'\n', buf)
        .map_err(io_error)?;
    if n == 0 {
        return Ok(None);
    }
    if n as u64 > MAX_LINE || !buf.ends_with(b"\n") {
        return Err(invalid());
    }
    serde_json::from_slice(buf).map(Some).map_err(|_| invalid())
}
fn reader(path: &Path) -> Result<BufReader<std::io::Take<File>>, AppError> {
    config::plain_path(path)?;
    if !fs::symlink_metadata(path).map_err(io_error)?.is_file() {
        return Err(invalid());
    }
    let file = File::open(path).map_err(io_error)?;
    let info = file.metadata().map_err(io_error)?;
    if !info.is_file() {
        return Err(invalid());
    }
    Ok(BufReader::new(file.take(info.len())))
}
fn header(value: &Value, id: &str) -> bool {
    value["type"] == "session_meta" && value["payload"]["id"] == id
}
fn candidate(path: PathBuf, open: bool) -> Option<Rollout> {
    let id = file_id(&path)?.to_owned();
    let meta = read_line(&mut reader(&path).ok()?, &mut vec![]).ok()??;
    if !header(&meta, &id) {
        return None;
    }
    let project = Path::new(meta["payload"]["cwd"].as_str().unwrap_or(""))
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .chars()
        .filter(|c| !c.is_control())
        .take(70)
        .collect();
    let modified = path
        .metadata()
        .ok()?
        .modified()
        .ok()?
        .duration_since(UNIX_EPOCH)
        .ok()?
        .as_millis() as u64;
    Some(Rollout {
        item: Candidate {
            id,
            project,
            modified,
            open,
        },
        path,
    })
}

// Codex stores rollouts below sessions/YYYY/MM/DD. Do not traverse other directories.
fn visit(dir: &Path, depth: usize, paths: &mut Vec<PathBuf>, budget: &mut usize) {
    if *budget == 0 || config::plain_path(dir).is_err() {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        if *budget == 0 {
            return;
        }
        *budget -= 1;
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        let path = entry.path();
        if depth == 3 && kind.is_file() && file_id(&path).is_some() {
            paths.push(path)
        } else if depth < 3
            && kind.is_dir()
            && entry.file_name().to_str().is_some_and(|name| {
                name.len() == if depth == 0 { 4 } else { 2 }
                    && name.bytes().all(|b| b.is_ascii_digit())
            })
        {
            visit(&path, depth + 1, paths, budget);
        }
    }
}
fn inventory(
    home: &Path,
    target: &Target,
    requested: Option<&str>,
    hint: Option<&str>,
) -> Vec<Rollout> {
    #[cfg(target_os = "macos")]
    let open: HashSet<_> =
        crate::proxy::macos::open_rollouts(&target.running_pids, Path::new(&target.cli_path), home)
            .into_iter()
            .collect();
    #[cfg(windows)]
    let open: HashSet<PathBuf> = {
        let _ = target;
        HashSet::new()
    };
    let mut paths = Vec::new();
    visit(&home.join("sessions"), 0, &mut paths, &mut 50000);
    paths.extend(open.iter().cloned());
    paths.sort();
    paths.dedup();
    paths.sort_by_cached_key(|p| {
        std::cmp::Reverse((
            open.contains(p),
            p.metadata().and_then(|m| m.modified()).ok(),
        ))
    });
    let mut result = vec![];
    for p in paths {
        let Some(id) = file_id(&p) else { continue };
        if result.len() >= RECENT && !open.contains(&p) && Some(id) != requested && Some(id) != hint
        {
            continue;
        }
        let active = open.contains(&p);
        if let Some(found) = candidate(p, active) {
            result.push(found)
        }
    }
    result
}

fn matches_instruction(msg: &Value, expected: &str) -> bool {
    msg["type"] == "message"
        && msg["role"] == "developer"
        && msg["content"].as_array().is_some_and(|items| {
            items
                .iter()
                .any(|item| item["type"] == "input_text" && item["text"].as_str() == Some(expected))
        })
}
fn token(v: &Value) -> Option<String> {
    v.as_str()
        .filter(|s| {
            !s.is_empty()
                && s.len() <= 48
                && s.bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b"-_".contains(&c))
        })
        .map(str::to_owned)
}

fn analyze(
    input: &mut impl BufRead,
    id: &str,
    instructions: Option<&str>,
) -> Result<Turn, AppError> {
    let mut buf = Vec::new();
    if !header(&read_line(input, &mut buf)?.ok_or_else(invalid)?, id) {
        return Err(invalid());
    }
    let mut turn = None;
    let mut seen = false;
    let mut matched = false;
    let mut this_turn = false;
    while let Some(record) = read_line(input, &mut buf)? {
        let payload = &record["payload"];
        match record["type"].as_str() {
            Some("session_meta") => return Err(invalid()),
            Some("compacted") => {
                // A historical match must not survive a context rewrite without evidence.
                matched = instructions.is_some_and(|s| {
                    payload["replacement_history"]
                        .as_array()
                        .is_some_and(|items| items.iter().any(|item| matches_instruction(item, s)))
                });
                seen |= matched;
                this_turn = false;
                turn = None;
            }
            Some("event_msg") if payload["type"] == "thread_rolled_back" => {
                turn = None;
                matched = false;
                this_turn = false;
            }
            Some("event_msg") if payload["type"] == "task_started" => {
                turn = None;
                this_turn = false;
            }
            Some("response_item") => {
                if let Some(s) = instructions {
                    if matches_instruction(payload, s) {
                        seen = true;
                        matched = true;
                        this_turn = true;
                    }
                }
            }
            Some("turn_context") => {
                let sandbox = token(&payload["sandbox_policy"]["type"])
                    .or_else(|| token(&payload["sandbox_mode"]));
                let instruction = if instructions.is_none() {
                    "unset"
                } else if let Some(explicit) = payload["developer_instructions"].as_str() {
                    matched = Some(explicit) == instructions;
                    seen |= matched;
                    if Some(explicit) == instructions {
                        "turn"
                    } else {
                        "different"
                    }
                } else if this_turn {
                    "message"
                } else if matched {
                    "context"
                } else if seen {
                    "historical"
                } else {
                    "unknown"
                };
                turn = Some(Turn {
                    timestamp: record["timestamp"]
                        .as_str()
                        .unwrap_or("")
                        .chars()
                        .take(40)
                        .collect(),
                    instruction,
                    effort: token(&payload["effort"])
                        .or_else(|| token(&payload["reasoning_effort"])),
                    approval: token(&payload["approval_policy"]),
                    sandbox,
                });
                this_turn = false;
            }
            _ => {}
        }
    }
    turn.ok_or_else(|| {
        err(
            "SESSION_NO_TURN",
            "尚未找到可核对的最新轮次",
            "请在选中的会话中发送消息后重新检测。",
        )
    })
}

pub fn inspect(
    selection: Selection,
    revision: &str,
    identity: &str,
    requested: Option<&str>,
) -> Result<Report, AppError> {
    if requested.is_some_and(|id| !valid_id(id)) {
        return Err(err(
            "SESSION_ID",
            "会话 ID 格式无效",
            "请复制完整的会话 ID。",
        ));
    }
    let (store, _) = context(&selection)?;
    let target = check_target(identity)?;
    let stale = || {
        err(
            "DESKTOP_STALE",
            "配置已变化，请刷新后再次检测",
            "未写入配置。",
        )
    };
    let bytes = store.current()?;
    if config::revision(bytes.as_deref()) != revision {
        return Err(stale());
    }
    let doc = config::parse(bytes.as_deref())?;
    let instructions = doc
        .get("developer_instructions")
        .and_then(|item| item.as_str())
        .filter(|s| !s.trim().is_empty());
    let hint = std::env::var("CODEX_THREAD_ID")
        .ok()
        .filter(|id| valid_id(id));
    let entries = inventory(&store.home, &target, requested, hint.as_deref());
    let mut active = entries.iter().filter(|e| e.item.open);
    let single = active.next().filter(|_| active.next().is_none());
    let (item, source) = if let Some(id) = requested {
        let mut found = entries.iter().filter(|e| e.item.id == id);
        let entry = found.next().ok_or_else(|| {
            err(
                "SESSION_NOT_FOUND",
                "此配置目录中找不到指定会话",
                "请核对会话 ID 和配置目录。",
            )
        })?;
        if found.next().is_some() {
            return Err(invalid());
        }
        (Some(entry), "selected")
    } else if let Some(env) = entries
        .iter()
        .find(|e| e.item.open && Some(&e.item.id) == hint.as_ref())
    {
        (Some(env), "environment")
    } else if let Some(entry) = single.filter(|_| hint.is_none()) {
        (Some(entry), "only_open")
    } else {
        (None, "choose")
    };
    let selected = item.map(|e| e.item.id.clone());
    let turn = if let Some(entry) = item {
        let mut file = reader(&entry.path)?;
        if file.get_ref().limit() > MAX_LOG {
            return Err(err(
                "SESSION_SIZE",
                "会话记录超过 192 MiB",
                "请在较短的新会话中检测。",
            ));
        }
        Some(analyze(&mut file, &entry.item.id, instructions)?)
    } else {
        None
    };
    if config::revision(store.current()?.as_deref()) != revision {
        return Err(stale());
    }
    check_target(identity)?;
    Ok(Report {
        candidates: entries.into_iter().map(|e| e.item).collect(),
        selected,
        source,
        checked_at: storage::now(),
        turn,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    const ID: &str = "01a12345-aaaa-7777-8888-ffffffffffff";

    fn sample(events: Vec<Value>) -> Result<Turn, AppError> {
        let mut lines = vec![json!({"type":"session_meta","payload":{"id":ID}})];
        lines.extend(events);
        let text = lines.iter().map(|v| format!("{v}\n")).collect::<String>();
        analyze(&mut text.as_bytes(), ID, Some("test note"))
    }
    fn turn(effort: &str) -> Value {
        json!({"type":"turn_context","timestamp":"2026-12-14T01:02:03Z","payload":{"approval_policy":"on-request","sandbox_policy":{"type":"workspace-write"},"effort":effort}})
    }
    fn message(role: &str, text: &str) -> Value {
        json!({"type":"response_item","payload":{"type":"message","role":role,"content":[{"type":"input_text","text":text}]}})
    }
    #[test]
    fn uses_latest_turn_and_only_exact_developer_input() {
        for msg in [
            message("user", "test note"),
            message("assistant", "test note"),
            message("developer", "test note plus a suffix"),
        ] {
            assert_eq!(
                sample(vec![msg, turn("medium")]).unwrap().instruction,
                "unknown"
            );
        }
        let row = sample(vec![
            message("developer", "test note"),
            turn("low"),
            turn("xhigh"),
        ])
        .unwrap();
        assert_eq!(row.instruction, "context");
        assert_eq!(row.effort.as_deref(), Some("xhigh"));
        assert_eq!(row.sandbox.as_deref(), Some("workspace-write"));
        assert!(!serde_json::to_string(&row).unwrap().contains("test note"));
    }
    #[test]
    fn rewrites_and_an_incomplete_turn_invalidate_evidence() {
        let note = message("developer", "test note");
        let removed = json!({"type":"compacted","payload":{"replacement_history":[]}});
        let kept = json!({"type":"compacted","payload":{"replacement_history":[note["payload"]]}});
        let roll = json!({"type":"event_msg","payload":{"type":"thread_rolled_back"}});
        for reset in [removed, roll] {
            assert_eq!(
                sample(vec![note.clone(), turn("low"), reset, turn("high")])
                    .unwrap()
                    .instruction,
                "historical"
            )
        }
        assert_eq!(
            sample(vec![note.clone(), kept, turn("high")])
                .unwrap()
                .instruction,
            "context"
        );
        let mut overridden = turn("medium");
        overridden["payload"]["developer_instructions"] = json!("other");
        assert_eq!(
            sample(vec![note.clone(), overridden]).unwrap().instruction,
            "different"
        );
        assert!(sample(vec![
            note,
            turn("low"),
            json!({"type":"event_msg","payload":{"type":"task_started"}})
        ])
        .is_err());
    }
    #[test]
    fn checks_header_and_never_accepts_paths_or_partial_lines() {
        assert!(!valid_id("../../test.jsonl"));
        assert!(!valid_id("00000000-0000-0000-0000-00000000000/"));
        let folder = super::super::temp_dir("guard-session-test").unwrap();
        let file = folder.path().join(format!("rollout-test-{ID}.jsonl"));
        let line = json!({"type":"session_meta","payload":{"id":ID,"cwd":"/work/demo"}});
        fs::write(&file, format!("{line}")).unwrap();
        assert!(candidate(file.clone(), true).is_none());
        fs::write(&file, format!("{line}\n")).unwrap();
        assert_eq!(candidate(file.clone(), false).unwrap().item.project, "demo");
        #[cfg(unix)]
        {
            let link = folder.path().join(format!("rollout-linked-{ID}.jsonl"));
            std::os::unix::fs::symlink(&file, &link).unwrap();
            assert!(candidate(link, true).is_none());
        }
        fs::write(
            &file,
            format!("{}\n", line.to_string().replace(ID, "other")),
        )
        .unwrap();
        assert!(candidate(file, true).is_none());
    }

    #[cfg(target_os = "macos")]
    #[test]
    #[ignore = "Read-only check for an open Mac thread or a temporary local probe."]
    fn check_selected_open_thread() {
        let Ok(thread) = std::env::var("GUARD_SESSION_CHECK") else {
            eprintln!("No session selected. Set GUARD_SESSION_CHECK to run this optional check.");
            return;
        };
        let selection = Selection {
            home: std::env::var("GUARD_SESSION_HOME").ok(),
        };
        let state = super::super::status(selection.clone()).unwrap();
        let revision = state.revision.unwrap();
        let identity = state.target.unwrap().identity;
        let report = inspect(selection.clone(), &revision, &identity, Some(&thread)).unwrap();
        assert_eq!(report.selected.as_deref(), Some(thread.as_str()));
        let turn = report.turn.unwrap();
        let open = report.candidates.iter().filter(|c| c.open).count();
        println!(
            "open records: {open}, selected open: {}, settings only: {turn:?}",
            report.candidates.iter().any(|c| c.open && c.id == thread)
        );
        if std::env::var_os("GUARD_SESSION_HOME").is_none() {
            assert!(report.candidates.iter().any(|c| c.open && c.id == thread));
            if std::env::var("CODEX_THREAD_ID").as_deref() == Ok(thread.as_str()) {
                let auto = inspect(selection, &revision, &identity, None).unwrap();
                assert_eq!(auto.selected.as_deref(), Some(thread.as_str()));
                assert_eq!(auto.source, "environment");
            }
        } else {
            assert_eq!(turn.instruction, "message");
        }
    }
}
