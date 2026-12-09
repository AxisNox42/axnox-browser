//! "Default browser": registers the app with Windows (per user, HKCU) as a browser that can
//! open http/https links and .html files, and asks whether it is the current default.
//! Windows does not let an app make itself the default; the user picks it in Settings,
//! which `open_settings` opens on this app's page.
use windows::core::{HSTRING, PCWSTR};
use windows::Win32::System::Com::{CoCreateInstance, CoTaskMemFree, CLSCTX_INPROC_SERVER};
use windows::Win32::System::Registry::{RegDeleteTreeW, RegSetKeyValueW, HKEY_CURRENT_USER, REG_SZ};
use windows::Win32::UI::Shell::{
    ApplicationAssociationRegistration, IApplicationAssociationRegistration, ShellExecuteW, SHChangeNotify, AL_EFFECTIVE,
    AT_URLPROTOCOL, SHCNE_ASSOCCHANGED, SHCNF_IDLIST,
};
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

/// The name Windows shows in Settings > Default apps.
pub const APP: &str = "AxNox Browser";
const CLIENT: &str = r"Software\Clients\StartMenuInternet\AxNox Browser";
const URL_PROGID: &str = "AxNoxBrowserURL";
const HTML_PROGID: &str = "AxNoxBrowserHTML";
const FILE_TYPES: [&str; 5] = [".htm", ".html", ".shtml", ".xht", ".xhtml"];
const URL_TYPES: [&str; 2] = ["http", "https"];

fn set(key: &str, name: Option<&str>, value: &str) -> Result<(), String> {
    let data: Vec<u16> = value.encode_utf16().chain(Some(0)).collect();
    let name = name.map(HSTRING::from);
    let err = unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            &HSTRING::from(key),
            name.as_ref().map(|n| PCWSTR(n.as_ptr())).unwrap_or(PCWSTR::null()),
            REG_SZ.0,
            Some(data.as_ptr() as *const _),
            (data.len() * 2) as u32,
        )
    };
    if err.is_ok() { Ok(()) } else { Err(format!("레지스트리에 쓰지 못했습니다 ({key}: {})", err.0)) }
}

/// Writes (or refreshes) the registration for the running exe.
pub fn register() -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let exe = exe.display().to_string();
    let open = format!("\"{exe}\" \"%1\"");
    let icon = format!("{exe},0");
    for (progid, desc) in [(URL_PROGID, "AxNox Browser URL"), (HTML_PROGID, "AxNox Browser HTML 문서")] {
        let k = format!(r"Software\Classes\{progid}");
        set(&k, None, desc)?;
        set(&format!(r"{k}\DefaultIcon"), None, &icon)?;
        set(&format!(r"{k}\shell\open\command"), None, &open)?;
        set(&format!(r"{k}\Application"), Some("ApplicationName"), APP)?;
        set(&format!(r"{k}\Application"), Some("ApplicationIcon"), &icon)?;
    }
    set(CLIENT, None, APP)?;
    set(&format!(r"{CLIENT}\DefaultIcon"), None, &icon)?;
    set(&format!(r"{CLIENT}\shell\open\command"), None, &format!("\"{exe}\""))?;
    let cap = format!(r"{CLIENT}\Capabilities");
    set(&cap, Some("ApplicationName"), APP)?;
    set(&cap, Some("ApplicationIcon"), &icon)?;
    set(&cap, Some("ApplicationDescription"), "가볍고 마음대로 꾸미는 브라우저")?;
    set(&format!(r"{cap}\StartMenu"), Some("StartMenuInternet"), APP)?;
    for t in URL_TYPES {
        set(&format!(r"{cap}\URLAssociations"), Some(t), URL_PROGID)?;
    }
    for t in FILE_TYPES {
        set(&format!(r"{cap}\FileAssociations"), Some(t), HTML_PROGID)?;
        // also offered in "Open with" for these files
        set(&format!(r"Software\Classes\{t}\OpenWithProgids"), Some(HTML_PROGID), "")?;
    }
    set(r"Software\RegisteredApplications", Some(APP), &cap)?;
    unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None) };
    Ok(())
}

/// Removes the registration (`--unregister`, run by the uninstaller).
pub fn unregister() {
    unsafe {
        let _ = windows::Win32::System::Registry::RegDeleteKeyValueW(
            HKEY_CURRENT_USER,
            &HSTRING::from(r"Software\RegisteredApplications"),
            &HSTRING::from(APP),
        );
        for t in FILE_TYPES {
            let _ = windows::Win32::System::Registry::RegDeleteKeyValueW(
                HKEY_CURRENT_USER,
                &HSTRING::from(format!(r"Software\Classes\{t}\OpenWithProgids")),
                &HSTRING::from(HTML_PROGID),
            );
        }
        let _ = RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(CLIENT));
        let _ = RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(format!(r"Software\Classes\{URL_PROGID}")));
        let _ = RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(format!(r"Software\Classes\{HTML_PROGID}")));
        SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None);
    }
}

/// True when https links open in this app (what people mean by "default browser").
pub fn is_default() -> bool {
    unsafe {
        let Ok(reg) = CoCreateInstance::<_, IApplicationAssociationRegistration>(
            &ApplicationAssociationRegistration,
            None,
            CLSCTX_INPROC_SERVER,
        ) else {
            return false;
        };
        let Ok(p) = reg.QueryCurrentDefault(&HSTRING::from("https"), AT_URLPROTOCOL, AL_EFFECTIVE) else { return false };
        let id = p.to_string().unwrap_or_default();
        CoTaskMemFree(Some(p.0 as *const _));
        id.eq_ignore_ascii_case(URL_PROGID)
    }
}

/// Settings > Apps > Default apps, on this app's page (Windows 11; older builds show the list).
pub fn open_settings() {
    let uri = format!("ms-settings:defaultapps?registeredAppUser={}", APP.replace(' ', "%20"));
    unsafe {
        ShellExecuteW(None, &HSTRING::from("open"), &HSTRING::from(uri), PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL);
    }
}
