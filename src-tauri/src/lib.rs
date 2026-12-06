mod settings;

use std::path::Path;
use std::sync::{Mutex, OnceLock};

use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder};

const APP_TITLE: &str = "DeepSeek";
/// Where the program goes on a fresh install. The address actually opened is
/// read from the settings file, so a site move never bricks the program.
const DEFAULT_HOME: &str = "https://chat.deepseek.com/";
/// Probed in order when the saved address stops answering.
const CANDIDATES: &[&str] = &[
    "https://chat.deepseek.com/",
    "https://www.deepseek.com/",
    "https://deepseek.com/",
];
/// This machine's security software kills Chromium sandboxed child processes,
/// which leaves the page blank and the window unclosable. Verified fix.
///
/// The throttling switches keep the page alive: Chromium slows timers down and
/// stops painting a window it believes is hidden or covered by another one,
/// which makes a chat stream or typing indicator look frozen.
const BROWSER_ARGS: &str = concat!(
    "--no-sandbox --disable-gpu-sandbox ",
    "--disable-background-timer-throttling ",
    "--disable-backgrounding-occluded-windows ",
    "--disable-renderer-backgrounding ",
    "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection,",
    "CalculateNativeWinOcclusion,IntensiveWakeUpThrottling"
);

/// Script injected into every document (including the remote DeepSeek page).
/// It takes over the hidden `<input type="file">` click and routes it to the
/// native Tauri file dialog, then feeds the chosen files back into the page.
const INIT_SCRIPT: &str = r#"
(function () {
  if (window.__dsFileBridge) return;
  window.__dsFileBridge = true;

  var internals = window.__TAURI_INTERNALS__;
  if (!internals || typeof internals.invoke !== 'function') return;
  var invoke = function (cmd, args) { return internals.invoke(cmd, args); };

  function b64ToBytes(b64) {
    var bin = atob(b64);
    var arr = new Uint8Array(bin.length);
    for (var i = 0; i < bin.length; i++) arr[i] = bin.charCodeAt(i);
    return arr;
  }

  function inject(paths, input) {
    return invoke('read_files', { paths: paths }).then(function (files) {
      var dt = new DataTransfer();
      for (var i = 0; i < files.length; i++) {
        var f = files[i];
        dt.items.add(new File([b64ToBytes(f.data)], f.name, { type: f.mime }));
      }
      input.files = dt.files;
      input.dispatchEvent(new Event('change', { bubbles: true }));
      return files.length;
    });
  }

  var origClick = HTMLInputElement.prototype.click;
  HTMLInputElement.prototype.click = function () {
    var input = this;
    if (this.type !== 'file') return origClick.call(this);
    invoke('plugin:dialog|open', {
      options: {
        multiple: !!input.multiple,
        directory: false,
        title: '选择要上传的文件'
      }
    }).then(function (sel) {
      var list = Array.isArray(sel) ? sel : (sel ? [sel] : []);
      if (!list.length) return null;
      return inject(list, input);
    }).catch(function (e) {
      console.error('[deepseek-picker]', e);
    });
    return undefined;
  };

  // Test hook: lets diagnostics feed explicit paths through the same pipeline.
  window.__dsInjectFiles = function (paths) {
    var input = document.querySelector('input[type=file]');
    return input ? inject(paths, input) : Promise.reject('no file input in page');
  };
})();
"#;

/// The page keeps its own `document.title` (conversation name, live status); a
/// browser tab shows it and so does the taskbar. A webview window has its own
/// native title the page cannot reach, so the title string is mirrored onto
/// the window to match what a browser tab would show.
const TITLE_SYNC_SCRIPT: &str = r#"
(() => {
  if (window.__dsTitleSync) { return; }
  window.__dsTitleSync = true;
  let last = '';
  const push = () => {
    const title = (document.title || '').trim();
    if (!title || title === last) { return; }
    last = title;
    try {
      const bridge = window.__TAURI_INTERNALS__;
      if (bridge && bridge.invoke) {
        bridge.invoke('sync_title', { title: title });
      }
    } catch (error) { /* a failed title update must never break the page */ }
  };
  const start = () => {
    push();
    try {
      new MutationObserver(push).observe(document.head || document.documentElement, {
        childList: true, subtree: true, characterData: true,
      });
    } catch (error) {}
    setInterval(push, 700);
  };
  if (document.readyState === 'loading') {
    document.addEventListener('DOMContentLoaded', start, { once: true });
  } else {
    start();
  }
})();
"#;

static CURRENT: OnceLock<Mutex<settings::Settings>> = OnceLock::new();

/// The settings window does not load the page from the bundled asset protocol
/// (a window created after start-up did not navigate there), so the page is
/// compiled in and served by this process on its own scheme instead.
const SETTINGS_HTML: &str = include_str!("../../dist/settings.html");
const SETTINGS_SCHEME: &str = "dsset";
const SETTINGS_URL: &str = "http://dsset.localhost/settings";

fn current() -> settings::Settings {
    CURRENT
        .get()
        .map(|lock| lock.lock().map(|s| s.clone()).unwrap_or_default())
        .unwrap_or_default()
}

fn store(next: settings::Settings) {
    match CURRENT.get() {
        Some(lock) => {
            if let Ok(mut guard) = lock.lock() {
                *guard = next;
            }
        }
        None => {
            let _ = CURRENT.set(Mutex::new(next));
        }
    }
}

fn show_window(app: &AppHandle, label: &str) {
    if let Some(window) = app.get_webview_window(label) {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

fn open_settings(app: &AppHandle) {
    // The window is created together with the main window and kept hidden; a
    // webview created after start-up does not navigate.
    show_window(app, "settings");
}

fn build_tray(app: &AppHandle) -> tauri::Result<()> {
    let show = MenuItem::with_id(app, "show", "显示主窗口", true, None::<&str>)?;
    let settings = MenuItem::with_id(app, "settings", "地址与行为设置", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "退出", true, None::<&str>)?;
    let separator = PredefinedMenuItem::separator(app)?;
    let menu = Menu::with_items(app, &[&show, &settings, &separator, &quit])?;

    let mut builder = TrayIconBuilder::with_id("main-tray")
        .tooltip(APP_TITLE)
        .menu(&menu)
        // Left click opens the window, the menu stays on the right button.
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "show" => show_window(app, "main"),
            "settings" => open_settings(app),
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show_window(tray.app_handle(), "main");
            }
        });
    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }
    builder.build(app)?;
    Ok(())
}

fn guess_mime(name: &str) -> &'static str {
    let ext = Path::new(name)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    match ext.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "bmp" => "image/bmp",
        "svg" => "image/svg+xml",
        "ico" => "image/x-icon",
        "pdf" => "application/pdf",
        "txt" => "text/plain",
        "md" => "text/markdown",
        "json" => "application/json",
        "csv" => "text/csv",
        "html" | "htm" => "text/html",
        "js" | "mjs" => "text/javascript",
        "ts" => "text/plain",
        "css" => "text/css",
        "xml" => "application/xml",
        "yaml" | "yml" => "text/yaml",
        "py" => "text/x-python",
        "java" => "text/x-java-source",
        "c" | "h" => "text/x-c",
        "cpp" | "cc" | "hpp" => "text/x-c++",
        "rs" => "text/x-rust",
        "go" => "text/x-go",
        "doc" => "application/msword",
        "docx" => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        "xls" => "application/vnd.ms-excel",
        "xlsx" => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        "ppt" => "application/vnd.ms-powerpoint",
        "pptx" => "application/vnd.openxmlformats-officedocument.presentationml.presentation",
        "zip" => "application/zip",
        _ => "application/octet-stream",
    }
}

#[derive(serde::Serialize)]
struct FilePayload {
    name: String,
    mime: String,
    data: String,
}

#[tauri::command]
fn read_files(paths: Vec<String>) -> Result<Vec<FilePayload>, String> {
    use base64::Engine;
    let mut out = Vec::new();
    for p in paths {
        let path = Path::new(&p);
        let meta = std::fs::metadata(path).map_err(|e| format!("{p}: {e}"))?;
        if meta.len() > 200 * 1024 * 1024 {
            return Err(format!("文件过大（超过 200MB）：{p}"));
        }
        let bytes = std::fs::read(path).map_err(|e| format!("{p}: {e}"))?;
        let name = path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("file")
            .to_string();
        let mime = guess_mime(&name).to_string();
        let data = base64::engine::general_purpose::STANDARD.encode(&bytes);
        out.push(FilePayload { name, mime, data });
    }
    Ok(out)
}

#[tauri::command]
fn app_info() -> AppInfo {
    AppInfo {
        name: APP_TITLE.into(),
        publisher: "Chinax-c".into(),
        version: env!("CARGO_PKG_VERSION").into(),
    }
}

#[derive(serde::Serialize)]
struct AppInfo {
    name: String,
    publisher: String,
    version: String,
}

/// Mirrors the page title onto the native window so the taskbar button carries
/// the title the site keeps in `document.title`.
#[tauri::command]
fn sync_title(window: tauri::WebviewWindow, title: String) {
    let trimmed = title.trim();
    if trimmed.is_empty() {
        return;
    }
    let clipped: String = trimmed.chars().take(120).collect();
    let _ = window.set_title(&clipped);
}

#[tauri::command]
fn get_settings() -> settings::SettingsView {
    let saved = current();
    settings::SettingsView {
        home_url: saved.home_url,
        minimize_to_tray: saved.minimize_to_tray,
        close_to_tray: saved.close_to_tray,
        autostart: settings::autostart_enabled(),
        candidates: CANDIDATES.iter().map(|c| c.to_string()).collect(),
        version: env!("CARGO_PKG_VERSION").into(),
        name: APP_TITLE.into(),
    }
}

#[tauri::command]
fn save_settings(
    app: AppHandle,
    home_url: String,
    minimize_to_tray: bool,
    close_to_tray: bool,
    autostart: bool,
) -> Result<String, String> {
    let url = settings::normalize_url(&home_url)?;
    let previous = current().home_url;
    let next = settings::Settings {
        home_url: url.clone(),
        minimize_to_tray,
        close_to_tray,
    };
    settings::save(&app, &next)?;
    store(next);
    settings::set_autostart(autostart)?;
    // Follow the new address immediately instead of waiting for a restart.
    if url != previous {
        goto_main(&app, &url);
    }
    Ok(url)
}

#[tauri::command]
fn open_settings_window(app: AppHandle) {
    open_settings(&app);
}

/// Re-checks the saved address and moves to a live candidate when it is gone.
#[tauri::command]
fn recheck_address(app: AppHandle) -> Option<String> {
    let saved = current().home_url;
    let resolved = settings::resolve(&saved)?;
    if resolved == saved {
        return None;
    }
    apply_home(&app, &resolved);
    Some(resolved)
}

/// Sends the main window to `url` through the page itself: `navigate()` from
/// a worker thread did nothing, while an eval inside the page always does.
fn goto_main(app: &AppHandle, url: &str) {
    if let Some(window) = app.get_webview_window("main") {
        let encoded = serde_json::to_string(url).unwrap_or_else(|_| "\"\"".into());
        let _ = window.eval(&format!("location.replace({encoded});"));
    }
}

fn apply_home(app: &AppHandle, url: &str) {
    let next = settings::Settings {
        home_url: url.to_string(),
        ..current()
    };
    settings::save(app, &next).ok();
    store(next);
    goto_main(app, url);
}

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .register_uri_scheme_protocol(SETTINGS_SCHEME, |_ctx, _request| {
            let body: &'static [u8] = SETTINGS_HTML.as_bytes();
            tauri::http::Response::builder()
                .header("Content-Type", "text/html; charset=utf-8")
                .header("Cache-Control", "no-store")
                .body(std::borrow::Cow::Borrowed(body))
                .expect("valid settings response")
        })
        .invoke_handler(tauri::generate_handler![
            app_info,
            read_files,
            sync_title,
            get_settings,
            save_settings,
            open_settings_window,
            recheck_address
        ])
        .setup(|app| {
            let saved = settings::load(app.handle());
            store(saved.clone());

            let url: tauri::Url = saved
                .home_url
                .parse()
                .unwrap_or_else(|_| DEFAULT_HOME.parse().expect("default address is valid"));
            WebviewWindowBuilder::new(app, "main", WebviewUrl::External(url))
                .title(APP_TITLE)
                .inner_size(1200.0, 820.0)
                .min_inner_size(640.0, 480.0)
                .center()
                .additional_browser_args(BROWSER_ARGS)
                .initialization_script(INIT_SCRIPT)
                .initialization_script(TITLE_SYNC_SCRIPT)
                .build()?;

            if let Err(e) = build_tray(app.handle()) {
                eprintln!("tray icon unavailable: {e}");
            }
            // The settings window is created up front and kept hidden; a
            // webview created later in the run loop does not navigate.
            if let Ok(url) = SETTINGS_URL.parse() {
                if let Err(e) = WebviewWindowBuilder::new(app, "settings", WebviewUrl::External(url))
                    .title(format!("设置 - {APP_TITLE}"))
                    .inner_size(560.0, 660.0)
                    .resizable(false)
                    .center()
                    .visible(false)
                    // Same user data folder: identical browser arguments.
                    .additional_browser_args(BROWSER_ARGS)
                    .build()
                {
                    eprintln!("failed to create settings window: {e}");
                }
            }

            // A dead address must not leave a blank window: probe the known
            // addresses in the background and switch over if one answers.
            let handle = app.handle().clone();
            let saved_url = saved.home_url.clone();
            std::thread::spawn(move || {
                let Some(live) = settings::resolve(&saved_url) else {
                    return;
                };
                if live == saved_url {
                    return;
                }
                apply_home(&handle, &live);
            });
            Ok(())
        })
        .on_window_event(|window, event| match event {
            tauri::WindowEvent::ThemeChanged(_) => {
                // Follow the system theme: reload so DeepSeek re-reads
                // prefers-color-scheme after a light/dark switch.
                if let Some(webview) = window.get_webview_window("main") {
                    let _ = webview.eval("location.reload();");
                }
            }
            tauri::WindowEvent::CloseRequested { api, .. } => {
                // The main window follows the user's choice; the settings
                // window is only hidden so it can be reopened.
                match window.label() {
                    "main" => {
                        if current().close_to_tray {
                            api.prevent_close();
                            let _ = window.hide();
                        }
                    }
                    "settings" => {
                        api.prevent_close();
                        let _ = window.hide();
                    }
                    _ => {}
                }
            }
            tauri::WindowEvent::Resized(_) => {
                if window.label() == "main"
                    && current().minimize_to_tray
                    && window.is_minimized().unwrap_or(false)
                {
                    let _ = window.hide();
                }
            }
            _ => {}
        })
        .run(tauri::generate_context!())
        .expect("failed to start DeepSeek");
}
