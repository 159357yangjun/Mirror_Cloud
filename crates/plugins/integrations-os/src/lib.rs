//! `integrations-os` 内置插件：全局快捷键、Windows 右键菜单、Local HTTP API 与 Typora。
//!
//! 迁移自 `apps/desktop/src-tauri/src/commands/integrations.rs` 中的 9 条命令
//! （`get_global_shortcut_info` … `open_typora`）。
//!
//! ## 插件拥有什么
//!
//! - 设置键与呈现文案：开关持久化、提示语、命令预览；
//! - Windows 右键菜单的注册表写入与查询（纯 `reg.exe`，不依赖 tauri）；
//! - Local API 的令牌格式与视图组装；
//! - Typora 启动候选路径探测。
//!
//! ## 宿主保留什么（经 [`IntegrationsHost`] 注入）
//!
//! 真正的系统能力仍在宿主：全局快捷键注册表、`AppHandle` 提供的应用数据目录与可执行文件路径、
//! Local API 运行时状态、以及默认上传链的可用性预检。插件只做策略与呈现，
//! 因此本 crate 不依赖 tauri，可在无 UI 环境测试。

use std::path::{Path, PathBuf};
use std::process::Command;

use async_trait::async_trait;
use credential_store::CredentialStore;
use kernel_api::{
    BuiltinPlugin, Capability, Contribution, ContributionPoint, InvokeErrorCode, PluginFailure,
    PluginId, PluginKind, PluginManifestV2,
};
use persistence_sqlite::SettingsRepository;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// 插件 id（与 `crates/kernel/src/builtin.rs` 装配表一致）。
pub const PLUGIN_ID: &str = "integrations-os";

/// 全局快捷键（宿主与插件共用同一常量，避免两处字面量漂移）。
pub const GLOBAL_SHORTCUT: &str = "CommandOrControl+Shift+U";

/// 全局快捷键开关的设置键。
pub const GLOBAL_SHORTCUT_ENABLED_KEY: &str = "integration.global_shortcut_enabled";

/// Windows 资源管理器右键菜单的注册表键（当前用户 HKCU）。
pub const WINDOWS_CONTEXT_MENU_KEY: &str =
    r"HKCU\Software\Classes\SystemFileAssociations\image\shell\MultiCloudPublisher";

/// Local HTTP API 的凭据引用名。
pub const LOCAL_API_CREDENTIAL_KEY: &str = "integration:local-api-token";

/// Local HTTP API 固定端口（宿主服务器与插件视图共用）。
pub const LOCAL_API_PORT: u16 = 36677;

/// 插件清单：与 `crates/kernel/src/builtin.rs` 中的装配条目一致。
pub fn manifest() -> PluginManifestV2 {
    PluginManifestV2 {
        api_version: kernel_api::MANIFEST_API_VERSION,
        schema_version: kernel_api::MANIFEST_SCHEMA_VERSION,
        id: PluginId::new(PLUGIN_ID).expect("static plugin id is valid"),
        name: "系统集成".into(),
        version: "2.0.0-dev.1".into(),
        description: "Typora、全局快捷键、右键菜单与 Local HTTP API。".into(),
        kind: PluginKind::Native,
        permissions: vec![Capability::FsPaths],
        default_enabled: true,
        contributes: vec![Contribution {
            point: ContributionPoint::TrayItem,
            id: "tray.integrations".into(),
            label: Some("系统集成".into()),
            description: None,
            order: Some(90),
            icon: Some("Plug".into()),
        }],
        settings_schema: None,
    }
}

/// 默认上传链的就绪情况（宿主预检后交回，插件只负责呈现）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DefaultChainReadiness {
    /// 默认工作流名称；`None` 表示还没有可用的默认上传链。
    pub default_workflow: Option<String>,
    /// 目标是否预检通过。
    pub ready: bool,
    /// 面向用户的说明。
    pub message: String,
}

/// 宿主侧系统能力。插件不直接持有 `AppHandle`/`AppState`，一律经此 trait 取得。
#[async_trait]
pub trait IntegrationsHost: Send + Sync {
    /// 当前进程是否已注册全局快捷键。
    fn global_shortcut_registered(&self) -> bool;
    /// 注册全局快捷键；失败时返回面向用户的错误。
    fn register_global_shortcut(&self) -> Result<(), String>;
    /// 注销全局快捷键；失败时返回面向用户的错误。
    fn unregister_global_shortcut(&self) -> Result<(), String>;
    /// 当前可执行文件路径（用于右键菜单命令与 Typora 命令预览）。
    fn executable_path(&self) -> Result<PathBuf, String>;
    /// 应用数据目录。
    fn app_data_dir(&self) -> Result<PathBuf, String>;
    /// 当前 Local API 令牌。
    async fn local_api_token(&self) -> String;
    /// 替换 Local API 令牌（宿主持有的内存副本）。
    async fn replace_local_api_token(&self, token: String);
    /// Local API 服务器是否在监听。
    fn local_api_running(&self) -> bool;
    /// 默认上传链预检（宿主持有仓储与 provider 注册表）。
    async fn default_chain_readiness(&self) -> Result<DefaultChainReadiness, String>;
}

/// Local HTTP API 视图。
#[derive(Debug, Clone, Serialize, Deserialize)]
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

/// 全局快捷键视图。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GlobalShortcutInfo {
    pub shortcut: String,
    pub enabled: bool,
    pub registered: bool,
    pub action: String,
    pub note: String,
}

/// Windows 右键菜单视图。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WindowsContextMenuInfo {
    pub supported: bool,
    pub installed: bool,
    pub label: String,
    pub command_preview: String,
    pub note: String,
}

/// Typora 集成视图。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TyporaIntegrationInfo {
    pub command: String,
    pub executable: String,
    pub data_dir: String,
    pub default_workflow: Option<String>,
    pub ready: bool,
    pub message: String,
}

/// 系统集成插件：设置仓储、凭据库与宿主能力在启动时注入。
pub struct IntegrationsOsPlugin {
    settings: SettingsRepository,
    credentials: CredentialStore,
    host: std::sync::Arc<dyn IntegrationsHost>,
    manifest: PluginManifestV2,
}

impl IntegrationsOsPlugin {
    pub fn new(
        settings: SettingsRepository,
        credentials: CredentialStore,
        host: std::sync::Arc<dyn IntegrationsHost>,
    ) -> Self {
        Self {
            settings,
            credentials,
            host,
            manifest: manifest(),
        }
    }

    /// 读取快捷键开关（缺省视为开启，与 1.4.16 行为一致）。
    async fn shortcut_enabled(&self) -> Result<bool, PluginFailure> {
        let value = self
            .settings
            .get(GLOBAL_SHORTCUT_ENABLED_KEY)
            .await
            .map_err(|error| internal(error.to_string()))?;
        Ok(value.and_then(|value| value.as_bool()).unwrap_or(true))
    }

    async fn global_shortcut_info(&self) -> Result<GlobalShortcutInfo, PluginFailure> {
        Ok(global_shortcut_info_from(
            self.shortcut_enabled().await?,
            self.host.global_shortcut_registered(),
        ))
    }

    async fn set_global_shortcut_enabled(
        &self,
        enabled: bool,
    ) -> Result<GlobalShortcutInfo, PluginFailure> {
        if enabled {
            if !self.host.global_shortcut_registered() {
                self.host.register_global_shortcut().map_err(|error| {
                    internal(format!("快捷键注册失败，可能已被其他应用占用：{error}"))
                })?;
            }
        } else if self.host.global_shortcut_registered() {
            self.host
                .unregister_global_shortcut()
                .map_err(|error| internal(format!("快捷键注销失败：{error}")))?;
        }
        self.settings
            .set(GLOBAL_SHORTCUT_ENABLED_KEY, &json!(enabled))
            .await
            .map_err(|error| internal(error.to_string()))?;
        self.global_shortcut_info().await
    }

    fn windows_context_menu_info(&self) -> Result<WindowsContextMenuInfo, PluginFailure> {
        let executable = self.host.executable_path().map_err(internal)?;
        let data_dir = self.host.app_data_dir().map_err(internal)?;
        Ok(windows_context_menu_info_from(&executable, &data_dir))
    }

    fn install_windows_context_menu(&self) -> Result<WindowsContextMenuInfo, PluginFailure> {
        #[cfg(target_os = "windows")]
        {
            let executable = self.host.executable_path().map_err(internal)?;
            let data_dir = self.host.app_data_dir().map_err(internal)?;
            let command = windows_context_menu_command(&executable, &data_dir);
            let command_key = format!(r"{}\command", WINDOWS_CONTEXT_MENU_KEY);
            let status = reg_command()
                .args([
                    "add",
                    WINDOWS_CONTEXT_MENU_KEY,
                    "/ve",
                    "/d",
                    "使用 Multi-cloud Publisher 上传",
                    "/f",
                ])
                .status()
                .map_err(|error| internal(format!("无法写入 Windows 右键菜单: {error}")))?;
            if !status.success() {
                return Err(internal("Windows 拒绝写入当前用户右键菜单"));
            }
            let _ = reg_command()
                .args([
                    "add",
                    WINDOWS_CONTEXT_MENU_KEY,
                    "/v",
                    "Icon",
                    "/d",
                    executable.to_string_lossy().as_ref(),
                    "/f",
                ])
                .status();
            let status = reg_command()
                .args(["add", &command_key, "/ve", "/d", &command, "/f"])
                .status()
                .map_err(|error| internal(format!("无法写入右键菜单命令: {error}")))?;
            if !status.success() {
                return Err(internal("Windows 拒绝写入右键菜单执行命令"));
            }
            return self.windows_context_menu_info();
        }
        #[cfg(not(target_os = "windows"))]
        {
            Err(internal("Windows 右键菜单仅在 Windows 桌面版可用"))
        }
    }

    fn uninstall_windows_context_menu(&self) -> Result<WindowsContextMenuInfo, PluginFailure> {
        #[cfg(target_os = "windows")]
        {
            let status = reg_command()
                .args(["delete", WINDOWS_CONTEXT_MENU_KEY, "/f"])
                .status()
                .map_err(|error| internal(format!("无法移除 Windows 右键菜单: {error}")))?;
            if !status.success() && context_menu_installed() {
                return Err(internal("Windows 拒绝移除当前用户右键菜单"));
            }
            return self.windows_context_menu_info();
        }
        #[cfg(not(target_os = "windows"))]
        {
            Err(internal("Windows 右键菜单仅在 Windows 桌面版可用"))
        }
    }

    async fn local_api_info(&self) -> Result<LocalApiInfo, PluginFailure> {
        Ok(local_api_info_from(
            self.host.local_api_running(),
            self.host.local_api_token().await,
        ))
    }

    async fn regenerate_local_api_token(&self) -> Result<LocalApiInfo, PluginFailure> {
        let token = format!(
            "pub_{}{}",
            uuid::Uuid::new_v4().simple(),
            uuid::Uuid::new_v4().simple()
        );
        self.credentials
            .set_json(LOCAL_API_CREDENTIAL_KEY, &token)
            .map_err(|error| internal(error.to_string()))?;
        self.host.replace_local_api_token(token).await;
        self.local_api_info().await
    }

    async fn typora_integration_info(&self) -> Result<TyporaIntegrationInfo, PluginFailure> {
        let data_dir = self.host.app_data_dir().map_err(internal)?;
        let executable = self.host.executable_path().map_err(internal)?;
        let readiness = self
            .host
            .default_chain_readiness()
            .await
            .map_err(internal)?;
        Ok(typora_info_from(&executable, &data_dir, readiness))
    }

    fn open_typora(&self) -> Result<String, PluginFailure> {
        #[cfg(target_os = "windows")]
        {
            let mut candidates = Vec::<PathBuf>::new();
            if let Some(local) = std::env::var_os("LOCALAPPDATA") {
                candidates.push(PathBuf::from(local).join("Programs/Typora/Typora.exe"));
            }
            if let Some(program_files) = std::env::var_os("PROGRAMFILES") {
                candidates.push(PathBuf::from(program_files).join("Typora/Typora.exe"));
            }
            if let Some(program_files_x86) = std::env::var_os("PROGRAMFILES(X86)") {
                candidates.push(PathBuf::from(program_files_x86).join("Typora/Typora.exe"));
            }
            if let Some(path) = candidates.into_iter().find(|path| path.is_file()) {
                Command::new(&path)
                    .spawn()
                    .map_err(|error| internal(error.to_string()))?;
                return Ok(path.to_string_lossy().into_owned());
            }
            Command::new("cmd")
                .args(["/C", "start", "", "typora"])
                .spawn()
                .map_err(|error| {
                    internal(format!(
                        "未找到 Typora。请先安装 Typora，或把 Typora.exe 加入 PATH：{error}"
                    ))
                })?;
            Ok("typora".into())
        }
        #[cfg(target_os = "macos")]
        {
            Command::new("open")
                .args(["-a", "Typora"])
                .spawn()
                .map_err(|error| internal(error.to_string()))?;
            Ok("Typora".into())
        }
        #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
        {
            Command::new("typora")
                .spawn()
                .map_err(|error| internal(format!("未找到 Typora：{error}")))?;
            Ok("typora".into())
        }
    }
}

/// 插件内部失败（设置读写、注册表、进程启动等）。
fn internal(message: impl Into<String>) -> PluginFailure {
    PluginFailure::new(InvokeErrorCode::Internal, message)
}

/// 载荷字段缺失或类型不符。
fn bad_payload(message: impl Into<String>) -> PluginFailure {
    PluginFailure::new(InvokeErrorCode::InvalidPayload, message)
}

/// 右键菜单执行的命令行（与 1.4.16 逐字一致）。
fn windows_context_menu_command(executable: &Path, data_dir: &Path) -> String {
    format!(
        "\"{}\" --shell-upload --data-dir \"{}\" -- \"%1\"",
        executable.display(),
        data_dir.display()
    )
}

#[cfg(target_os = "windows")]
fn reg_command() -> Command {
    use std::os::windows::process::CommandExt;
    let mut command = Command::new("reg.exe");
    // CREATE_NO_WINDOW: registry install/remove should not flash a console window.
    command.creation_flags(0x08000000);
    command
}

#[cfg(target_os = "windows")]
fn context_menu_installed() -> bool {
    reg_command()
        .args(["query", WINDOWS_CONTEXT_MENU_KEY])
        .output()
        .map(|output| output.status.success())
        .unwrap_or(false)
}

#[cfg(not(target_os = "windows"))]
fn context_menu_installed() -> bool {
    false
}

#[async_trait]
impl BuiltinPlugin for IntegrationsOsPlugin {
    fn manifest(&self) -> PluginManifestV2 {
        self.manifest.clone()
    }

    async fn invoke(&self, method: &str, payload: &Value) -> Result<Value, PluginFailure> {
        let value = match method {
            "integrations.get_global_shortcut_info" => {
                to_value(&self.global_shortcut_info().await?)?
            }
            "integrations.set_global_shortcut_enabled" => {
                let enabled = payload
                    .get("enabled")
                    .and_then(Value::as_bool)
                    .ok_or_else(|| bad_payload("缺少必填字段 enabled"))?;
                to_value(&self.set_global_shortcut_enabled(enabled).await?)?
            }
            "integrations.get_windows_context_menu_info" => {
                to_value(&self.windows_context_menu_info()?)?
            }
            "integrations.install_windows_context_menu" => {
                to_value(&self.install_windows_context_menu()?)?
            }
            "integrations.uninstall_windows_context_menu" => {
                to_value(&self.uninstall_windows_context_menu()?)?
            }
            "integrations.get_local_api_info" => to_value(&self.local_api_info().await?)?,
            "integrations.regenerate_local_api_token" => {
                to_value(&self.regenerate_local_api_token().await?)?
            }
            "integrations.get_typora_integration_info" => {
                to_value(&self.typora_integration_info().await?)?
            }
            "integrations.open_typora" => Value::String(self.open_typora()?),
            other => {
                return Err(PluginFailure::new(
                    InvokeErrorCode::UnknownMethod,
                    format!("unknown integrations-os method: {other}"),
                ));
            }
        };
        Ok(value)
    }
}

fn to_value<T: Serialize>(value: &T) -> Result<Value, PluginFailure> {
    serde_json::to_value(value).map_err(|error| internal(format!("序列化失败：{error}")))
}

fn local_api_info_from(running: bool, token: String) -> LocalApiInfo {
    let base_url = format!("http://127.0.0.1:{LOCAL_API_PORT}");
    LocalApiInfo {
        running,
        host: "127.0.0.1".into(),
        port: LOCAL_API_PORT,
        token,
        upload_endpoint: format!("{base_url}/v1/upload"),
        path_upload_endpoint: format!("{base_url}/v1/upload-paths"),
        base_url,
        security_note: "只监听本机 127.0.0.1；上传接口必须携带 Bearer Token，Token 保存在系统 Credential Store。".into(),
    }
}

fn typora_info_from(
    executable: &Path,
    data_dir: &Path,
    readiness: DefaultChainReadiness,
) -> TyporaIntegrationInfo {
    TyporaIntegrationInfo {
        command: format!(
            "\"{}\" --typora-upload --data-dir \"{}\" --",
            executable.display(),
            data_dir.display()
        ),
        executable: executable.to_string_lossy().into_owned(),
        data_dir: data_dir.to_string_lossy().into_owned(),
        default_workflow: readiness.default_workflow,
        ready: readiness.ready,
        message: readiness.message,
    }
}

fn global_shortcut_info_from(enabled: bool, registered: bool) -> GlobalShortcutInfo {
    GlobalShortcutInfo {
        shortcut: GLOBAL_SHORTCUT.into(),
        enabled,
        registered,
        action: "上传当前剪贴板图片，并把最终 URL 写回剪贴板".into(),
        note: "使用同一默认 Workflow、多云策略与插件链；关闭时会真正释放系统快捷键。".into(),
    }
}

fn windows_context_menu_info_from(executable: &Path, data_dir: &Path) -> WindowsContextMenuInfo {
    WindowsContextMenuInfo {
        supported: cfg!(target_os = "windows"),
        installed: context_menu_installed(),
        label: "使用 Multi-cloud Publisher 上传".into(),
        command_preview: windows_context_menu_command(executable, data_dir),
        note: if cfg!(target_os = "windows") {
            "写入当前用户 HKCU，不需要管理员权限。右击图片后会后台调用同一默认 Workflow，成功后把最终 URL 放入剪贴板。".into()
        } else {
            "Windows 资源管理器右键菜单仅在 Windows 桌面版可用。".into()
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manifest_matches_kernel_assembly_table() {
        let manifest = manifest();
        assert_eq!(manifest.id.as_str(), "integrations-os");
        assert_eq!(manifest.name, "系统集成");
        assert_eq!(
            manifest.description,
            "Typora、全局快捷键、右键菜单与 Local HTTP API。"
        );
        assert_eq!(manifest.permissions, vec![Capability::FsPaths]);
        assert_eq!(manifest.contributes.len(), 1);
        assert_eq!(manifest.contributes[0].point, ContributionPoint::TrayItem);
        assert_eq!(manifest.contributes[0].id, "tray.integrations");
    }

    #[test]
    fn context_menu_command_quotes_paths_and_forwards_one_file() {
        let command = windows_context_menu_command(
            Path::new(r"C:\Program Files\Publisher\publisher.exe"),
            Path::new(r"C:\Users\me\AppData\Roaming\dev.multicloud.publisher"),
        );
        assert_eq!(
            command,
            r#""C:\Program Files\Publisher\publisher.exe" --shell-upload --data-dir "C:\Users\me\AppData\Roaming\dev.multicloud.publisher" -- "%1""#
        );
    }

    #[test]
    fn local_api_view_points_at_loopback_and_advertises_bearer_token() {
        let info = local_api_info_from(true, "pub_test".into());
        assert_eq!(info.port, LOCAL_API_PORT);
        assert_eq!(info.base_url, format!("http://127.0.0.1:{LOCAL_API_PORT}"));
        assert_eq!(
            info.upload_endpoint,
            format!("http://127.0.0.1:{LOCAL_API_PORT}/v1/upload")
        );
        assert_eq!(
            info.path_upload_endpoint,
            format!("http://127.0.0.1:{LOCAL_API_PORT}/v1/upload-paths")
        );
        assert!(info.security_note.contains("Bearer Token"));
        assert!(info.running);
    }

    #[test]
    fn typora_command_preview_matches_the_bridge_contract() {
        let info = typora_info_from(
            Path::new(r"C:\Apps\publisher.exe"),
            Path::new(r"C:\Data"),
            DefaultChainReadiness {
                default_workflow: Some("博客平衡".into()),
                ready: true,
                message: "默认上传链“博客平衡”已就绪，Typora 可直接调用。".into(),
            },
        );
        assert_eq!(
            info.command,
            r#""C:\Apps\publisher.exe" --typora-upload --data-dir "C:\Data" --"#
        );
        assert_eq!(info.default_workflow.as_deref(), Some("博客平衡"));
        assert!(info.ready);
    }

    #[test]
    fn shortcut_view_reports_enabled_and_registration() {
        let info = global_shortcut_info_from(false, false);
        assert_eq!(info.shortcut, GLOBAL_SHORTCUT);
        assert!(!info.enabled);
        assert!(!info.registered);
    }

    #[test]
    fn context_menu_view_matches_platform_support() {
        let info = windows_context_menu_info_from(
            Path::new(r"C:\Apps\publisher.exe"),
            Path::new(r"C:\Data"),
        );
        assert_eq!(info.supported, cfg!(target_os = "windows"));
        assert_eq!(info.label, "使用 Multi-cloud Publisher 上传");
        assert!(info.command_preview.contains("--shell-upload"));
    }
}
