//! Windows file dialogs and folders for downloads and extensions (the same for every engine).
use windows::core::HSTRING;
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::{CoCreateInstance, CoTaskMemFree, CLSCTX_INPROC_SERVER};
use windows::Win32::UI::Shell::{
    FileOpenDialog, FileSaveDialog, FOLDERID_Downloads, IFileOpenDialog, IFileSaveDialog, IShellItem, SHCreateItemFromParsingName,
    SHGetKnownFolderPath, FOS_FORCEFILESYSTEM, FOS_OVERWRITEPROMPT, FOS_PICKFOLDERS, KF_FLAG_DEFAULT, SIGDN_FILESYSPATH,
};

/// The Windows Downloads folder.
pub fn system_folder() -> Option<String> {
    unsafe {
        let p = SHGetKnownFolderPath(&FOLDERID_Downloads, KF_FLAG_DEFAULT, None).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as *const _));
        s
    }
}

/// The "save as" dialog, starting at `path`. None if the user closed it.
pub fn ask_save_path(owner: Option<HWND>, path: &str) -> Option<String> {
    let p = std::path::Path::new(path);
    unsafe {
        let dlg: IFileSaveDialog = CoCreateInstance(&FileSaveDialog, None, CLSCTX_INPROC_SERVER).ok()?;
        let _ = dlg.SetOptions(dlg.GetOptions().unwrap_or_default() | FOS_OVERWRITEPROMPT | FOS_FORCEFILESYSTEM);
        let _ = dlg.SetTitle(&HSTRING::from("다른 이름으로 저장"));
        if let Some(name) = p.file_name() {
            let _ = dlg.SetFileName(&HSTRING::from(name));
        }
        if let Some(ext) = p.extension() {
            let _ = dlg.SetDefaultExtension(&HSTRING::from(ext));
        }
        if let Some(dir) = p.parent() {
            if let Ok(item) = SHCreateItemFromParsingName::<_, _, IShellItem>(&HSTRING::from(dir.as_os_str()), None) {
                let _ = dlg.SetFolder(&item);
            }
        }
        dlg.Show(owner).ok()?;
        let item = dlg.GetResult().ok()?;
        let s = item.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        let out = s.to_string().ok();
        CoTaskMemFree(Some(s.0 as *const _));
        out
    }
}

/// A folder picker, starting at `start`. None if the user closed it.
pub fn pick_folder(owner: Option<HWND>, start: Option<&str>) -> Option<String> {
    unsafe {
        let dlg: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
        let _ = dlg.SetOptions(dlg.GetOptions().unwrap_or_default() | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM);
        let _ = dlg.SetTitle(&HSTRING::from("다운로드 저장 위치"));
        if let Some(dir) = start {
            if let Ok(item) = SHCreateItemFromParsingName::<_, _, IShellItem>(&HSTRING::from(dir), None) {
                let _ = dlg.SetFolder(&item);
            }
        }
        dlg.Show(owner).ok()?;
        let item = dlg.GetResult().ok()?;
        let s = item.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        let out = s.to_string().ok();
        CoTaskMemFree(Some(s.0 as *const _));
        out
    }
}

/// A file picker for `pattern` (like `*.zip;*.crx`). None if the user closed it.
pub fn pick_file(owner: Option<HWND>, title: &str, pattern: &str) -> Option<String> {
    use windows::core::PCWSTR;
    use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
    unsafe {
        let dlg: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
        let _ = dlg.SetOptions(dlg.GetOptions().unwrap_or_default() | FOS_FORCEFILESYSTEM);
        let (title, pattern) = (HSTRING::from(title), HSTRING::from(pattern));
        let _ = dlg.SetTitle(&title);
        let spec = COMDLG_FILTERSPEC { pszName: PCWSTR(title.as_ptr()), pszSpec: PCWSTR(pattern.as_ptr()) };
        let _ = dlg.SetFileTypes(&[spec]);
        dlg.Show(owner).ok()?;
        let s = dlg.GetResult().ok()?.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        let out = s.to_string().ok();
        CoTaskMemFree(Some(s.0 as *const _));
        out
    }
}

/// Opens Explorer with the file selected.
pub fn show_in_folder(path: &str) {
    use std::os::windows::process::CommandExt;
    let p = std::path::Path::new(path);
    if p.exists() {
        let _ = std::process::Command::new("explorer.exe").raw_arg(format!("/select,\"{path}\"")).spawn();
    } else if let Some(dir) = p.parent() {
        crate::platform::open_folder(Some(dir.to_path_buf()));
    }
}
