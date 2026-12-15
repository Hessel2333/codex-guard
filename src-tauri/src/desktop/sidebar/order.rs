//! Work on the two desktop order lists only. Never rebuild either list from
//! the project catalog: pinned, custom, remote and unknown slots must survive.
use super::{failure, Result};
use crate::desktop::config;
use rusqlite::{params, Connection, OpenFlags, TransactionBehavior};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use std::{
    cmp::Reverse,
    collections::{BTreeMap, HashMap, HashSet},
    path::Path,
    time::Duration,
};

const PREFIX: &str = "codex:project:";
const GLOBAL: &str = "project-order";
const SIDEBAR: &str = "unified-sidebar-project-order-v1";
const SETTINGS: &str = ".codex-global-state.sqlite";
type Strings = Vec<String>;
type Values = BTreeMap<String, (String, String)>;

fn incompatible() -> crate::error::AppError {
    failure(
        "无法确认侧边栏格式",
        "请先在 Codex 中打开项目列表。若问题持续，请检查 Codex 版本或账户。",
    )
}

fn open(home: &Path, file: &str, write: bool) -> Result<Connection> {
    let path = home.join(file);
    config::plain_path(&path)?;
    let mode = if write {
        OpenFlags::SQLITE_OPEN_READ_WRITE
    } else {
        OpenFlags::SQLITE_OPEN_READ_ONLY
    };
    let db = Connection::open_with_flags(
        &path,
        mode | OpenFlags::SQLITE_OPEN_NO_MUTEX | OpenFlags::SQLITE_OPEN_NOFOLLOW,
    )
    .map_err(|e| failure("无法打开 Codex 的本地数据", e))?;
    db.busy_timeout(Duration::from_millis(400))
        .map_err(db_error)?;
    db.execute_batch("PRAGMA trusted_schema=OFF;")
        .map_err(db_error)?;
    Ok(db)
}
fn db_error(e: rusqlite::Error) -> crate::error::AppError {
    failure("暂时无法同步项目顺序", e)
}

// Read only known keys. An ambiguous account or a new schema must not
// accidentally mix another owner's section membership into this order.
fn snapshot(db: &Connection) -> Result<Values> {
    let mut stmt = db.prepare(
        "SELECT scope, key, value FROM settings WHERE
         (scope='global' AND key IN ('local-projects','project-order','pinned-project-ids',
          'thread-project-assignments','projectless-thread-ids','app-server-project-id-by-legacy-project-id-by-host'))
         OR (scope LIKE 'electron-owner-atoms:%' AND key IN
            ('unified-sidebar-project-order-v1','sidebar-custom-sections-v3','flat-project-sidebar-preferences-v1',
             'unified-sidebar-pinned-order-v1'))"
    ).map_err(db_error)?;
    let rows = stmt
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
            ))
        })
        .map_err(db_error)?;
    let mut values = Values::new();
    let mut owners = HashSet::new();
    for row in rows {
        let (scope, key, value) = row.map_err(db_error)?;
        if scope != "global" {
            owners.insert(scope.clone());
        }
        if values.insert(key, (scope, value)).is_some() {
            return Err(incompatible());
        }
    }
    if owners.len() != 1 {
        return Err(incompatible());
    }
    Ok(values)
}
fn get<T: DeserializeOwned>(data: &Values, key: &str) -> Result<T> {
    let (_, raw) = data.get(key).ok_or_else(incompatible)?;
    serde_json::from_str(raw).map_err(|_| incompatible())
}
fn optional<T: DeserializeOwned + Default>(data: &Values, key: &str) -> Result<T> {
    if data.contains_key(key) {
        get(data, key)
    } else {
        Ok(T::default())
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Project {
    id: String,
    name: String,
    root_paths: Strings,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Assignment {
    project_kind: String,
    project_id: String,
}
#[derive(Deserialize)]
struct Sections {
    sections: Vec<Section>,
}
#[derive(Deserialize)]
struct Section {
    #[serde(rename = "itemKeys")]
    items: Strings,
}

fn activity(
    home: &Path,
    values: &Values,
    projects: &BTreeMap<String, Project>,
) -> Result<HashMap<String, i64>> {
    let assigned: HashMap<String, Assignment> = optional(values, "thread-project-assignments")?;
    let excluded: HashSet<String> = optional(values, "projectless-thread-ids")?;
    let mappings: HashMap<String, HashMap<String, String>> =
        optional(values, "app-server-project-id-by-legacy-project-id-by-host")?;
    let aliases: HashMap<&str, &str> = mappings
        .get(&format!("local:{}", home.display()))
        .into_iter()
        .flatten()
        .filter(|(id, _)| projects.contains_key(*id))
        .map(|(id, alias)| (alias.as_str(), id.as_str()))
        .collect();
    let mut roots = HashMap::new();
    for p in projects.values() {
        for root in &p.root_paths {
            let key = Path::new(root);
            if !key.is_absolute() {
                return Err(incompatible());
            }
            roots
                .entry(key)
                .and_modify(|existing: &mut Option<&str>| {
                    if *existing != Some(&p.id) {
                        *existing = None;
                    }
                })
                .or_insert(Some(&p.id));
        }
    }
    // Deliberately omit messages, titles, previews, tool calls and file content.
    let db = open(home, "state_5.sqlite", false)?;
    let mut stmt = db.prepare(
        "SELECT id,project_id,cwd,coalesce(nullif(recency_at_ms,0),updated_at_ms,updated_at*1000)
        FROM threads WHERE archived=0 AND source IN ('vscode','cli','appServer')
        AND (thread_source IS NULL OR thread_source='user') AND agent_nickname IS NULL
        AND attached_thread_parent_id IS NULL",
    ).map_err(db_error)?;
    let rows = stmt
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, Option<String>>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, i64>(3)?,
            ))
        })
        .map_err(db_error)?;
    let mut result = HashMap::new();
    for row in rows {
        let (tid, server_id, cwd, ts) = row.map_err(db_error)?;
        if excluded.contains(&tid) {
            continue;
        }
        let candidate = if let Some(a) = assigned.get(&tid) {
            (a.project_kind == "local").then_some(a.project_id.as_str())
        } else if let Some(id) = server_id.as_deref() {
            Some(id)
        } else {
            Path::new(&cwd)
                .ancestors()
                .find_map(|p| roots.get(p))
                .copied()
                .flatten()
        };
        if let Some(id) = candidate {
            let id = aliases.get(id).copied().unwrap_or(id);
            if projects.contains_key(id) && ts > 0 {
                let last = result.entry(id.to_string()).or_insert(0);
                *last = (*last).max(ts);
            }
        }
    }
    Ok(result)
}

#[derive(Serialize, Debug)]
pub struct Item {
    pub name: String,
    pub activity: Option<i64>,
}

pub(super) struct Plan {
    values: Values,
    pub owner: String,
    pub before: Strings,
    pub items: Vec<Item>,
    pub pinned: usize,
    pub manual: bool,
    changes: Vec<(&'static str, String)>,
}

fn check_unique(order: &[String]) -> Result<()> {
    if order.iter().any(|s| s.is_empty())
        || order.iter().collect::<HashSet<_>>().len() != order.len()
    {
        return Err(incompatible());
    }
    Ok(())
}

// Only the slots of eligible IDs can move. Include new IDs even if the
// desktop has not yet added them to one of the two persisted order lists.
fn reorder(order: &[String], prefix: &str, wanted: &[String]) -> Strings {
    let slots: HashSet<_> = wanted.iter().map(|s| s.as_str()).collect();
    let mut ids = wanted.iter().map(|id| format!("{prefix}{id}"));
    let mut out: Strings = order
        .iter()
        .map(|key| {
            if key
                .strip_prefix(prefix)
                .is_some_and(|id| slots.contains(id))
            {
                ids.next().unwrap_or_else(|| key.clone())
            } else {
                key.clone()
            }
        })
        .collect();
    out.extend(ids);
    out
}

impl Plan {
    pub fn read(home: &Path, restore: Option<&[String]>) -> Result<Self> {
        let values = snapshot(&open(home, SETTINGS, false)?)?;
        let owner = config::digest(values.get(SIDEBAR).ok_or_else(incompatible)?.0.as_bytes());
        let projects: BTreeMap<String, Project> = get(&values, "local-projects")?;
        if projects.iter().any(|(k, v)| k != &v.id || k.is_empty()) {
            return Err(incompatible());
        }
        let global: Strings = get(&values, GLOBAL)?;
        let sidebar: Strings = get(&values, SIDEBAR)?;
        check_unique(&global)?;
        check_unique(&sidebar)?;
        let prefs: serde_json::Value = get(&values, "flat-project-sidebar-preferences-v1")?;
        let manual = match prefs["projectSortMode"].as_str() {
            Some("updated_at") => false,
            Some("manual") => true,
            _ => return Err(incompatible()),
        };
        let mut blocked: HashSet<String> = optional(&values, "pinned-project-ids")?;
        if !values.contains_key("pinned-project-ids")
            && optional::<Strings>(&values, "unified-sidebar-pinned-order-v1")?
                .iter()
                .any(|k| k.starts_with(PREFIX))
        {
            return Err(incompatible());
        }
        let pinned = blocked.iter().filter(|k| projects.contains_key(*k)).count();
        let custom: HashMap<String, Sections> = optional(&values, "sidebar-custom-sections-v3")?;
        for item in custom
            .into_values()
            .flat_map(|s| s.sections)
            .flat_map(|s| s.items)
        {
            if let Some(id) = item.strip_prefix(PREFIX) {
                blocked.insert(id.to_owned());
            }
        }
        let mut seen = HashSet::new();
        let before: Strings = sidebar
            .iter()
            .filter_map(|k| k.strip_prefix(PREFIX))
            .chain(global.iter().map(String::as_str))
            .chain(projects.keys().map(String::as_str))
            .filter(|id| projects.contains_key(*id) && !blocked.contains(*id) && seen.insert(*id))
            .map(str::to_owned)
            .collect();
        let times = activity(home, &values, &projects)?;
        let mut wanted = before.clone();
        if let Some(original) = restore {
            check_unique(original)?;
            // Don't reposition new arrivals or resurrect removed projects on undo.
            wanted = original
                .iter()
                .filter(|k| seen.contains(k.as_str()))
                .cloned()
                .collect();
        } else {
            wanted.sort_by_key(|id| Reverse(times.get(id).copied()));
        }
        let mut changes = Vec::new();
        for (key, order, prefix) in [(GLOBAL, &global, ""), (SIDEBAR, &sidebar, PREFIX)] {
            let next = reorder(order, prefix, &wanted);
            if &next != order {
                changes.push((
                    key,
                    serde_json::to_string(&next).map_err(|_| incompatible())?,
                ));
            }
        }
        let items = wanted
            .iter()
            .map(|id| Item {
                name: projects[id].name.clone(),
                activity: times.get(id).copied(),
            })
            .collect();
        Ok(Self {
            values,
            owner,
            before,
            items,
            pinned,
            manual,
            changes,
        })
    }
    pub fn changed(&self) -> bool {
        !self.changes.is_empty()
    }
    pub fn apply(&self, home: &Path) -> Result<()> {
        if !self.changed() {
            return Ok(());
        }
        let mut db = open(home, SETTINGS, true)?;
        let tx = db
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(db_error)?;
        if snapshot(&tx)? != self.values {
            return Err(failure("侧边栏刚刚发生变化", "本次未写入，稍后再试。"));
        }
        for (key, new) in &self.changes {
            let (scope, old) = &self.values[*key];
            let n = tx
                .execute(
                    "UPDATE settings SET value=?1 WHERE scope=?2 AND key=?3 AND value=?4",
                    params![new, scope, key, old],
                )
                .map_err(db_error)?;
            if n != 1 {
                return Err(incompatible());
            }
        }
        tx.commit().map_err(db_error)
    }
}
