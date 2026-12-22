use super::{Identity, Result, SleepBlock, Usage};
use crate::{
    error::AppError,
    proxy::macos::{image_path, pid_info},
};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::PathBuf,
    process::Command,
    time::{Duration, Instant},
};

extern "C" {
    fn guard_read_sample(pid: i32, out: *mut Usage) -> i32;
}

pub(super) fn read(pid: i32) -> Option<Usage> {
    let mut out = Usage::default();
    // The C helper writes only the four uint64 fields of this repr(C) value.
    let level = unsafe { guard_read_sample(pid, &mut out) };
    (level != 0).then_some(out)
}

pub(super) fn identity(pid: i32) -> Option<Identity> {
    if pid <= 1 {
        return None;
    }
    let p = pid_info(pid)?;
    let uid = unsafe { libc::geteuid() };
    if uid == 0
        || p.pbi_uid != uid
        || p.pbi_ruid != uid
        || p.pbi_pid != pid as u32
        || p.pbi_status == libc::SZOMB
        || p.pbi_start_tvsec == 0
    {
        return None;
    }
    Some(Identity {
        pid,
        parent: p.pbi_ppid as i32,
        start: (p.pbi_start_tvsec, p.pbi_start_tvusec),
        path: image_path(pid)?,
    })
}

pub(super) fn processes() -> Result<BTreeMap<i32, Identity>> {
    const PROC_UID_ONLY: u32 = 4;
    let mut pids = vec![0i32; 2048];
    loop {
        let size = std::mem::size_of_val(&pids[..]) as i32;
        let bytes = unsafe {
            libc::proc_listpids(
                PROC_UID_ONLY,
                libc::geteuid(),
                pids.as_mut_ptr().cast(),
                size,
            )
        };
        if bytes <= 0 || bytes % 4 != 0 || pids.len() > 131072 {
            return Err(AppError::new(
                "ACTIVITY_LIST",
                "无法读取当前用户的进程，请稍后重试",
                "",
            ));
        }
        if bytes < size {
            let map: BTreeMap<_, _> = pids[..bytes as usize / 4]
                .iter()
                .filter_map(|&pid| Some((pid, identity(pid)?)))
                .collect();
            if !map.contains_key(&(std::process::id() as i32)) {
                return Err(AppError::new(
                    "ACTIVITY_USER",
                    "请使用普通用户账户运行 Codex Guard",
                    "",
                ));
            }
            return Ok(map);
        }
        pids.resize(pids.len() * 2, 0);
    }
}

pub(super) fn cwd(pid: i32) -> Option<PathBuf> {
    let mut info = std::mem::MaybeUninit::<libc::proc_vnodepathinfo>::zeroed();
    let size = std::mem::size_of_val(&info) as i32;
    let bytes = unsafe {
        libc::proc_pidinfo(
            pid,
            libc::PROC_PIDVNODEPATHINFO,
            0,
            info.as_mut_ptr().cast(),
            size,
        )
    };
    if bytes != size {
        return None;
    }
    let raw = unsafe { info.assume_init() }.pvi_cdir.vip_path;
    let path: Vec<u8> = raw
        .into_iter()
        .flatten()
        .take_while(|c| *c != 0)
        .map(|c| c as u8)
        .collect();
    let path = PathBuf::from(String::from_utf8(path).ok()?);
    path.is_absolute().then_some(path)
}

fn output(tool: &str, args: &[&str]) -> Option<String> {
    let result = Command::new(tool)
        .args(args)
        .env_clear()
        .env("LC_ALL", "C")
        .output()
        .ok()?;
    result
        .status
        .success()
        .then(|| String::from_utf8_lossy(&result.stdout).into_owned())
}

// Query only the command name of selected Node processes. npm sometimes sets
// it to a title. Never pass the title, arguments or environment to the webview.
pub(super) fn xcode_launchers(ids: &str) -> BTreeSet<i32> {
    let mut result = BTreeSet::new();
    if !ids.is_empty() {
        for line in output("/bin/ps", &["-ww", "-p", ids, "-o", "pid=,comm="])
            .unwrap_or_default()
            .lines()
        {
            let mut words = line.split_whitespace();
            let Some(pid) = words.next().and_then(|s| s.parse::<i32>().ok()) else {
                continue;
            };
            if words.next() == Some("npm")
                && words.next() == Some("exec")
                && words
                    .next()
                    .is_some_and(|s| s.split('@').next() == Some("xcodebuildmcp"))
            {
                result.insert(pid);
            }
        }
    }
    result
}

pub(super) fn listeners(ids: &str) -> BTreeMap<i32, BTreeSet<u16>> {
    if ids.is_empty() {
        return BTreeMap::new();
    }
    let text = output(
        "/usr/sbin/lsof",
        &[
            "-nP",
            "-b",
            "-a",
            "-p",
            ids,
            "-iTCP",
            "-sTCP:LISTEN",
            "-Fpn",
        ],
    )
    .unwrap_or_default();
    parse_ports(&text)
}

fn parse_ports(text: &str) -> BTreeMap<i32, BTreeSet<u16>> {
    let mut ports = BTreeMap::<_, BTreeSet<_>>::new();
    let mut pid = None;
    for line in text.lines() {
        if let Some(id) = line.strip_prefix('p') {
            pid = id.parse().ok()
        }
        if let (Some(id), Some(addr)) = (pid, line.strip_prefix('n')) {
            if let Some(port) = addr.rsplit_once(':').and_then(|(_, s)| s.parse().ok()) {
                ports.entry(id).or_default().insert(port);
            }
        }
    }
    ports
}

pub(super) fn sleep_blocks() -> Option<Vec<SleepBlock>> {
    output("/usr/bin/pmset", &["-g", "assertions"]).map(|s| parse_assertions(&s))
}

fn parse_assertions(text: &str) -> Vec<SleepBlock> {
    let mut rows = BTreeMap::new();
    for line in text.lines() {
        let Some((pid, line)) = line
            .trim()
            .strip_prefix("pid ")
            .and_then(|s| s.split_once('('))
        else {
            continue;
        };
        let Some((name, rest)) = line.split_once("): [") else {
            continue;
        };
        let Ok(pid) = pid.parse::<i32>() else {
            continue;
        };
        let Some((_, rest)) = rest.split_once("] ") else {
            continue;
        };
        let mut fields = rest.split_whitespace();
        let Some(kind) = fields.nth(1) else { continue };
        let display = matches!(
            kind,
            "PreventUserIdleDisplaySleep"
                | "NoDisplaySleepAssertion"
                | "InternalPreventDisplaySleep"
        );
        if !display
            && !matches!(
                kind,
                "NoIdleSleepAssertion"
                    | "PreventUserIdleSystemSleep"
                    | "PreventSystemSleep"
                    | "NoSystemSleepAssertion"
            )
        {
            continue;
        }
        let row = rows.entry(pid).or_insert_with(|| SleepBlock {
            pid,
            name: name.to_owned(),
            display: false,
            system: false,
        });
        row.display |= display;
        row.system |= !display;
    }
    rows.into_values().collect()
}

pub(super) fn leaf(pid: i32) -> bool {
    let mut children = [0i32; 8];
    unsafe {
        libc::proc_listchildpids(
            pid,
            children.as_mut_ptr().cast(),
            std::mem::size_of_val(&children) as i32,
        ) == 0
    }
}

pub(super) fn terminate(target: &Identity) -> Result<()> {
    if target.pid <= 1
        || !target.runtime()
        || !leaf(target.pid)
        || identity(target.pid).as_ref() != Some(target)
    {
        return Err(super::stale());
    }
    if unsafe { libc::kill(target.pid, libc::SIGTERM) } != 0 {
        return Err(AppError::new(
            "ACTIVITY_SIGNAL",
            "未能请求进程退出，请刷新后重试",
            "",
        ));
    }
    let until = Instant::now() + Duration::from_secs(3);
    while Instant::now() < until {
        match pid_info(target.pid) {
            Some(p)
                if p.pbi_status == libc::SZOMB
                    || (p.pbi_start_tvsec, p.pbi_start_tvusec) != target.start =>
            {
                return Ok(())
            }
            None if unsafe { libc::kill(target.pid, 0) } == -1
                && std::io::Error::last_os_error().raw_os_error() == Some(libc::ESRCH) =>
            {
                return Ok(())
            }
            _ => std::thread::sleep(Duration::from_millis(100)),
        }
    }
    Err(AppError::new(
        "ACTIVITY_TIMEOUT",
        "未能确认进程已退出，未强制结束。请刷新后查看。",
        "",
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_returns_ports_and_sleep_blockers() {
        let ports = parse_ports("p11\nn127.0.0.1:4173\nn[::1]:4173\np22\nn*:8123\n");
        assert_eq!(ports[&11], BTreeSet::from([4173]));
        assert_eq!(ports[&22], BTreeSet::from([8123]));
        let rows=parse_assertions(" pid 3(Foo App): [0x1] 01:00:00 PreventUserIdleDisplaySleep named: secret\npid 3(Foo App): [0x2] 01:00:00 NoIdleSleepAssertion named: secret\npid 9(Bar): [0x3] 00:00:00 UserIsActive named: hello");
        assert_eq!(rows.len(), 1);
        assert!(rows[0].display && rows[0].system);
        assert_eq!(rows[0].name, "Foo App");
    }
}
