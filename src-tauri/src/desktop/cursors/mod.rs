//! macOS Computer Use pointer diagnostics. No target PID comes from the webview.
mod macos;
#[cfg(test)]
mod tests;

use super::{config, storage};
use crate::{error::AppError, proxy};
use serde::Serialize;
use std::time::Duration;

type Result<T> = std::result::Result<T, AppError>;
const PREFERENCE: &str = "cursor-auto-cleanup.json";
const LOCK: &str = "cursor-cleanup.lock";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
struct Helper {
    pid: i32,
    start: (u64, u64),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
struct Cursor {
    visible: bool,
    helper: Helper,
    id: i64,
    x: u64,
    y: u64,
}

#[derive(Debug, Default, PartialEq, Eq)]
struct Snapshot(Vec<Cursor>);

impl Snapshot {
    fn hidden(&self) -> usize {
        self.0.iter().filter(|cursor| !cursor.visible).count()
    }
    // A single helper can own several windows. Never stop multiple services
    // on the strength of one confirmation.
    fn owner(&self) -> Option<Helper> {
        let helper = self.0.first()?.helper;
        self.0.iter().all(|c| c.helper == helper).then_some(helper)
    }
    fn revision(&self) -> Option<String> {
        self.owner()?;
        Some(config::digest(&serde_json::to_vec(&self.0).ok()?))
    }
}

#[derive(Serialize, Debug)]
pub struct Status {
    count: usize,
    hidden: usize,
    revision: Option<String>,
    automatic: bool,
    checked_at: u64,
    error: Option<AppError>,
}

fn changed() -> AppError {
    AppError::new("CURSOR_CHANGED", "指针或操控服务已变化，请刷新后重试", "")
}

fn automatic() -> Result<bool> {
    Ok(config::read(&proxy::data_dir()?.join(PREFERENCE))?.as_deref() == Some(b"true"))
}

pub fn set_automatic(enabled: bool) -> Result<()> {
    let _lock = proxy::lock(LOCK)?;
    storage::atomic_write(
        &proxy::data_dir()?.join(PREFERENCE),
        if enabled { b"true" } else { b"false" },
    )
}

pub fn inspect() -> Result<Status> {
    let automatic = automatic()?;
    let (snapshot, error) = match macos::scan() {
        Ok(snapshot) => (snapshot, None),
        Err(error) => (Snapshot::default(), Some(error)),
    };
    Ok(Status {
        count: snapshot.0.len(),
        hidden: snapshot.hidden(),
        revision: snapshot.revision(),
        automatic,
        checked_at: storage::now(),
        error,
    })
}

fn apply(
    expected: &str,
    snapshot: Snapshot,
    rescan: impl FnOnce() -> Result<Snapshot>,
    stop: impl FnOnce(Helper) -> Result<()>,
) -> Result<()> {
    let helper = snapshot.owner().ok_or_else(changed)?;
    if snapshot.revision().as_deref() != Some(expected) || rescan()? != snapshot {
        return Err(changed());
    }
    stop(helper)
}

pub fn clear(revision: &str, confirmed: bool) -> Result<Status> {
    if !confirmed {
        return Err(AppError::new(
            "CONFIRMATION_REQUIRED",
            "请先确认操控任务已结束",
            "",
        ));
    }
    let _lock = proxy::lock(LOCK)?;
    let _launch = proxy::lock("proxy-operation.lock")?;
    apply(
        revision,
        macos::scan()?,
        || {
            std::thread::sleep(Duration::from_millis(600));
            macos::scan()
        },
        macos::terminate,
    )?;
    inspect()
}

#[derive(Default)]
struct Watch {
    previous: Option<String>,
    attempted: Option<Helper>,
}

impl Watch {
    fn observe(
        &mut self,
        snapshot: &Snapshot,
        orphaned: impl FnOnce(Helper) -> bool,
    ) -> Option<String> {
        let previous = self.previous.take();
        let helper = snapshot.owner()?;
        if snapshot.hidden() != 0 || self.attempted == Some(helper) || !orphaned(helper) {
            return None;
        }
        let revision = snapshot.revision()?;
        if previous.as_ref() == Some(&revision) {
            return Some(revision);
        }
        self.previous = Some(revision);
        None
    }

    fn tick(&mut self) -> Result<()> {
        if !automatic()? {
            self.previous = None;
            return Ok(());
        }
        let snapshot = macos::scan()?;
        if let Some(revision) = self.observe(&snapshot, macos::orphaned) {
            let _lock = proxy::lock(LOCK)?;
            let _launch = proxy::lock("proxy-operation.lock")?;
            if automatic()? {
                apply(&revision, snapshot, macos::scan, |helper| {
                    if !macos::orphaned(helper) {
                        return Err(changed());
                    }
                    self.attempted = Some(helper);
                    macos::terminate(helper)
                })?;
            }
        }
        Ok(())
    }
}

pub fn start() -> std::io::Result<()> {
    std::thread::Builder::new()
        .name("cursor-cleanup".into())
        .spawn(|| {
            let mut watch = Watch::default();
            loop {
                if let Err(error) = watch.tick() {
                    watch.previous = None;
                    eprintln!("Codex Guard: {}", error.message);
                }
                std::thread::sleep(Duration::from_secs(30));
            }
        })?;
    Ok(())
}
