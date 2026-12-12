//! The built-in app icons (`store::APP_ICONS`): the window and taskbar icon, the icon of the
//! browser's own pages, and on Windows the icon of the app's shortcuts (Start menu, desktop,
//! pinned taskbar) and of its default-browser registration. The exe carries the same icons
//! as resources (app/build.rs), so "Change Icon" on a shortcut also offers them.
use lepton::store::{app_icon_index, APP_ICONS};
use std::cell::{Cell, RefCell};

const PNGS: [&[u8]; APP_ICONS.len()] = [
    include_bytes!("../icons/icon-paper.png"),
    include_bytes!("../icons/icon-dark.png"),
    include_bytes!("../icons/icon-light.png"),
];

thread_local! {
    static CURRENT: Cell<usize> = const { Cell::new(0) };
    static IMAGES: RefCell<Vec<Option<slint::Image>>> = RefCell::new(vec![None; APP_ICONS.len()]);
}

/// The index of the icon in use (resource order in the exe).
pub fn current() -> usize {
    CURRENT.with(Cell::get)
}

/// The icon in use, decoded once.
pub fn image() -> slint::Image {
    let i = current();
    IMAGES.with(|c| {
        c.borrow_mut()[i].get_or_insert_with(|| crate::chrome::decode_icon(PNGS[i]).unwrap_or_default()).clone()
    })
}

/// The icon PNGs as data URLs, for the settings page.
pub fn data_urls() -> Vec<String> {
    PNGS.iter().map(|p| format!("data:image/png;base64,{}", lepton::extensions::base64(p))).collect()
}

/// Switches to the icon named in the settings. True when it changed.
pub fn select(name: &str) -> bool {
    let i = app_icon_index(name);
    CURRENT.with(|c| c.replace(i)) != i
}

/// Points the app's shortcuts and registration at icon `index` of the running exe, off the
/// UI thread. Run when the choice changes, and at every start: an update reinstalls the
/// Start menu shortcut with the default icon, and shortcuts the user made to the old
/// AxNox Browser exe (pinned to the taskbar, on the desktop) are moved to this one.
/// Whether this run uses the real profile (no `--data-dir`): only then are the user's
/// shortcuts and registration touched, so a test copy never takes them over.
static SHELL: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn use_shell(on: bool) {
    SHELL.store(on, std::sync::atomic::Ordering::Relaxed);
}

#[cfg(windows)]
pub fn apply_to_shell(index: usize) {
    if !SHELL.load(std::sync::atomic::Ordering::Relaxed) {
        return;
    }
    std::thread::spawn(move || {
        let Some(exe) = crate::platform::launcher_exe() else { return };
        let n = shell::update_shortcuts(&exe, index as i32);
        crate::default_browser::set_icon(index);
        shell::set_uninstall_icon(&exe, index);
        crate::log::line(&format!("app icon {index}: {n} shortcut(s)"));
    });
}

#[cfg(not(windows))]
pub fn apply_to_shell(_index: usize) {}

#[cfg(windows)]
mod shell {
    use std::path::{Path, PathBuf};
    use windows::core::{Interface, HSTRING, PCWSTR};
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoTaskMemFree, IPersistFile, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, STGM_READWRITE,
    };
    use windows::Win32::System::Registry::{RegGetValueW, RegSetKeyValueW, HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ};
    use windows::Win32::UI::Shell::{
        FOLDERID_Desktop, FOLDERID_Programs, IShellLinkW, SHChangeNotify, SHGetKnownFolderPath, ShellLink, KF_FLAG_DEFAULT,
        SHCNE_UPDATEITEM, SHCNF_PATHW,
    };

    /// The exe before the rename.
    const OLD_EXE: &str = "axnox-browser.exe";
    const UNINSTALL: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\Lepton";

    fn known(id: &windows::core::GUID) -> Option<PathBuf> {
        unsafe {
            let p = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).ok()?;
            let s = p.to_string().ok();
            CoTaskMemFree(Some(p.0 as *const _));
            s.map(PathBuf::from)
        }
    }

    /// Folders that may hold a shortcut to the app.
    fn folders() -> Vec<PathBuf> {
        let mut v: Vec<PathBuf> = [known(&FOLDERID_Programs), known(&FOLDERID_Desktop)].into_iter().flatten().collect();
        if let Some(a) = std::env::var_os("APPDATA") {
            v.push(PathBuf::from(a).join(r"Microsoft\Internet Explorer\Quick Launch\User Pinned\TaskBar"));
        }
        v
    }

    fn same(a: &Path, b: &Path) -> bool {
        a.to_string_lossy().eq_ignore_ascii_case(&b.to_string_lossy())
    }

    /// Sets the icon of every shortcut to `exe` (one level of subfolders deep). Returns how many.
    pub fn update_shortcuts(exe: &Path, index: i32) -> usize {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        let mut files = Vec::new();
        for dir in folders() {
            for e in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
                let p = e.path();
                if p.is_dir() {
                    files.extend(std::fs::read_dir(&p).into_iter().flatten().flatten().map(|e| e.path()));
                } else {
                    files.push(p);
                }
            }
        }
        files.retain(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("lnk")));
        files.into_iter().filter(|lnk| set_icon(lnk, exe, index).unwrap_or(false)).count()
    }

    fn set_icon(lnk: &Path, exe: &Path, index: i32) -> windows::core::Result<bool> {
        unsafe {
            let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
            let file: IPersistFile = link.cast()?;
            let name = HSTRING::from(lnk.as_os_str());
            file.Load(&name, STGM_READWRITE)?;
            let mut target = [0u16; 1024];
            link.GetPath(&mut target, std::ptr::null_mut(), 0)?;
            let end = target.iter().position(|&c| c == 0).unwrap_or(target.len());
            let target = PathBuf::from(String::from_utf16_lossy(&target[..end]));
            // only once the old exe is gone (the Lepton installer removed it)
            let old = target.file_name().is_some_and(|n| n.eq_ignore_ascii_case(OLD_EXE)) && !target.exists();
            if !same(&target, exe) && !old {
                return Ok(false);
            }
            if old {
                // AxNox Browser's exe is gone (the Lepton installer removed it)
                link.SetPath(&HSTRING::from(exe.as_os_str()))?;
                if let Some(dir) = exe.parent() {
                    link.SetWorkingDirectory(&HSTRING::from(dir.as_os_str()))?;
                }
            }
            link.SetIconLocation(&HSTRING::from(exe.as_os_str()), index)?;
            file.Save(&name, true)?;
            SHChangeNotify(SHCNE_UPDATEITEM, SHCNF_PATHW, Some(name.as_ptr() as *const _), None);
            Ok(true)
        }
    }

    /// The icon in "Installed apps", when the installer wrote an entry for this exe.
    pub fn set_uninstall_icon(exe: &Path, index: usize) {
        let key = HSTRING::from(UNINSTALL);
        let value = HSTRING::from("DisplayIcon");
        let mut buf = [0u16; 1024];
        let mut len = (buf.len() * 2) as u32;
        let ok = unsafe {
            RegGetValueW(HKEY_CURRENT_USER, &key, &value, RRF_RT_REG_SZ, None, Some(buf.as_mut_ptr() as *mut _), Some(&mut len))
        };
        if ok.is_err() {
            return;
        }
        let end = buf.iter().position(|&c| c == 0).unwrap_or(0);
        let old = String::from_utf16_lossy(&buf[..end]);
        let path = old.rsplit_once(',').filter(|(_, n)| n.trim().parse::<i32>().is_ok()).map(|(p, _)| p).unwrap_or(&old);
        if !same(Path::new(path.trim_matches('"')), exe) {
            return;
        }
        let data: Vec<u16> = format!("{},{index}", exe.display()).encode_utf16().chain(Some(0)).collect();
        unsafe {
            let _ = RegSetKeyValueW(
                HKEY_CURRENT_USER,
                &key,
                PCWSTR(value.as_ptr()),
                REG_SZ.0,
                Some(data.as_ptr() as *const _),
                (data.len() * 2) as u32,
            );
        }
    }
}
