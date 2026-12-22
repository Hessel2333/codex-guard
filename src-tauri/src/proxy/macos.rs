//! macOS application discovery and lifecycle. Only the bundle's main executable
//! is a target. CLI sessions and Electron helpers are never signalled directly.
use super::{failure, LaunchEnvironment, ProxyProcess, ProxySettings};
use crate::error::AppError;
use block2::RcBlock;
use objc2::rc::{autoreleasepool, Retained};
use objc2_app_kit::{NSRunningApplication, NSWorkspace, NSWorkspaceOpenConfiguration};
use objc2_foundation::{NSError, NSMutableDictionary, NSString, NSURL};
use std::{
    fs,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

const BUNDLE_ID: &str = "com.openai.codex";

fn is_desktop_id(id: &str) -> bool {
    // Never register a test app with the real desktop's ID in Launch Services.
    #[cfg(test)]
    if id == "com.codexbootguard.launchprobe" {
        return true;
    }
    id == BUNDLE_ID
}

// Only test TCP reachability. Never send credentials or an HTTP request.
pub fn check_ports(settings: &ProxySettings) -> Result<[bool; 2], AppError> {
    settings.validate()?;
    let mut results = [false; 2];
    for (index, raw) in [&settings.http_proxy, &settings.all_proxy]
        .into_iter()
        .enumerate()
    {
        let url = url::Url::parse(raw)
            .map_err(|_| failure("INVALID_PROXY", "代理地址无效", "请检查代理地址。"))?;
        let deadline = Instant::now() + Duration::from_secs(2);
        results[index] = url.socket_addrs(|| None).is_ok_and(|addresses| {
            addresses.into_iter().any(|address| {
                let remaining = deadline.saturating_duration_since(Instant::now());
                !remaining.is_zero()
                    && std::net::TcpStream::connect_timeout(&address, remaining).is_ok()
            })
        });
    }
    Ok(results)
}

pub fn user_home() -> Result<PathBuf, AppError> {
    std::env::home_dir()
        .filter(|p| p.is_absolute())
        .ok_or_else(|| {
            failure(
                "DESKTOP_HOME",
                "无法读取用户主目录",
                "请检查当前用户的主目录设置。",
            )
        })
}

fn bundle_for(exe: &Path) -> Option<&Path> {
    let macos = exe.parent()?;
    let contents = macos.parent()?;
    let bundle = contents.parent()?;
    (macos.ends_with("MacOS") && contents.ends_with("Contents") && bundle.extension()? == "app")
        .then_some(bundle)
}

fn executable_file(path: &Path) -> bool {
    fs::metadata(path).is_ok_and(|meta| meta.is_file() && meta.permissions().mode() & 0o111 != 0)
}

fn info(bundle: &Path) -> Option<plist::Dictionary> {
    let values = plist::Value::from_file(bundle.join("Contents/Info.plist"))
        .ok()?
        .into_dictionary()?;
    is_desktop_id(values.get("CFBundleIdentifier")?.as_string()?).then_some(values)
}

fn resolve(path: &Path) -> Option<PathBuf> {
    let path = path.canonicalize().ok()?;
    let bundle = if path.extension().is_some_and(|ext| ext == "app") {
        &path
    } else {
        bundle_for(&path)?
    };
    let values = info(bundle)?;
    let name = values.get("CFBundleExecutable")?.as_string()?;
    if !matches!(name, "ChatGPT" | "Codex") {
        return None;
    }
    let exe = bundle.join("Contents/MacOS").join(name);
    if path != bundle && path != exe {
        return None;
    }
    (executable_file(&exe) && exe.canonicalize().ok()? == exe).then_some(exe)
}

pub fn desktop_version(exe: &Path) -> Option<String> {
    info(bundle_for(exe)?)?
        .get("CFBundleShortVersionString")?
        .as_string()
        .map(str::to_owned)
}

pub fn bundled_cli(exe: &Path) -> Result<PathBuf, AppError> {
    let resources = bundle_for(exe)
        .ok_or_else(|| failure("DESKTOP_CLI", "无法定位应用资源目录", exe.display()))?
        .join("Contents/Resources");
    // Prefer the native executable over the shell wrapper in newer releases.
    for relative in [
        "codex-cli/CodexCLI.app/Contents/MacOS/codex",
        "codex-cli/bin/codex",
        "codex",
    ] {
        let candidate = resources.join(relative);
        if executable_file(&candidate) && candidate.canonicalize().is_ok_and(|p| p == candidate) {
            return Ok(candidate);
        }
    }
    Err(failure(
        "DESKTOP_CLI",
        "未找到可执行的内置 CLI",
        resources.display(),
    ))
}

pub fn discover(settings: &ProxySettings, processes: &[ProxyProcess]) -> Result<PathBuf, AppError> {
    if let Some(path) = &settings.app_path {
        return resolve(Path::new(path)).ok_or_else(|| {
            failure(
                "INVALID_APP_PATH",
                "无法识别 Codex 桌面应用",
                "请选择包含 Codex 的 ChatGPT.app 或 Codex.app，或留空自动查找。",
            )
        });
    }
    let home_apps = user_home()?.join("Applications");
    for name in ["ChatGPT.app", "Codex.app"] {
        for dir in [Path::new("/Applications"), home_apps.as_path()] {
            if let Some(exe) = resolve(&dir.join(name)) {
                return Ok(exe);
            }
        }
    }
    if let Some(exe) = processes
        .iter()
        .find_map(|p| resolve(Path::new(p.path.as_deref()?)))
    {
        return Ok(exe);
    }
    autoreleasepool(|_| {
        NSWorkspace::sharedWorkspace()
            .URLForApplicationWithBundleIdentifier(&NSString::from_str(BUNDLE_ID))
            .and_then(|url| url.to_file_path())
            .and_then(|path| resolve(&path))
    })
    .ok_or_else(|| {
        failure(
            "CODEX_APP_NOT_FOUND",
            "未找到 Codex 桌面应用",
            "请安装 Codex，或在代理设置中指定应用路径。",
        )
    })
}

// Launch the bundle through Launch Services. Spawning Contents/MacOS/... as
// Guard's child makes macOS attribute its microphone requests to Guard.
pub(super) struct DesktopLaunch {
    url: Retained<NSURL>,
    configuration: Retained<NSWorkspaceOpenConfiguration>,
}

impl DesktopLaunch {
    pub(super) fn prepare(exe: &Path, env: LaunchEnvironment) -> Result<Self, AppError> {
        autoreleasepool(|_| {
            let url = bundle_for(exe)
                .and_then(NSURL::from_directory_path)
                .ok_or_else(|| failure("INVALID_APP_PATH", "无法定位桌面应用", exe.display()))?;
            let variables = NSMutableDictionary::<NSString, NSString>::new();
            for (key, value) in env {
                // Launch Services can supply its own defaults. Override disabled
                // proxy variables with empty strings to prevent inherited proxies.
                let value = value.unwrap_or_default();
                let text = value
                    .to_str()
                    .ok_or_else(|| failure("LAUNCH_ENVIRONMENT", "启动参数包含无效字符", &key))?;
                variables.insert(&*NSString::from_str(&key), &NSString::from_str(text));
            }
            let configuration = NSWorkspaceOpenConfiguration::configuration();
            // Reusing an instance would silently ignore the requested environment.
            configuration.setCreatesNewApplicationInstance(true);
            configuration.setEnvironment(&variables);
            #[cfg(test)]
            configuration.setActivates(false);
            Ok(Self { url, configuration })
        })
    }

    pub(super) fn start(self, exe: &Path, started: u64) -> Result<ProxyProcess, AppError> {
        // Both Tauri entry points run on a blocking worker. AppKit calls the
        // completion on a concurrent queue, possibly after our timeout.
        let (send, receive) = std::sync::mpsc::channel();
        autoreleasepool(|_| {
            let completion =
                RcBlock::new(move |app: *mut NSRunningApplication, error: *mut NSError| {
                    // SAFETY: AppKit lends nullable objects for this callback only.
                    // Pass owned error details or the PID across the thread boundary.
                    let result = match unsafe { (app.as_ref(), error.as_ref()) } {
                        (_, Some(e)) => Err(failure(
                            "LAUNCH_FAILED",
                            "macOS 无法打开桌面应用",
                            format!("{} ({})", e.domain(), e.code()),
                        )),
                        (Some(app), None) if app.processIdentifier() > 1 => {
                            Ok(app.processIdentifier())
                        }
                        _ => Err(failure(
                            "LAUNCH_FAILED",
                            "无法确认桌面应用进程",
                            "Missing PID",
                        )),
                    };
                    let _ = send.send(result);
                });
            NSWorkspace::sharedWorkspace().openApplicationAtURL_configuration_completionHandler(
                &self.url,
                &self.configuration,
                Some(&completion),
            );
        });
        let pid = receive
            .recv_timeout(Duration::from_secs(30))
            .map_err(|e| {
                failure(
                    "LAUNCH_TIMEOUT",
                    "未收到 macOS 启动结果，请检查应用是否已打开",
                    e,
                )
            })??;

        // launchd is the parent. Pin the exact PID returned by NSWorkspace,
        // verify user, executable and birth time, then recheck after startup.
        let mut target = inspect(pid)
            .filter(|p| p.path.as_deref().map(Path::new) == Some(exe))
            .filter(|p| {
                p.started_unix_ms
                    .is_some_and(|t| t >= started.saturating_sub(1000))
            })
            .filter(|_| resolve(exe).as_deref() == Some(exe))
            .ok_or_else(|| failure("UNVERIFIED_PROCESS", "无法核对启动的桌面应用", pid))?;
        target.managed = true;
        std::thread::sleep(Duration::from_secs(2));
        if !still_running(&target)? {
            return Err(failure("LAUNCH_FAILED", "Codex 已提前退出", pid));
        }
        Ok(target)
    }
}

pub(crate) fn pid_info(pid: i32) -> Option<libc::proc_bsdinfo> {
    let mut details = std::mem::MaybeUninit::<libc::proc_bsdinfo>::uninit();
    let size = std::mem::size_of::<libc::proc_bsdinfo>() as i32;
    let bytes = unsafe {
        libc::proc_pidinfo(
            pid,
            libc::PROC_PIDTBSDINFO,
            0,
            details.as_mut_ptr().cast(),
            size,
        )
    };
    if bytes != size {
        return None;
    }
    // proc_pidinfo filled the entire fixed-size struct.
    Some(unsafe { details.assume_init() })
}

pub(crate) fn image_path(pid: i32) -> Option<PathBuf> {
    if pid <= 1 {
        return None;
    }
    let mut buffer = [0u8; libc::PROC_PIDPATHINFO_MAXSIZE as usize];
    let len = unsafe { libc::proc_pidpath(pid, buffer.as_mut_ptr().cast(), buffer.len() as u32) };
    if len <= 0 {
        return None;
    }
    let path = Path::new(
        std::str::from_utf8(buffer.get(..len as usize)?)
            .ok()?
            .trim_end_matches('\0'),
    );
    Some(path.to_owned())
}

// Ask only the selected desktop's bundled CLI children which rollouts are open.
// Never enumerate processes' command lines, environments or network sockets.
pub(crate) fn open_rollouts(roots: &[u32], cli: &Path, home: &Path) -> Vec<PathBuf> {
    let mut queue: Vec<_> = roots.iter().map(|&pid| (pid as i32, 0)).collect();
    let mut engines = Vec::new();
    let mut remaining = 512usize;
    while let Some((parent, depth)) = queue.pop() {
        if remaining == 0 {
            break;
        }
        remaining -= 1;
        let mut pids = [0i32; 256];
        let n = unsafe {
            libc::proc_listchildpids(
                parent,
                pids.as_mut_ptr().cast(),
                std::mem::size_of_val(&pids) as i32,
            )
        };
        for &pid in pids.iter().take(n.max(0) as usize) {
            if pid <= 1
                || !pid_info(pid).is_some_and(|p| {
                    p.pbi_ppid == parent as u32 && p.pbi_uid == unsafe { libc::geteuid() }
                })
            {
                continue;
            }
            if image_path(pid).as_deref() == Some(cli) {
                engines.push(pid.to_string());
            } else if depth < 2 {
                queue.push((pid, depth + 1));
            }
        }
    }
    if engines.is_empty() {
        return Vec::new();
    }
    let root = home.join("sessions");
    let Ok(files) = std::process::Command::new("/usr/sbin/lsof")
        .args(["-nP", "-b", "-a", "-p", &engines.join(","), "-Fn0"])
        .env_clear()
        .output()
    else {
        return Vec::new();
    };
    files
        .stdout
        .split(|&c| c == 0)
        .filter_map(|field| {
            let s = std::str::from_utf8(field).ok()?.strip_prefix('n')?;
            let path = Path::new(s);
            (path.starts_with(&root) && s.ends_with(".jsonl")).then(|| path.to_owned())
        })
        .collect()
}

// Query the kernel for the executable and process birth time, never a substring
// of argv. argv can include arbitrary paths, proxy credentials and user input.
fn inspect(pid: i32) -> Option<ProxyProcess> {
    let path = image_path(pid)?;
    let path = path.as_path();
    let name = path.file_name()?.to_str()?;
    if !matches!(name, "ChatGPT" | "Codex") || bundle_for(path).is_none() {
        return None;
    }
    let details = pid_info(pid)?;
    if details.pbi_uid != unsafe { libc::geteuid() }
        || details.pbi_status == libc::SZOMB
        || details.pbi_pid != pid as u32
    {
        return None;
    }
    Some(ProxyProcess {
        pid: pid as u32,
        parent_pid: details.pbi_ppid,
        name: name.into(),
        path: Some(path.to_str()?.into()),
        started_unix_ms: Some(details.pbi_start_tvsec * 1000 + details.pbi_start_tvusec / 1000),
        managed: false,
        error: None,
    })
}

pub fn list() -> Result<Vec<ProxyProcess>, AppError> {
    let mut capacity = 1024;
    loop {
        let mut pids = vec![0i32; capacity];
        let count = unsafe {
            libc::proc_listallpids(
                pids.as_mut_ptr().cast(),
                std::mem::size_of_val(&pids[..]) as i32,
            )
        };
        if count <= 0 || capacity > 1 << 20 {
            return Err(failure(
                "PROCESS_ENUMERATION",
                "无法读取进程列表",
                std::io::Error::last_os_error(),
            ));
        }
        if count as usize >= capacity {
            capacity *= 2;
            continue;
        }
        pids.truncate(count as usize);
        return Ok(pids
            .into_iter()
            .filter_map(inspect)
            .filter(|p| {
                p.path
                    .as_deref()
                    .is_some_and(|s| resolve(Path::new(s)).is_some())
            })
            .collect());
    }
}

pub fn mark_managed(processes: &mut [ProxyProcess], exe: &Path) {
    for p in processes {
        p.managed = p.path.as_deref().map(Path::new) == Some(exe) && p.started_unix_ms.is_some();
    }
}

fn still_running(target: &ProxyProcess) -> Result<bool, AppError> {
    let Some(current) = inspect(target.pid as i32) else {
        if pid_info(target.pid as i32).is_some_and(|p| p.pbi_status == libc::SZOMB) {
            return Ok(false);
        }
        if unsafe { libc::kill(target.pid as i32, 0) } == -1
            && std::io::Error::last_os_error().raw_os_error() == Some(libc::ESRCH)
        {
            return Ok(false);
        }
        return Err(failure(
            "UNVERIFIED_PROCESS",
            "无法核对 Codex 进程，请手动退出后重试",
            target.pid,
        ));
    };
    if !target.managed
        || current.path != target.path
        || current.started_unix_ms != target.started_unix_ms
    {
        return Err(failure(
            "PROCESS_CHANGED",
            "进程已变化，请刷新后重试",
            target.pid,
        ));
    }
    Ok(true)
}

pub fn stop(targets: &[ProxyProcess]) -> Result<Vec<u32>, AppError> {
    let mut stopped = Vec::new();
    for target in targets {
        if !target.managed || target.pid <= 1 || target.pid > i32::MAX as u32 {
            return Err(failure(
                "UNVERIFIED_PROCESS",
                "无法确认进程身份",
                target.pid,
            ));
        }
        if !still_running(target)? {
            continue;
        }
        let pid = target.pid as i32;
        let sent = autoreleasepool(|_| {
            NSRunningApplication::runningApplicationWithProcessIdentifier(pid).map(|app| {
                app.bundleIdentifier()
                    .is_some_and(|id| is_desktop_id(&id.to_string()))
                    && app.terminate()
            })
        });
        // Non-AppKit launchers may not register with Launch Services. Ask them
        // to exit with TERM. Never force-kill an app showing a save prompt.
        if sent == Some(false) && still_running(target)? {
            return Err(failure(
                "STOP_FAILED",
                "无法请求退出 Codex",
                "请手动退出 Codex 后重试。",
            ));
        }
        if sent.is_none()
            && still_running(target)?
            && unsafe { libc::kill(pid, libc::SIGTERM) } != 0
        {
            return Err(failure(
                "STOP_FAILED",
                "无法请求退出 Codex",
                std::io::Error::last_os_error(),
            ));
        }
        let deadline = Instant::now() + Duration::from_secs(10);
        while still_running(target)? {
            if Instant::now() >= deadline {
                return Err(failure(
                    "STOP_TIMEOUT",
                    "Codex 尚未退出",
                    "请保存工作并手动退出 Codex 后重试。",
                ));
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        stopped.push(target.pid);
    }
    Ok(stopped)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checks_each_proxy_endpoint_separately() {
        use std::net::TcpListener;
        let http = TcpListener::bind("127.0.0.1:0").unwrap();
        let socks = TcpListener::bind("127.0.0.1:0").unwrap();
        let settings = ProxySettings {
            http_proxy: format!("http://{}", http.local_addr().unwrap()),
            all_proxy: format!("socks5://{}", socks.local_addr().unwrap()),
            ..ProxySettings::default()
        };
        assert_eq!(check_ports(&settings).unwrap(), [true, true]);
        drop(socks);
        assert_eq!(check_ports(&settings).unwrap(), [true, false]);
    }

    #[test]
    fn desktop_and_cli_must_belong_to_the_selected_bundle() {
        use std::os::unix::fs::symlink;
        let dir = crate::desktop::temp_dir("guard-app-").unwrap();
        let bundle = dir.path().join("ChatGPT.app");
        let contents = bundle.join("Contents");
        let exe = contents.join("MacOS/ChatGPT");
        fs::create_dir_all(exe.parent().unwrap()).unwrap();
        fs::write(&exe, b"test").unwrap();
        fs::set_permissions(&exe, fs::Permissions::from_mode(0o700)).unwrap();
        let write_info = |id: &str| {
            let mut values = plist::Dictionary::new();
            values.insert("CFBundleIdentifier".into(), id.into());
            values.insert("CFBundleExecutable".into(), "ChatGPT".into());
            plist::Value::Dictionary(values)
                .to_file_binary(contents.join("Info.plist"))
                .unwrap();
        };
        write_info("test.example");
        assert!(resolve(&bundle).is_none());
        write_info(BUNDLE_ID);
        assert_eq!(resolve(&bundle).as_ref(), Some(&exe));
        assert_eq!(resolve(&exe).as_ref(), Some(&exe));
        let cli = contents.join("Resources/codex-cli/CodexCLI.app/Contents/MacOS/codex");
        fs::create_dir_all(cli.parent().unwrap()).unwrap();
        symlink("/bin/echo", &cli).unwrap();
        assert!(bundled_cli(&exe).is_err());
        fs::remove_file(&cli).unwrap();
        fs::copy(&exe, &cli).unwrap();
        assert_eq!(bundled_cli(&exe).unwrap(), cli);
    }
}
