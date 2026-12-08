use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    process::Command,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use async_trait::async_trait;
use credential_store::CredentialStore;
use plugin_integrations_os::DefaultChainReadiness;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tauri::{
    App, AppHandle, Emitter, Manager, State,
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
};
use tauri_plugin_clipboard_manager::ClipboardExt;
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
    sync::{RwLock, Semaphore},
    time::{Duration, timeout},
};
use uuid::Uuid;

use super::{
    CmdResult, OUTPUT_PREFERENCES_KEY, OutputPreferences, TyporaIntegrationInfo,
    preflight_workflow_target, resolve_default_publish_target, sync_system_default_pipeline,
};
use crate::{AppState, cli};

pub const LOCAL_API_PORT: u16 = 36677;
pub const GLOBAL_SHORTCUT: &str = "CommandOrControl+Shift+U";
const GLOBAL_SHORTCUT_ENABLED_KEY: &str = "integration.global_shortcut_enabled";
const LOCAL_API_CREDENTIAL_KEY: &str = "integration:local-api-token";
const MAX_HEADER_BYTES: usize = 64 * 1024;
const MAX_BODY_BYTES: usize = 32 * 1024 * 1024;
// Auth-before-body: unauthenticated callers never transfer a body at all.
// After the token passes, each POST route still caps its own body size.
const MAX_JSON_BODY_BYTES: usize = 64 * 1024;
const MAX_CONCURRENT_LOCAL_API_CONNECTIONS: usize = 8;
const LOCAL_API_HEADER_READ_TIMEOUT: Duration = Duration::from_secs(10);
const LOCAL_API_BODY_READ_TIMEOUT: Duration = Duration::from_secs(120);

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalApiInfo {
    pub running: bool,
    pub host: String,
    pub port: u16,
    pub base_url: String,
    pub token: String,
    pub upload_endpoint: String,
    pub path_upload_endpoint: String,
    pub security_note: String,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GlobalShortcutInfo {
    pub shortcut: String,
    pub enabled: bool,
    pub registered: bool,
    pub action: String,
    pub note: String,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SystemDiagnosticsView {
    pub status: String,
    pub app_version: String,
    pub data_dir: String,
    pub database_ready: bool,
    pub local_api_running: bool,
    pub storage_count: usize,
    pub enabled_storage_count: usize,
    pub plugin_count: usize,
    pub enabled_plugin_count: usize,
    pub task_count: usize,
    pub active_task_count: usize,
    pub failed_task_count: usize,
    pub default_workflow: Option<String>,
    pub warnings: Vec<String>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WindowsContextMenuInfo {
    pub supported: bool,
    pub installed: bool,
    pub label: String,
    pub command_preview: String,
    pub note: String,
}

#[derive(Debug, Deserialize)]
struct LocalPathUploadRequest {
    paths: Vec<String>,
}

struct HttpHead {
    method: String,
    path: String,
    headers: HashMap<String, String>,
    content_length: u64,
    preamble: Vec<u8>,
}

struct HttpRequest {
    method: String,
    path: String,
    headers: HashMap<String, String>,
    body: Vec<u8>,
}

pub fn load_or_create_local_api_token(credentials: &CredentialStore) -> Result<String, String> {
    if let Ok(token) = credentials.get_json::<String>(LOCAL_API_CREDENTIAL_KEY) {
        if token.len() >= 32 {
            return Ok(token);
        }
    }
    let token = format!("pub_{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple());
    // The local API token is a convenience credential, not a prerequisite for the app to run: it
    // only authenticates the loopback bridge. Persisting it can fail where the OS credential store
    // is unavailable — a Windows service session with no interactive login is the normal case on a
    // disposable CI runner, and the same machine may simply refuse the write. Failing the whole
    // startup for that would turn a missing convenience into a launch crash, so a write failure
    // falls back to a session-scoped token and records the reason instead of propagating it.
    if let Err(error) = credentials.set_json(LOCAL_API_CREDENTIAL_KEY, &token) {
        tracing::warn!(
            %error,
            "local API token could not be persisted; using a session-scoped token instead"
        );
    }
    Ok(token)
}

pub fn start_local_http_api(
    data_dir: PathBuf,
    token: Arc<RwLock<String>>,
    running: Arc<AtomicBool>,
) {
    tauri::async_runtime::spawn(async move {
        let address = format!("127.0.0.1:{LOCAL_API_PORT}");
        let listener = match TcpListener::bind(&address).await {
            Ok(listener) => listener,
            Err(error) => {
                tracing::error!(%error, %address, "local Publisher API failed to bind");
                running.store(false, Ordering::Release);
                return;
            }
        };
        running.store(true, Ordering::Release);
        tracing::info!(%address, "local Publisher API listening");
        let connections = Arc::new(Semaphore::new(MAX_CONCURRENT_LOCAL_API_CONNECTIONS));

        loop {
            let (stream, peer) = match listener.accept().await {
                Ok(value) => value,
                Err(error) => {
                    tracing::warn!(%error, "local Publisher API accept failed");
                    continue;
                }
            };
            if !peer.ip().is_loopback() {
                continue;
            }
            let data_dir = data_dir.clone();
            let token = token.clone();
            let permit = match connections.clone().try_acquire_owned() {
                Ok(permit) => permit,
                Err(_) => {
                    tracing::warn!("local Publisher API at connection cap; dropping connection");
                    continue;
                }
            };
            tauri::async_runtime::spawn(async move {
                if let Err(error) = handle_http_connection(stream, data_dir, token).await {
                    tracing::warn!(%error, "local Publisher API request failed");
                }
                drop(permit);
            });
        }
    });
}

async fn handle_http_connection(
    mut stream: TcpStream,
    data_dir: PathBuf,
    token: Arc<RwLock<String>>,
) -> Result<(), String> {
    // Auth-before-body: only headers are read until the caller has proven itself.
    let head = read_http_head(&mut stream).await?;

    if head.method == "GET" && head.path == "/health" {
        return write_json_response(
            &mut stream,
            200,
            json!({"ok": true, "service": "Multi-cloud Publisher", "api": "v1"}),
        )
        .await;
    }

    if head.method != "POST" {
        return write_json_response(&mut stream, 405, json!({"error": "method_not_allowed"})).await;
    }

    let expected = token.read().await.clone();
    if !head.authorized(&expected) {
        return write_json_response(&mut stream, 401, json!({"error": "unauthorized"})).await;
    }
    let max_body = match head.path.as_str() {
        "/v1/upload-paths" => MAX_JSON_BODY_BYTES,
        "/v1/upload" => MAX_BODY_BYTES,
        _ => 0,
    };
    let body = read_http_body(&mut stream, &head, max_body).await?;
    let request = HttpRequest {
        method: head.method,
        path: head.path,
        headers: head.headers,
        body,
    };

    match request.path.as_str() {
        "/v1/upload-paths" => {
            let payload: LocalPathUploadRequest = serde_json::from_slice(&request.body)
                .map_err(|error| format!("Invalid upload-paths JSON: {error}"))?;
            if payload.paths.is_empty() || payload.paths.len() > 100 {
                return write_json_response(
                    &mut stream,
                    400,
                    json!({"error": "paths must contain 1..100 local image paths"}),
                )
                .await;
            }
            let paths = payload
                .paths
                .into_iter()
                .map(PathBuf::from)
                .collect::<Vec<_>>();
            match cli::upload_with_default_workflow(&data_dir, &paths).await {
                Ok(urls) => {
                    write_json_response(&mut stream, 200, json!({"ok": true, "urls": urls})).await
                }
                Err(error) => {
                    write_json_response(&mut stream, 422, json!({"ok": false, "error": error}))
                        .await
                }
            }
        }
        "/v1/upload" => {
            let file_name = request
                .headers
                .get("x-publisher-filename")
                .cloned()
                .unwrap_or_else(|| "upload.png".to_string());
            let safe_name = sanitize_api_filename(&file_name)?;
            let temp_dir = data_dir.join("http-api-staging");
            tokio::fs::create_dir_all(&temp_dir)
                .await
                .map_err(|error| format!("Cannot create local API staging directory: {error}"))?;
            let temp_path = temp_dir.join(format!("u{}-{safe_name}", Uuid::new_v4().simple()));
            tokio::fs::write(&temp_path, &request.body)
                .await
                .map_err(|error| format!("Cannot stage local API upload: {error}"))?;
            let publish_result =
                cli::upload_with_default_workflow(&data_dir, std::slice::from_ref(&temp_path))
                    .await;
            let _ = tokio::fs::remove_file(&temp_path).await;
            match publish_result {
                Ok(urls) => {
                    write_json_response(&mut stream, 200, json!({"ok": true, "urls": urls})).await
                }
                Err(error) => {
                    write_json_response(&mut stream, 422, json!({"ok": false, "error": error}))
                        .await
                }
            }
        }
        _ => write_json_response(&mut stream, 404, json!({"error": "not_found"})).await,
    }
}

fn sanitize_api_filename(value: &str) -> Result<String, String> {
    let file_name = Path::new(value)
        .file_name()
        .and_then(|value| value.to_str())
        .ok_or_else(|| "X-Publisher-Filename is invalid".to_string())?;
    let sanitized = file_name
        .chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() || matches!(character, '.' | '-' | '_') {
                character
            } else {
                '_'
            }
        })
        .collect::<String>();
    if sanitized.is_empty() || sanitized == "." || sanitized == ".." {
        return Err("X-Publisher-Filename is invalid".into());
    }
    Ok(sanitized)
}

async fn read_http_head(stream: &mut TcpStream) -> Result<HttpHead, String> {
    timeout(LOCAL_API_HEADER_READ_TIMEOUT, read_http_head_inner(stream))
        .await
        .map_err(|_| "HTTP header read timed out".to_string())?
}

async fn read_http_head_inner(stream: &mut TcpStream) -> Result<HttpHead, String> {
    let mut buffer = Vec::<u8>::with_capacity(8192);
    let header_end = loop {
        if buffer.len() > MAX_HEADER_BYTES {
            return Err("HTTP header is too large".into());
        }
        if let Some(index) = find_header_end(&buffer) {
            break index;
        }
        let mut chunk = [0u8; 8192];
        let read = stream
            .read(&mut chunk)
            .await
            .map_err(|error| error.to_string())?;
        if read == 0 {
            return Err("HTTP client closed before headers completed".into());
        }
        buffer.extend_from_slice(&chunk[..read]);
    };

    let header_text = std::str::from_utf8(&buffer[..header_end])
        .map_err(|_| "HTTP headers must be UTF-8/ASCII".to_string())?;
    let mut lines = header_text.split("\r\n");
    let request_line = lines
        .next()
        .ok_or_else(|| "Missing HTTP request line".to_string())?;
    let mut request_parts = request_line.split_whitespace();
    let method = request_parts.next().unwrap_or_default().to_string();
    let raw_path = request_parts.next().unwrap_or_default();
    let path = raw_path.split('?').next().unwrap_or(raw_path).to_string();
    let mut headers = HashMap::new();
    for line in lines {
        let Some((name, value)) = line.split_once(':') else {
            continue;
        };
        headers.insert(name.trim().to_ascii_lowercase(), value.trim().to_string());
    }

    let content_length = headers
        .get("content-length")
        .map(|value| {
            value
                .trim()
                .parse::<u64>()
                .map_err(|_| "Invalid Content-Length".to_string())
        })
        .transpose()?
        .unwrap_or(0);

    Ok(HttpHead {
        method,
        path,
        headers,
        content_length,
        preamble: buffer[header_end + 4..].to_vec(),
    })
}

async fn read_http_body(
    stream: &mut TcpStream,
    head: &HttpHead,
    max_body: usize,
) -> Result<Vec<u8>, String> {
    if head.content_length > max_body as u64 {
        return Err(format!(
            "HTTP request body exceeds the {} byte limit for this caller",
            max_body
        ));
    }
    let want = head.content_length as usize;
    let collect = async {
        let mut body = head.preamble.clone();
        if body.len() > want {
            return Err("more body bytes arrived than Content-Length promised".to_string());
        }
        while body.len() < want {
            let remaining = want - body.len();
            let mut chunk = vec![0u8; remaining.min(8192)];
            let read = stream
                .read(&mut chunk)
                .await
                .map_err(|error| error.to_string())?;
            if read == 0 {
                return Err("HTTP client closed before body completed".into());
            }
            body.extend_from_slice(&chunk[..read]);
        }
        Ok(body)
    };
    timeout(LOCAL_API_BODY_READ_TIMEOUT, collect)
        .await
        .map_err(|_| "HTTP body read timed out".to_string())?
}

impl HttpHead {
    fn authorized(&self, expected: &str) -> bool {
        self.headers
            .get("authorization")
            .is_some_and(|value| value == &format!("Bearer {expected}"))
    }
}

fn find_header_end(buffer: &[u8]) -> Option<usize> {
    buffer.windows(4).position(|window| window == b"\r\n\r\n")
}

async fn write_json_response(
    stream: &mut TcpStream,
    status: u16,
    value: serde_json::Value,
) -> Result<(), String> {
    let body = serde_json::to_vec(&value).map_err(|error| error.to_string())?;
    let reason = match status {
        200 => "OK",
        400 => "Bad Request",
        401 => "Unauthorized",
        404 => "Not Found",
        405 => "Method Not Allowed",
        422 => "Unprocessable Entity",
        _ => "Error",
    };
    let header = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: application/json; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\nCache-Control: no-store\r\n\r\n",
        body.len()
    );
    stream
        .write_all(header.as_bytes())
        .await
        .map_err(|error| error.to_string())?;
    stream
        .write_all(&body)
        .await
        .map_err(|error| error.to_string())?;
    stream.shutdown().await.map_err(|error| error.to_string())
}

pub fn setup_global_shortcut(app: &mut App) -> Result<(), Box<dyn std::error::Error>> {
    let plugin = tauri_plugin_global_shortcut::Builder::new()
        .with_handler(|app, _shortcut, event| {
            if event.state != ShortcutState::Pressed {
                return;
            }
            let app = app.clone();
            tauri::async_runtime::spawn(async move {
                let state = app.state::<AppState>();
                if let Err(error) =
                    publish_clipboard_from_shortcut(&app, state.inner().clone()).await
                {
                    tracing::warn!(%error, "global shortcut upload failed");
                    let _ = app.emit("integration://shortcut-error", error.clone());
                    show_main_window(&app);
                }
            });
        })
        .build();
    app.handle().plugin(plugin)?;
    let enabled = tauri::async_runtime::block_on(async {
        app.state::<AppState>()
            .settings
            .get(GLOBAL_SHORTCUT_ENABLED_KEY)
            .await
            .ok()
            .flatten()
            .and_then(|value| value.as_bool())
            .unwrap_or(true)
    });
    if enabled && !app.global_shortcut().is_registered(GLOBAL_SHORTCUT) {
        app.global_shortcut().register(GLOBAL_SHORTCUT)?;
    }
    Ok(())
}

async fn publish_clipboard_from_shortcut(
    app: &AppHandle,
    state: AppState,
) -> Result<Vec<String>, String> {
    let permit = state
        .upload_semaphore
        .clone()
        .acquire_owned()
        .await
        .map_err(|_| "上传并发控制器已关闭".to_string())?;
    let _permit = permit;

    let clipboard_app = app.clone();
    let (rgba, width, height) =
        tokio::task::spawn_blocking(move || -> Result<(Vec<u8>, u32, u32), String> {
            let image = clipboard_app
                .clipboard()
                .read_image()
                .map_err(|_| "剪贴板中没有可读取的图片".to_string())?;
            Ok((image.rgba().to_vec(), image.width(), image.height()))
        })
        .await
        .map_err(|error| format!("读取剪贴板任务失败: {error}"))??;

    let png = tokio::task::spawn_blocking(move || {
        plugin_image_transform::encode_rgba_png(&rgba, width, height)
            .map_err(|error| error.to_string())
    })
    .await
    .map_err(|error| format!("编码剪贴板图片任务失败: {error}"))??;

    let staging = state.data_dir.join("shortcut-staging");
    tokio::fs::create_dir_all(&staging)
        .await
        .map_err(|error| format!("无法创建快捷上传临时目录: {error}"))?;
    let temp_path = staging.join(format!("shortcut-{}.png", Uuid::new_v4().simple()));
    tokio::fs::write(&temp_path, png)
        .await
        .map_err(|error| format!("无法写入快捷上传临时图片: {error}"))?;
    let result =
        cli::upload_with_default_workflow(&state.data_dir, std::slice::from_ref(&temp_path)).await;
    let _ = tokio::fs::remove_file(&temp_path).await;
    let urls = result?;
    if urls.is_empty() {
        return Err("快捷上传完成但没有返回公网 URL".into());
    }
    let text = urls.join("\n");
    app.clipboard()
        .write_text(text.clone())
        .map_err(|error| format!("图片已上传，但复制链接失败: {error}"))?;
    let _ = app.emit(
        "integration://shortcut-uploaded",
        json!({"urls": urls, "clipboard": text}),
    );
    Ok(urls)
}

/// P2：系统集成逻辑已迁入 `plugin-integrations-os`，命令只做边界转换（ADR 0005）。
/// 宿主能力（全局快捷键、应用数据目录、Local API 运行时）由 `AppIntegrationsHost` 注入插件。
async fn invoke_integration(
    state: &State<'_, AppState>,
    method: &str,
    payload: Value,
) -> CmdResult<Value> {
    let kernel = state.kernel.read().await;
    kernel
        .invoke("integrations-os", method, &payload)
        .await
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub async fn get_global_shortcut_info(state: State<'_, AppState>) -> CmdResult<GlobalShortcutInfo> {
    let value =
        invoke_integration(&state, "integrations.get_global_shortcut_info", Value::Null).await?;
    serde_json::from_value(value).map_err(|error| error.to_string())
}

#[tauri::command]
pub async fn set_global_shortcut_enabled(
    state: State<'_, AppState>,
    enabled: bool,
) -> CmdResult<GlobalShortcutInfo> {
    let payload = json!({ "enabled": enabled });
    let value =
        invoke_integration(&state, "integrations.set_global_shortcut_enabled", payload).await?;
    serde_json::from_value(value).map_err(|error| error.to_string())
}

/// P2：Windows 右键菜单的注册表写入与查询已迁入 `plugin-integrations-os`
/// （纯 `reg.exe`，不依赖 tauri），命令只做边界转换。
#[tauri::command]
pub async fn get_windows_context_menu_info(
    state: State<'_, AppState>,
) -> CmdResult<WindowsContextMenuInfo> {
    let value = invoke_integration(
        &state,
        "integrations.get_windows_context_menu_info",
        Value::Null,
    )
    .await?;
    serde_json::from_value(value).map_err(|error| error.to_string())
}

#[tauri::command]
pub async fn install_windows_context_menu(
    app: AppHandle,
    state: State<'_, AppState>,
) -> CmdResult<WindowsContextMenuInfo> {
    let _ = app;
    let value = invoke_integration(
        &state,
        "integrations.install_windows_context_menu",
        Value::Null,
    )
    .await?;
    serde_json::from_value(value).map_err(|error| error.to_string())
}

#[tauri::command]
pub async fn uninstall_windows_context_menu(
    app: AppHandle,
    state: State<'_, AppState>,
) -> CmdResult<WindowsContextMenuInfo> {
    let _ = app;
    let value = invoke_integration(
        &state,
        "integrations.uninstall_windows_context_menu",
        Value::Null,
    )
    .await?;
    serde_json::from_value(value).map_err(|error| error.to_string())
}

pub fn setup_tray(app: &mut App) -> tauri::Result<()> {
    let open_item = MenuItem::with_id(app, "tray-open", "打开 Publisher", true, None::<&str>)?;
    let quit_item = MenuItem::with_id(app, "tray-quit", "退出", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&open_item, &quit_item])?;
    let mut builder = TrayIconBuilder::with_id("publisher-tray")
        .tooltip("Multi-cloud Publisher")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| {
            if event.id() == "tray-open" {
                show_main_window(app);
            } else if event.id() == "tray-quit" {
                app.exit(0);
            }
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show_main_window(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon().cloned() {
        builder = builder.icon(icon);
    }
    builder.build(app)?;
    Ok(())
}

fn show_main_window(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

#[tauri::command]
pub async fn get_system_diagnostics(
    state: State<'_, AppState>,
) -> CmdResult<SystemDiagnosticsView> {
    // P2：诊断逻辑已迁入 `plugin-diagnostics`，命令只做边界转换（ADR 0005）。
    let kernel = state.kernel.read().await;
    let value = kernel
        .invoke("diagnostics", "diagnostics.get", &serde_json::Value::Null)
        .await
        .map_err(|error| error.to_string())?;
    drop(kernel);
    serde_json::from_value(value).map_err(|error| error.to_string())
}

#[tauri::command]
pub async fn get_local_api_info(state: State<'_, AppState>) -> CmdResult<LocalApiInfo> {
    let value = invoke_integration(&state, "integrations.get_local_api_info", Value::Null).await?;
    serde_json::from_value(value).map_err(|error| error.to_string())
}

#[tauri::command]
pub async fn regenerate_local_api_token(state: State<'_, AppState>) -> CmdResult<LocalApiInfo> {
    let value = invoke_integration(
        &state,
        "integrations.regenerate_local_api_token",
        Value::Null,
    )
    .await?;
    serde_json::from_value(value).map_err(|error| error.to_string())
}

#[tauri::command]
pub async fn get_typora_integration_info(
    state: State<'_, AppState>,
) -> CmdResult<TyporaIntegrationInfo> {
    let value = invoke_integration(
        &state,
        "integrations.get_typora_integration_info",
        Value::Null,
    )
    .await?;
    serde_json::from_value(value).map_err(|error| error.to_string())
}

#[tauri::command]
pub async fn open_typora(state: State<'_, AppState>) -> CmdResult<String> {
    let value = invoke_integration(&state, "integrations.open_typora", Value::Null).await?;
    serde_json::from_value(value).map_err(|error| error.to_string())
}

#[tauri::command]
pub fn open_app_data_dir(app: AppHandle) -> CmdResult<String> {
    let data_dir = app
        .path()
        .app_data_dir()
        .map_err(|error| error.to_string())?;
    std::fs::create_dir_all(&data_dir).map_err(|error| error.to_string())?;
    #[cfg(target_os = "windows")]
    Command::new("explorer")
        .arg(&data_dir)
        .spawn()
        .map_err(|error| error.to_string())?;
    #[cfg(target_os = "macos")]
    Command::new("open")
        .arg(&data_dir)
        .spawn()
        .map_err(|error| error.to_string())?;
    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    Command::new("xdg-open")
        .arg(&data_dir)
        .spawn()
        .map_err(|error| error.to_string())?;
    Ok(data_dir.to_string_lossy().into_owned())
}

/// 内核侧的 `IntegrationsHost` 实现（ADR 0005：插件不接触 `AppHandle`/`AppState`，
/// 宿主能力在构造期注入）。
pub struct AppIntegrationsHost {
    app: AppHandle,
    state: AppState,
}

impl AppIntegrationsHost {
    pub fn new(app: AppHandle, state: AppState) -> Self {
        Self { app, state }
    }
}

#[async_trait]
impl plugin_integrations_os::IntegrationsHost for AppIntegrationsHost {
    fn global_shortcut_registered(&self) -> bool {
        self.app.global_shortcut().is_registered(GLOBAL_SHORTCUT)
    }

    fn register_global_shortcut(&self) -> Result<(), String> {
        self.app
            .global_shortcut()
            .register(GLOBAL_SHORTCUT)
            .map_err(|error| error.to_string())
    }

    fn unregister_global_shortcut(&self) -> Result<(), String> {
        self.app
            .global_shortcut()
            .unregister(GLOBAL_SHORTCUT)
            .map_err(|error| error.to_string())
    }

    fn executable_path(&self) -> Result<PathBuf, String> {
        std::env::current_exe().map_err(|error| error.to_string())
    }

    fn app_data_dir(&self) -> Result<PathBuf, String> {
        self.app
            .path()
            .app_data_dir()
            .map_err(|error| error.to_string())
    }

    async fn local_api_token(&self) -> String {
        self.state.local_api_token.read().await.clone()
    }

    async fn replace_local_api_token(&self, token: String) {
        *self.state.local_api_token.write().await = token;
    }

    fn local_api_running(&self) -> bool {
        self.state.local_api_running.load(Ordering::Acquire)
    }

    async fn default_chain_readiness(&self) -> Result<DefaultChainReadiness, String> {
        if resolve_default_publish_target(&self.state).await?.is_some() {
            sync_system_default_pipeline(&self.state, None).await?;
        }
        let workflows = self
            .state
            .workflows
            .list()
            .await
            .map_err(|error| error.to_string())?;
        let default = workflows.iter().find(|workflow| workflow.is_default);
        match default {
            Some(workflow) => {
                match preflight_workflow_target(&self.state, &workflow.workflow).await {
                    Ok(()) => Ok(DefaultChainReadiness {
                        default_workflow: Some(workflow.workflow.name.clone()),
                        ready: true,
                        message: format!(
                            "默认上传链“{}”已就绪，Typora 可直接调用。",
                            workflow.workflow.name
                        ),
                    }),
                    Err(error) => Ok(DefaultChainReadiness {
                        default_workflow: Some(workflow.workflow.name.clone()),
                        ready: false,
                        message: format!("默认上传链尚未就绪：{error}"),
                    }),
                }
            }
            None => Ok(DefaultChainReadiness {
                default_workflow: None,
                ready: false,
                message: "还没有可用的默认上传链。请先连接一个云端存储。".into(),
            }),
        }
    }
}

#[tauri::command]
pub async fn get_output_preferences(state: State<'_, AppState>) -> CmdResult<OutputPreferences> {
    let value = state
        .settings
        .get(OUTPUT_PREFERENCES_KEY)
        .await
        .map_err(|error| error.to_string())?;
    match value {
        Some(value) => serde_json::from_value(value).map_err(|error| error.to_string()),
        None => Ok(OutputPreferences::default()),
    }
}

#[tauri::command]
pub async fn save_output_preferences(
    state: State<'_, AppState>,
    preferences: OutputPreferences,
) -> CmdResult<OutputPreferences> {
    if !matches!(
        preferences.default_format.as_str(),
        "url" | "markdown" | "html" | "bbcode" | "custom"
    ) {
        return Err("Unsupported output format".into());
    }
    if preferences.default_format == "custom" && !preferences.custom_template.contains("{url}") {
        return Err("Custom output template must contain {url}".into());
    }
    if !matches!(
        preferences.image_format.as_str(),
        "original" | "jpeg" | "png" | "webp"
    ) {
        return Err("Unsupported image format".into());
    }
    let value = serde_json::to_value(&preferences).map_err(|error| error.to_string())?;
    state
        .settings
        .set(OUTPUT_PREFERENCES_KEY, &value)
        .await
        .map_err(|error| error.to_string())?;
    Ok(preferences)
}

pub async fn default_chain_image_format(
    settings: &persistence_sqlite::SettingsRepository,
) -> String {
    // Single mapping from the stored preference to the Convert step. Anything unrecognized
    // (including a hand-edited row or a read failure) falls back to webp - the pre-existing
    // shipped behavior - never to an empty pipeline.
    let format = settings
        .get(OUTPUT_PREFERENCES_KEY)
        .await
        .ok()
        .flatten()
        .and_then(|value| {
            value
                .get("imageFormat")
                .and_then(serde_json::Value::as_str)
                .map(|format| format.to_string())
        });
    match format.as_deref() {
        Some(f @ ("original" | "jpeg" | "png" | "webp")) => f.to_string(),
        _ => "webp".to_string(),
    }
}
