//! Persistent settings and the start-up address resolution.
//!
//! The window would normally just open the site's address, but that address is
//! baked into the program: the day the site moves, the program is useless.
//! The address therefore lives in a small JSON file next to the user's other
//! app data instead of in the binary, and several known addresses are probed
//! when the saved one does not answer. Anything else can be typed by hand in
//! the settings window.

use std::net::{TcpStream, ToSocketAddrs};
use std::path::PathBuf;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

/// Name of the value written under the Run key for "start with Windows".
const AUTOSTART_VALUE: &str = "DeepSeek";
const AUTOSTART_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Page opened on start. Editable in the settings window.
    pub home_url: String,
    /// Keep the window in the taskbar or hide it to the tray when minimised.
    pub minimize_to_tray: bool,
    /// Hide to the tray instead of quitting when the close button is used.
    pub close_to_tray: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            home_url: super::DEFAULT_HOME.to_string(),
            minimize_to_tray: false,
            close_to_tray: true,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct SettingsView {
    pub home_url: String,
    pub minimize_to_tray: bool,
    pub close_to_tray: bool,
    pub autostart: bool,
    pub candidates: Vec<String>,
    pub version: String,
    pub name: String,
}

pub fn dir(app: &AppHandle) -> PathBuf {
    app.path()
        .app_config_dir()
        .unwrap_or_else(|_| PathBuf::from("."))
}

fn file(app: &AppHandle) -> PathBuf {
    dir(app).join("settings.json")
}

/// Reads the saved settings, falling back to the defaults on any problem.
/// A broken file must never keep the program from starting.
pub fn load(app: &AppHandle) -> Settings {
    std::fs::read_to_string(file(app))
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

pub fn save(app: &AppHandle, settings: &Settings) -> Result<(), String> {
    let dir = dir(app);
    std::fs::create_dir_all(&dir).map_err(|e| format!("无法创建配置目录：{e}"))?;
    let text = serde_json::to_string_pretty(settings).map_err(|e| e.to_string())?;
    std::fs::write(file(app), text).map_err(|e| format!("无法写入配置文件：{e}"))
}

/// Only keep something that looks like a web address.
pub fn normalize_url(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("地址不能为空".into());
    }
    let with_scheme = if trimmed.contains("://") {
        trimmed.to_string()
    } else {
        format!("https://{trimmed}")
    };
    match with_scheme.parse::<tauri::Url>() {
        Ok(url) if url.scheme() == "http" || url.scheme() == "https" => Ok(with_scheme),
        _ => Err("请输入以 http:// 或 https:// 开头的地址".into()),
    }
}

/// Cheap liveness check: resolve the host and open a TCP connection. Enough to
/// tell "the site moved or the domain died" from "the site is there".
pub fn reachable(url: &str) -> bool {
    let Some((host, port)) = split_host(url) else {
        return false;
    };
    let Ok(addrs) = (host.as_str(), port).to_socket_addrs() else {
        return false;
    };
    let timeout = Duration::from_millis(1500);
    addrs
        .into_iter()
        .any(|addr| TcpStream::connect_timeout(&addr, timeout).is_ok())
}

fn split_host(url: &str) -> Option<(String, u16)> {
    let rest = url.split("://").nth(1).unwrap_or(url);
    let host_port = rest.split(['/', '?', '#']).next()?;
    let mut parts = host_port.split(':');
    let host = parts.next()?.trim().to_string();
    if host.is_empty() {
        return None;
    }
    let port = parts
        .next()
        .and_then(|p| p.parse::<u16>().ok())
        .unwrap_or(if url.starts_with("http://") { 80 } else { 443 });
    Some((host, port))
}

/// Returns an address that answers: the saved one when it is alive, otherwise
/// the first live candidate. `None` means nothing answered, in which case the
/// saved address is kept and the user can fix it in the settings window.
pub fn resolve(saved: &str) -> Option<String> {
    if reachable(saved) {
        return Some(saved.to_string());
    }
    for candidate in super::CANDIDATES {
        if *candidate != saved && reachable(candidate) {
            return Some((*candidate).to_string());
        }
    }
    None
}

#[cfg(windows)]
pub fn set_autostart(enabled: bool) -> Result<(), String> {
    use winreg::enums::{HKEY_CURRENT_USER, KEY_READ, KEY_WRITE};
    use winreg::RegKey;

    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let key = hkcu
        .open_subkey_with_flags(AUTOSTART_KEY, KEY_READ | KEY_WRITE)
        .map_err(|e| format!("无法打开注册表启动项：{e}"))?;
    if enabled {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let value = format!("\"{}\"", exe.display());
        key.set_value(AUTOSTART_VALUE, &value)
            .map_err(|e| format!("无法写入开机启动项：{e}"))
    } else {
        match key.delete_value(AUTOSTART_VALUE) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(format!("无法移除开机启动项：{e}")),
        }
    }
}

#[cfg(windows)]
pub fn autostart_enabled() -> bool {
    use winreg::enums::{HKEY_CURRENT_USER, KEY_READ};
    use winreg::RegKey;

    RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey_with_flags(AUTOSTART_KEY, KEY_READ)
        .and_then(|key| key.get_value::<String, _>(AUTOSTART_VALUE))
        .is_ok()
}

#[cfg(not(windows))]
pub fn set_autostart(_enabled: bool) -> Result<(), String> {
    Err("此平台不支持开机自启动".into())
}

#[cfg(not(windows))]
pub fn autostart_enabled() -> bool {
    false
}
