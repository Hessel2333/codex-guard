//! Native timer for the local desktop sidebar. No remote calls or model turns.
mod order;
#[cfg(test)]
mod tests;

use super::{config, home, normalize_home, storage, Selection};
use crate::{error::AppError, proxy};
use order::{Item, Plan};
use serde::{Deserialize, Serialize};
use std::{
    path::{Path, PathBuf},
    time::Duration,
};

type Result<T> = std::result::Result<T, AppError>;
const FILE: &str = "sidebar-sort.json";
const INTERVAL: u64 = 30;
fn failure(message: &str, detail: impl std::fmt::Display) -> AppError {
    config::err("SIDEBAR_SORT", message, detail)
}

#[derive(Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct Preferences {
    enabled: bool,
    home: PathBuf,
    owner: String,
    original: Vec<String>,
    last_change: Option<u64>,
}
impl Preferences {
    fn load(path: &Path) -> Result<Self> {
        match config::read(path)? {
            None => Ok(Self::default()),
            Some(bytes) => {
                serde_json::from_slice(&bytes).map_err(|e| failure("无法读取项目排序设置", e))
            }
        }
    }
    fn save(&self, path: &Path) -> Result<()> {
        let bytes = serde_json::to_vec(self).map_err(|e| failure("无法保存项目排序设置", e))?;
        storage::atomic_write(path, &bytes)
    }
}

#[derive(Clone, Copy, Deserialize, Debug, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    Inspect,
    Enable,
    Disable,
    Sort,
    Restore,
    #[serde(skip)]
    Tick,
}

#[derive(Serialize, Debug)]
pub struct Status {
    enabled: bool,
    home: PathBuf,
    interval: u64,
    can_restore: bool,
    manual: bool,
    pending: bool,
    last_change: Option<u64>,
    items: Vec<Item>,
    pinned: usize,
    error: Option<AppError>,
}

fn process(path: &Path, selection: Selection, action: Action) -> Result<Status> {
    let mut prefs = Preferences::load(path)?;
    let bound = prefs.enabled || (!prefs.home.as_os_str().is_empty() && selection.home.is_none());
    let dir = if bound {
        prefs.home.clone()
    } else {
        home(&selection)?.0
    };
    let mut status = Status {
        enabled: prefs.enabled,
        home: dir.clone(),
        interval: INTERVAL,
        can_restore: false,
        manual: false,
        pending: false,
        last_change: None,
        items: vec![],
        pinned: 0,
        error: None,
    };
    // Turning off must work even if Codex moved, changed accounts or upgraded.
    if action == Action::Disable {
        prefs.enabled = false;
        prefs.save(path)?;
        status.enabled = false;
    }
    let result = (|| -> Result<()> {
        if action == Action::Tick && !prefs.enabled {
            return Ok(());
        }
        if normalize_home(&dir)? != dir {
            return Err(failure("配置目录已变化", "请关闭自动排序并重新选择目录。"));
        }
        let restore = action == Action::Restore;
        let mut plan = Plan::read(&dir, restore.then_some(prefs.original.as_slice()))?;
        let same = prefs.home == dir && prefs.owner == plan.owner;
        if (prefs.enabled || restore) && !same {
            return Err(failure(
                "当前账户已变化",
                "已暂停排序。请关闭自动排序后重新启用。",
            ));
        }
        if restore && prefs.original.is_empty() {
            return Err(failure("没有可恢复的顺序", "请检查当前项目。"));
        }
        let applying = matches!(action, Action::Sort | Action::Enable | Action::Tick);
        status.manual = plan.manual;
        if plan.manual && applying && action != Action::Tick {
            return Err(failure(
                "Codex 已设为手动排序",
                "请先在 Codex 中选择按最新更新排序。",
            ));
        }
        if restore {
            prefs.enabled = false;
            prefs.save(path)?;
            plan.apply(&dir)?;
            prefs.original.clear();
            prefs.last_change = None;
            prefs.save(path)?;
            plan = Plan::read(&dir, None)?;
        } else if applying && !plan.manual {
            let enabling = action == Action::Enable;
            // Capture one baseline per enable cycle, not the last periodic sort.
            if (enabling && !prefs.enabled) || !same || prefs.original.is_empty() {
                prefs = Preferences {
                    enabled: prefs.enabled,
                    home: dir.clone(),
                    owner: plan.owner.clone(),
                    original: plan.before.clone(),
                    last_change: None,
                };
            }
            if plan.changed() || enabling {
                prefs.save(path)?;
                plan.apply(&dir)?;
                if plan.changed() {
                    prefs.last_change = Some(storage::now());
                }
                if enabling {
                    prefs.enabled = true;
                }
                prefs.save(path)?;
            }
        }
        status.enabled = prefs.enabled;
        status.can_restore =
            prefs.home == dir && prefs.owner == plan.owner && !prefs.original.is_empty();
        status.pending = plan.changed() && (!applying || plan.manual);
        status.last_change = if status.can_restore {
            prefs.last_change
        } else {
            None
        };
        status.items = plan.items;
        status.pinned = plan.pinned;
        Ok(())
    })();
    match result {
        Err(e) if matches!(action, Action::Inspect | Action::Disable) => {
            status.error = Some(e);
            Ok(status)
        }
        Err(e) => Err(e),
        Ok(()) => Ok(status),
    }
}

pub fn run(selection: Selection, action: Action) -> Result<Status> {
    let _lock = proxy::lock("sidebar-sort.lock")?;
    process(&proxy::data_dir()?.join(FILE), selection, action)
}

// Both the desktop and optional foreground CLI use the same persisted switch.
// Never hold the operation lock or an SQLite connection between passes.
fn watch(standalone: bool) {
    let mut previous_error = None;
    loop {
        let result = proxy::data_dir().and_then(|dir| {
            if !dir.join(FILE).exists() {
                return Ok(false);
            }
            run(Selection::default(), Action::Tick).map(|s| s.enabled)
        });
        if standalone && matches!(result, Ok(false)) {
            return;
        }
        let error = result
            .err()
            .filter(|e| e.code != "OPERATION_BUSY")
            .map(|e| e.message);
        if error != previous_error {
            if let Some(message) = &error {
                eprintln!("Codex Guard: {message}");
            }
            previous_error = error;
        }
        std::thread::sleep(Duration::from_secs(INTERVAL));
    }
}

pub fn start() -> std::io::Result<()> {
    std::thread::Builder::new()
        .name("sidebar-sort".into())
        .spawn(|| watch(false))?;
    Ok(())
}

pub fn cli_entry() -> Option<i32> {
    let mut args = std::env::args_os().skip(1);
    if args.next()?.to_str()? != "--sidebar-sort" {
        return None;
    }
    let action = match args.next().as_deref().and_then(|s| s.to_str()) {
        Some("watch") if args.len() == 0 => {
            watch(true);
            return Some(0);
        }
        Some("status") => Action::Inspect,
        Some("enable") => Action::Enable,
        Some("disable") => Action::Disable,
        Some("once") => Action::Sort,
        Some("restore") => Action::Restore,
        _ => {
            eprintln!("--sidebar-sort status|enable|disable|once|restore|watch");
            return Some(2);
        }
    };
    if args.next().is_some() {
        return Some(2);
    }
    Some(match run(Selection::default(), action) {
        Ok(status) => {
            println!("{}", serde_json::to_string(&status).unwrap_or_default());
            i32::from(status.error.is_some())
        }
        Err(e) => {
            eprintln!("{e}");
            1
        }
    })
}
