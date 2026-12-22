//! Read only window metadata. Window titles can be redacted without Screen Recording.
use super::{changed, Cursor, Helper, Result, Snapshot};
use crate::{
    error::AppError,
    proxy::macos::{image_path, pid_info},
};
use core_foundation::{
    base::{CFType, TCFType},
    boolean::CFBoolean,
    dictionary::CFDictionary,
    number::CFNumber,
    string::CFString,
};
use core_graphics::window::{
    copy_window_info, kCGNullWindowID, kCGWindowListExcludeDesktopElements, kCGWindowListOptionAll,
};
use security_framework::os::macos::code_signing::{
    Flags, GuestAttributes, SecCode, SecRequirement,
};
use std::{
    path::Path,
    time::{Duration, Instant},
};

fn field(dict: &CFDictionary, key: &str) -> Option<CFType> {
    let key = CFString::new(key);
    // Core Graphics returns dictionaries containing Core Foundation values.
    let raw = *dict.find(key.as_CFTypeRef())?;
    Some(unsafe { CFType::wrap_under_get_rule(raw) })
}

fn number(dict: &CFDictionary, key: &str) -> Option<CFNumber> {
    field(dict, key)?.downcast_into()
}

fn is_helper(path: &Path) -> bool {
    path.ends_with("Codex Computer Use.app/Contents/MacOS/SkyComputerUseService")
        || path.ends_with("ChatGPT Computer Use.app/Contents/MacOS/SkyComputerUseService")
}

fn identity(pid: i32) -> Option<Helper> {
    if pid <= 1 {
        return None;
    }
    let info = pid_info(pid)?;
    if info.pbi_uid != unsafe { libc::geteuid() }
        || info.pbi_pid != pid as u32
        || info.pbi_status == libc::SZOMB
        || info.pbi_start_tvsec == 0
        || !is_helper(&image_path(pid)?)
    {
        return None;
    }
    Some(Helper {
        pid,
        start: (info.pbi_start_tvsec, info.pbi_start_tvusec),
    })
}

fn verify(helper: Helper) -> Result<()> {
    let mut attrs = GuestAttributes::new();
    attrs.set_pid(helper.pid);
    let flags = Flags::NO_NETWORK_ACCESS;
    let requirement = r#"anchor apple generic and identifier "com.openai.sky.CUAService" and certificate leaf[subject.OU] = "2DC432GLL2""#;
    requirement
        .parse::<SecRequirement>()
        .and_then(|req| {
            SecCode::copy_guest_with_attribues(None, &attrs, Flags::NONE)?
                .check_validity(flags, &req)
        })
        .map_err(|e| {
            AppError::new(
                "CURSOR_IDENTITY",
                "无法验证操控服务的签名，已暂停清理",
                e.to_string(),
            )
        })?;
    if identity(helper.pid) != Some(helper) {
        return Err(changed());
    }
    Ok(())
}

fn cursor(dict: &CFDictionary) -> Option<Cursor> {
    if number(dict, "kCGWindowLayer")?.to_i32()? != 102 {
        return None;
    }
    let pid = number(dict, "kCGWindowOwnerPID")?.to_i32()?;
    let helper = identity(pid)?;
    read_overlay(dict, helper)
}

fn read_overlay(dict: &CFDictionary, helper: Helper) -> Option<Cursor> {
    let bounds = field(dict, "kCGWindowBounds")?.downcast_into::<CFDictionary>()?;
    if number(&bounds, "Width")?.to_f64()? != 126.0 || number(&bounds, "Height")?.to_f64()? != 126.0
    {
        return None;
    }
    if let Some(title) = field(dict, "kCGWindowName") {
        let title = title.downcast_into::<CFString>()?.to_string();
        if !title.is_empty() && title != "Software Cursor" {
            return None;
        }
    }
    Some(Cursor {
        visible: field(dict, "kCGWindowIsOnscreen")
            .and_then(|v| v.downcast_into::<CFBoolean>())
            .is_some_and(bool::from),
        helper,
        id: number(dict, "kCGWindowNumber")?.to_i64()?,
        x: number(&bounds, "X")?.to_f64()?.to_bits(),
        y: number(&bounds, "Y")?.to_f64()?.to_bits(),
    })
}

pub(super) fn scan() -> Result<Snapshot> {
    // Bringing Guard to the front can hide the overlay attached to Safari.
    let list = copy_window_info(
        kCGWindowListOptionAll | kCGWindowListExcludeDesktopElements,
        kCGNullWindowID,
    )
    .ok_or_else(|| AppError::new("CURSOR_SCAN", "无法读取屏幕上的窗口，请稍后重试", ""))?;
    let mut cursors = Vec::new();
    for entry in list.iter() {
        // CGWindowListCopyWindowInfo returns a retained array of CFDictionary objects.
        let dict = unsafe { CFDictionary::wrap_under_get_rule((*entry).cast()) };
        if let Some(item) = cursor(&dict) {
            if !cursors.iter().any(|c: &Cursor| c.helper == item.helper) {
                verify(item.helper)?;
            }
            cursors.push(item);
        }
    }
    cursors.sort_unstable_by_key(|c| c.id);
    Ok(Snapshot(cursors))
}

// Only auto-clear orphaned services. A motionless pointer, by itself, is
// never evidence of an idle task. Reject incomplete process inventories.
pub(super) fn orphaned(helper: Helper) -> bool {
    if pid_info(helper.pid).is_none_or(|p| p.pbi_ppid != 1) {
        return false;
    }
    const PROC_UID_ONLY: u32 = 4; // <sys/proc_info.h>
    let mut pids = [0i32; 4096];
    let size = std::mem::size_of_val(&pids) as i32;
    let bytes = unsafe {
        libc::proc_listpids(
            PROC_UID_ONLY,
            libc::geteuid(),
            pids.as_mut_ptr().cast(),
            size,
        )
    };
    if bytes <= 0 || bytes >= size || bytes % std::mem::size_of::<i32>() as i32 != 0 {
        return false;
    }
    let pids = &pids[..bytes as usize / std::mem::size_of::<i32>()];
    pids.contains(&helper.pid)
        && !pids
            .iter()
            .any(|&pid| pid != helper.pid && may_be_client(pid))
}

// proc_pidpath may be denied for unrelated apps. The kernel process name
// suffices to veto unattended cleanup and never authorizes a signal.
fn may_be_client(pid: i32) -> bool {
    let mut buf = [0u8; 64];
    let len = unsafe { libc::proc_name(pid, buf.as_mut_ptr().cast(), buf.len() as u32) };
    if len <= 0 || len as usize >= buf.len() {
        return !exited(pid);
    }
    matches!(
        &buf[..len as usize],
        b"ChatGPT"
            | b"Codex"
            | b"codex"
            | b"codex-cli"
            | b"SkyComputerUseClient"
            | b"CUALockScreenGuardian"
            | b"cua_repl"
            | b"SkyComputerUseService"
    )
}

fn exited(pid: i32) -> bool {
    if pid <= 1 {
        return false;
    }
    if unsafe { libc::kill(pid, 0) } == -1
        && std::io::Error::last_os_error().raw_os_error() == Some(libc::ESRCH)
    {
        return true;
    }
    // Unreaped children can lose proc_pidinfo before their PID disappears.
    // Only ask for the state of this PID, never arguments or environment.
    std::process::Command::new("/bin/ps")
        .args(["-p", &pid.to_string(), "-o", "state="])
        .env_clear()
        .output()
        .is_ok_and(|out| out.status.success() && out.stdout.trim_ascii_start().starts_with(b"Z"))
}

pub(super) fn terminate(helper: Helper) -> Result<()> {
    verify(helper)?;
    signal_and_wait(helper)
}

fn signal_and_wait(helper: Helper) -> Result<()> {
    // Never signal a process group, force-kill or retry against a replacement.
    if unsafe { libc::kill(helper.pid, libc::SIGTERM) } != 0 {
        return Err(AppError::new(
            "CURSOR_STOP",
            "无法退出操控服务，请刷新后重试",
            std::io::Error::last_os_error().to_string(),
        ));
    }
    let deadline = Instant::now() + Duration::from_secs(3);
    loop {
        let gone = match pid_info(helper.pid) {
            Some(info) => {
                info.pbi_status == libc::SZOMB
                    || (info.pbi_start_tvsec, info.pbi_start_tvusec) != helper.start
            }
            None => exited(helper.pid),
        };
        if gone {
            return Ok(());
        }
        if Instant::now() >= deadline {
            return Err(AppError::new(
                "CURSOR_TIMEOUT",
                "操控服务尚未退出，请稍后刷新",
                "",
            ));
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_other_executables_and_bad_pids() {
        assert!(is_helper(Path::new(
            "/home/test/Codex Computer Use.app/Contents/MacOS/SkyComputerUseService"
        )));
        for path in [
            "/tmp/SkyComputerUseService",
            "/tmp/FakeCodex Computer Use.app/Contents/MacOS/SkyComputerUseService",
            "/Applications/ChatGPT.app/Contents/MacOS/ChatGPT",
        ] {
            assert!(!is_helper(Path::new(path)));
        }
        for pid in [0, -1, 1, std::process::id() as i32] {
            assert_eq!(identity(pid), None);
        }
    }

    #[test]
    fn requires_cursor_geometry_and_rejects_conflicting_titles() {
        let helper = Helper {
            pid: 19,
            start: (1, 2),
        };
        let window = |width, height, title: Option<&str>| {
            let rect = CFDictionary::from_CFType_pairs(&[
                (CFString::new("X"), CFNumber::from(-12)),
                (CFString::new("Y"), CFNumber::from(11.5)),
                (CFString::new("Width"), CFNumber::from(width)),
                (CFString::new("Height"), CFNumber::from(height)),
            ]);
            let mut pairs = vec![
                (
                    CFString::new("kCGWindowNumber"),
                    CFNumber::from(42).as_CFType(),
                ),
                (CFString::new("kCGWindowBounds"), rect.as_CFType()),
            ];
            if let Some(name) = title {
                pairs.push((
                    CFString::new("kCGWindowName"),
                    CFString::new(name).as_CFType(),
                ));
            }
            CFDictionary::from_CFType_pairs(&pairs).into_untyped()
        };
        for title in [None, Some(""), Some("Software Cursor")] {
            let item = read_overlay(&window(126, 126, title), helper).unwrap();
            assert_eq!(item.id, 42);
            assert_eq!(item.x, (-12.0f64).to_bits());
        }
        assert!(read_overlay(&window(126, 126, Some("Control")), helper).is_none());
        assert!(read_overlay(&window(126, 125, None), helper).is_none());
        assert!(read_overlay(&window(120, 126, None), helper).is_none());
    }

    #[test]
    fn rejects_unrelated_process_and_checks_exit_on_isolated_child() {
        use std::os::unix::process::ExitStatusExt;
        let mut child = std::process::Command::new("/bin/sleep")
            .arg("5")
            .spawn()
            .unwrap();
        let pid = child.id() as i32;
        let info = pid_info(pid).unwrap();
        let helper = Helper {
            pid,
            start: (info.pbi_start_tvsec, info.pbi_start_tvusec),
        };
        assert!(verify(helper).is_err());
        assert!(!orphaned(helper));
        assert!(child.try_wait().unwrap().is_none());
        // This private signal path only targets the test's own child.
        let result = signal_and_wait(helper);
        assert!(!may_be_client(pid));
        assert_eq!(child.wait().unwrap().signal(), Some(libc::SIGTERM));
        result.unwrap();
    }

    #[test]
    #[ignore = "read-only check on a logged-in Mac"]
    fn live_scan() {
        let all = scan().unwrap();
        println!(
            "verified cursors: {}, hidden: {}",
            all.0.len(),
            all.hidden()
        );
        if let Some(helper) = all.owner() {
            assert!(may_be_client(helper.pid));
            println!("orphaned: {}", orphaned(helper));
        }
    }
}
