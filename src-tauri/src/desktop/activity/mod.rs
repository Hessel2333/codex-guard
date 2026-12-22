//! On-demand Mac process diagnostics. Only a fresh native inventory can
//! select a signal target. The frontend never supplies a PID or executable.
mod macos;
#[cfg(test)]
mod tests;

use super::{config, home, storage, Selection};
use crate::{error::AppError, proxy};
use rusqlite::{Connection, OpenFlags};
use serde::Serialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

type Result<T> = std::result::Result<T, AppError>;
type Table = BTreeMap<i32, Identity>;

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
struct Identity {
    pid: i32,
    parent: i32,
    start: (u64, u64),
    path: PathBuf,
}
impl Identity {
    fn name(&self) -> &str {
        self.path.file_name().and_then(|s| s.to_str()).unwrap_or("")
    }
    fn runtime(&self) -> bool {
        let name = self.name();
        matches!(
            name,
            "node"
                | "node_repl"
                | "bun"
                | "deno"
                | "python"
                | "Python"
                | "python3"
                | "ruby"
                | "php"
                | "esbuild"
        ) || name
            .strip_prefix("python3.")
            .is_some_and(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()))
    }
}

#[repr(C)]
#[derive(Default, Copy, Clone)]
struct Usage {
    cpu_ns: u64,
    footprint: u64,
    wakeups: u64,
    energy_nj: u64,
}
#[derive(Serialize, Debug)]
struct Rates {
    cpu: f64,
    wakeups: f64,
    power_mw: Option<f64>,
}

fn rates(before: Usage, after: Usage, secs: f64) -> Option<Rates> {
    if !(0.5..=5.0).contains(&secs) {
        return None;
    }
    Some(Rates {
        cpu: after.cpu_ns.checked_sub(before.cpu_ns)? as f64 / secs / 1e7,
        wakeups: after.wakeups.checked_sub(before.wakeups)? as f64 / secs,
        power_mw: after
            .energy_nj
            .checked_sub(before.energy_nj)
            .filter(|_| after.energy_nj > 0)
            .map(|n| n as f64 / secs / 1e6),
    })
}

#[derive(Debug, Serialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
enum Origin {
    Desktop,
    Cli,
    Project,
}

#[derive(Serialize)]
struct Process {
    pid: i32,
    parent: i32,
    name: String,
    origin: Origin,
    directory: Option<String>,
    seconds: u64,
    ports: BTreeSet<u16>,
    memory: Option<u64>,
    rates: Option<Rates>,
    revision: Option<String>,
    has_children: bool,
}
#[derive(Serialize)]
struct SleepBlock {
    pid: i32,
    name: String,
    system: bool,
    display: bool,
}
#[derive(Serialize)]
pub struct Report {
    checked_at: u64,
    processes: Vec<Process>,
    sleep: Option<Vec<SleepBlock>>,
    projects_available: bool,
}

// A directory match is a hint only. Never attribute a detached runtime
// to Codex based on its name, working directory or an old PID alone.
fn projects(selection: &Selection) -> Option<BTreeSet<PathBuf>> {
    let file = home(selection).ok()?.0.join("state_5.sqlite");
    config::plain_path(&file).ok()?;
    let db = Connection::open_with_flags(
        file,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NOFOLLOW,
    )
    .ok()?;
    db.busy_timeout(Duration::from_millis(250)).ok()?;
    db.execute_batch("PRAGMA trusted_schema=OFF;").ok()?;
    let mut q = db
        .prepare(
            "SELECT DISTINCT cwd FROM threads WHERE cwd IS NOT NULL AND archived=0 LIMIT 10000",
        )
        .ok()?;
    let user = proxy::macos::user_home().ok()?;
    let paths = q
        .query_map([], |r| r.get::<_, String>(0))
        .ok()?
        .filter_map(|r| r.ok().map(PathBuf::from))
        .filter(|p| p.is_absolute() && p.parent().is_some() && p != &user)
        .collect();
    Some(paths)
}

fn lineage<'a>(
    table: &'a Table,
    item: &'a Identity,
    desktops: &BTreeSet<i32>,
    directory: Option<&Path>,
    projects: &BTreeSet<PathBuf>,
) -> Option<(Origin, Vec<&'a Identity>)> {
    let mut chain = vec![];
    let mut current = item;
    let mut cli = false;
    for _ in 0..64 {
        chain.push(current);
        if desktops.contains(&current.pid) {
            return Some((Origin::Desktop, chain));
        }
        cli |= matches!(current.name(), "codex" | "codex-cli");
        if current.parent == 1 || !table.contains_key(&current.parent) {
            if cli {
                return Some((Origin::Cli, chain));
            }
            if current.parent == 1
                && chain.iter().all(|v| v.runtime())
                && directory.is_some_and(|d| projects.contains(d))
            {
                return Some((Origin::Project, chain));
            }
            return None;
        }
        let parent = table.get(&current.parent)?;
        if parent.start > current.start || chain.contains(&parent) {
            return None;
        }
        current = parent;
    }
    None
}

fn label(item: &Identity, launchers: &BTreeSet<i32>) -> String {
    let name = item.name();
    let text = match name {
        "node" if launchers.contains(&item.parent) => "XcodeBuildMCP",
        "node" if launchers.contains(&item.pid) => "npm · XcodeBuildMCP",
        "node" if item.path.ends_with("cua_node/bin/node") => "Node · 电脑操控",
        "node"
            if item
                .path
                .components()
                .any(|c| c.as_os_str() == "artifact-sessions") =>
        {
            "Node · 文档工具"
        }
        "node" => "Node.js",
        "node_repl" => "Node REPL",
        "SkyComputerUseService" => "电脑操控服务",
        "SkyComputerUseClient" => "电脑操控客户端",
        "codex" | "codex-cli" => "Codex CLI",
        n if n.contains("Renderer") => "Codex · 页面渲染",
        n if n.starts_with("Codex (") => "Codex · 辅助进程",
        n => n,
    };
    text.to_owned()
}

fn revision(
    chain: &[&Identity],
    origin: Origin,
    dir: Option<&Path>,
    ports: &BTreeSet<u16>,
    has_children: bool,
) -> Option<String> {
    let target = chain.first()?;
    if has_children
        || !target.runtime()
        || target.pid <= 1
        || target.pid == std::process::id() as i32
        || (origin == Origin::Project && ports.is_empty())
    {
        return None;
    }
    let bytes = serde_json::to_vec(&(chain, origin, dir?, ports)).ok()?;
    Some(config::digest(&bytes))
}

struct Entry {
    id: Identity,
    directory: Option<PathBuf>,
    row: Process,
}
fn inventory(selection: &Selection) -> Result<(Vec<Entry>, bool)> {
    let table = macos::processes()?;
    let desktops = table
        .values()
        .filter(|p| {
            matches!(p.name(), "ChatGPT" | "Codex")
                && proxy::macos::desktop_version(&p.path).is_some()
        })
        .map(|p| p.pid)
        .collect();
    let known = projects(selection);
    let available = known.is_some();
    let known = known.unwrap_or_default();
    let mut candidates = vec![];
    for item in table.values() {
        let directory = item.runtime().then(|| macos::cwd(item.pid)).flatten();
        if let Some((origin, chain)) =
            lineage(&table, item, &desktops, directory.as_deref(), &known)
        {
            candidates.push((item, directory, origin, chain));
        }
    }
    let ids = candidates
        .iter()
        .map(|(p, _, _, _)| p.pid.to_string())
        .collect::<Vec<_>>()
        .join(",");
    let mut ports = macos::listeners(&ids);
    let node_ids = candidates
        .iter()
        .filter(|(p, _, _, _)| p.name() == "node")
        .map(|(p, _, _, _)| p.pid.to_string())
        .collect::<Vec<_>>()
        .join(",");
    let launchers = macos::xcode_launchers(&node_ids);
    let now = storage::now() / 1000;
    let mut entries = vec![];
    for (item, dir, origin, chain) in candidates {
        let ports = ports.remove(&item.pid).unwrap_or_default();
        let has_children = item.runtime() && !macos::leaf(item.pid);
        let revision = revision(&chain, origin, dir.as_deref(), &ports, has_children);
        let row = Process {
            pid: item.pid,
            parent: item.parent,
            origin,
            name: label(item, &launchers),
            directory: dir
                .as_deref()
                .and_then(Path::file_name)
                .map(|d| d.to_string_lossy().into_owned()),
            seconds: now.saturating_sub(item.start.0),
            ports,
            memory: None,
            rates: None,
            revision,
            has_children,
        };
        entries.push(Entry {
            id: (*item).clone(),
            directory: dir,
            row,
        });
    }
    Ok((entries, available))
}

pub fn inspect(selection: &Selection) -> Result<Report> {
    let (entries, projects_available) = inventory(selection)?;
    let sleep = macos::sleep_blocks();
    let start = Instant::now();
    let sampled: Vec<_> = entries
        .into_iter()
        .map(|e| {
            let first = macos::read(e.id.pid);
            (e, first)
        })
        .collect();
    if !sampled.is_empty() {
        std::thread::sleep(Duration::from_secs(1))
    }
    let mut processes = vec![];
    for (mut entry, before) in sampled {
        let after = macos::read(entry.id.pid);
        if macos::identity(entry.id.pid).as_ref() != Some(&entry.id) {
            continue;
        }
        entry.row.memory = after.map(|r| r.footprint);
        entry.row.rates = before
            .zip(after)
            .and_then(|(a, b)| rates(a, b, start.elapsed().as_secs_f64()));
        processes.push(entry.row);
    }
    Ok(Report {
        processes,
        projects_available,
        sleep,
        checked_at: storage::now(),
    })
}

fn stale() -> AppError {
    AppError::new(
        "ACTIVITY_STALE",
        "进程或监听端口已变化，请刷新后重新确认",
        "",
    )
}

pub fn stop(selection: &Selection, revision: &str, confirmed: bool) -> Result<()> {
    if !confirmed {
        return Err(AppError::new(
            "CONFIRMATION_REQUIRED",
            "请先确认结束进程",
            "",
        ));
    }
    if revision.len() != 64 {
        return Err(stale());
    }
    let _lock = proxy::lock("proxy-operation.lock")?;
    let (entries, _) = inventory(selection)?;
    let entry = entries
        .into_iter()
        .find(|e| e.row.revision.as_deref() == Some(revision))
        .ok_or_else(stale)?;
    if entry.directory.is_none() || macos::cwd(entry.id.pid) != entry.directory {
        return Err(stale());
    }
    macos::terminate(&entry.id)
}
