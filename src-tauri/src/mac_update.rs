//! The updater moves the running bundle into a temporary directory, then
//! renames the verified replacement into place. Both moves need one writable
//! filesystem. Checking for updates remains useful even on a read-only volume.
use objc2::rc::autoreleasepool;
use objc2_app_kit::NSWorkspace;
use objc2_foundation::{NSString, NSURL};
use std::{
    ffi::CString,
    fs, io,
    os::unix::{ffi::OsStrExt, fs::MetadataExt},
    path::Path,
};

#[derive(Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Location {
    Ready,
    ReadOnly,
    OtherVolume,
    Unknown,
}

pub(crate) fn bundle(exe: &Path) -> Option<&Path> {
    let app = exe.ancestors().nth(3)?;
    (app.extension()? == "app" && exe.parent()? == app.join("Contents/MacOS")).then_some(app)
}

fn read_only(path: &Path) -> io::Result<bool> {
    let path = CString::new(path.as_os_str().as_bytes())?;
    let mut fs = std::mem::MaybeUninit::<libc::statfs>::uninit();
    // SAFETY: statfs receives a NUL-terminated path and initializes fs on success.
    if unsafe { libc::statfs(path.as_ptr(), fs.as_mut_ptr()) } != 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(unsafe { fs.assume_init() }.f_flags & libc::MNT_RDONLY as u32 != 0)
}

fn inspect(app: &Path, temp: &Path) -> io::Result<Location> {
    if app.iter().any(|part| part == "AppTranslocation") || read_only(app)? {
        return Ok(Location::ReadOnly);
    }
    if fs::metadata(app)?.dev() != fs::metadata(temp)?.dev() {
        return Ok(Location::OtherVolume);
    }
    Ok(Location::Ready)
}

#[tauri::command]
pub(crate) fn mac_update_location() -> Location {
    std::env::current_exe()
        .ok()
        .and_then(|exe| inspect(bundle(&exe)?, &std::env::temp_dir()).ok())
        .unwrap_or(Location::Unknown)
}

// The webview may request only the Applications folder or a specific Guard
// release. Never open an arbitrary URL or path supplied by update metadata.
#[tauri::command]
pub(crate) fn open_mac_install_help(version: Option<String>) -> Result<(), &'static str> {
    autoreleasepool(|_| {
        let url = if let Some(version) = version {
            let mut parts = version.split('.');
            if version.len() > 32
                || !(0..3).all(|_| {
                    parts
                        .next()
                        .is_some_and(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
                })
                || parts.next().is_some()
            {
                return Err("无法识别版本号，请重新检查更新。");
            }
            NSURL::URLWithString(&NSString::from_str(&format!(
                "https://github.com/Hessel2333/codex-guard/releases/tag/v{version}-macos"
            )))
        } else {
            NSURL::from_directory_path("/Applications")
        };
        if url.is_some_and(|url| NSWorkspace::sharedWorkspace().openURL(&url)) {
            Ok(())
        } else {
            Err("无法打开，请在访达中打开「应用程序」。")
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_packaged_guard_can_update() {
        assert_eq!(
            bundle(Path::new(
                "/Applications/Codex Guard.app/Contents/MacOS/codex-guard"
            )),
            Some(Path::new("/Applications/Codex Guard.app"))
        );
        assert!(bundle(Path::new("/tmp/target/debug/codex-guard")).is_none());
        assert!(bundle(Path::new("/tmp/Guard.app/other/MacOS/codex-guard")).is_none());
    }

    #[test]
    fn translocated_app_cannot_be_replaced_even_if_original_is_writable() {
        let app = Path::new("/private/var/folders/x/T/AppTranslocation/id/d/Codex Guard.app");
        assert_eq!(inspect(app, Path::new("/tmp")).unwrap(), Location::ReadOnly);
    }

    #[test]
    fn ordinary_install_on_temp_volume_supports_update() {
        let root = tempfile::tempdir().unwrap();
        let app = root.path().join("Codex Guard.app");
        fs::create_dir(&app).unwrap();
        assert_eq!(inspect(&app, root.path()).unwrap(), Location::Ready);
        assert!(inspect(&app.join("missing"), root.path()).is_err());
    }

    #[test]
    fn install_helpers_reject_paths_and_untrusted_urls() {
        for invalid in [
            "",
            "0.5",
            "0..5",
            "0.5.5.5",
            "../app",
            "0.5.5?x",
            "https://example.org",
        ] {
            assert!(open_mac_install_help(Some(invalid.into())).is_err());
        }
    }
}
