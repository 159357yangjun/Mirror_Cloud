//! `publish-strategy` 内置插件：多云组（Storage Group）的创建、列出、删除与云端副本修复。
//!
//! 迁移自 `apps/desktop/src-tauri/src/commands.rs` 的 `create_storage_group` /
//! `list_storage_groups` / `delete_storage_group` / `repair_asset`（P2）。群组 CRUD、
//! 视图映射与副本修复在此单份实现；「默认上传目标」与系统默认管线维护仍归内核，
//! 命令层在委托本插件前后做这两步。
//!
//! 插件不依赖 tauri：`TaskEventSink` 替代 `emit_task`，`ProviderRegistry` +
//! `CredentialStore` 替代内核 `build_provider`，均由宿主注入。

use std::sync::Arc;

use async_trait::async_trait;
use credential_store::CredentialStore;
use domain::{DeploymentStatus, StorageErrorKind};
use hex;
use kernel_api::{
    BuiltinPlugin, Capability, Contribution, ContributionPoint, InvokeErrorCode, PluginFailure,
    PluginId, PluginKind, PluginManifestV2,
};
use persistence_sqlite::{
    AssetRepository, NewStorageGroupMember, StorageGroupRecord, StorageGroupRepository,
    StorageRecord, StorageRepository,
};
use provider_registry::ProviderRegistry;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use storage_core::{StorageProvider, UploadRequest};
use task_engine::TaskEngine;
use uuid::Uuid;

/// 插件 id（与 `crates/kernel/src/builtin.rs` 装配表一致）。
pub const PLUGIN_ID: &str = "publish-strategy";

pub fn manifest() -> PluginManifestV2 {
    PluginManifestV2 {
        api_version: kernel_api::MANIFEST_API_VERSION,
        schema_version: kernel_api::MANIFEST_SCHEMA_VERSION,
        id: PluginId::new(PLUGIN_ID).expect("publish-strategy is a valid plugin id"),
        name: "发布策略".to_string(),
        version: "2.0.0-dev.1".to_string(),
        description: "单目标发布、主备镜像、镜像全部与云端修复。".to_string(),
        kind: PluginKind::Native,
        permissions: vec![Capability::ReadAsset, Capability::ProviderConfig],
        default_enabled: true,
        contributes: vec![
            Contribution {
                point: ContributionPoint::Page,
                id: "page.publish".to_string(),
                label: Some("发布".to_string()),
                description: None,
                order: None,
                icon: None,
            },
            Contribution {
                point: ContributionPoint::PublishStrategy,
                id: "strategy.primary".to_string(),
                label: Some("主备镜像".to_string()),
                description: None,
                order: None,
                icon: None,
            },
        ],
        settings_schema: None,
    }
}

/// 宿主注入的后台任务事件出口：替代 `commands.rs` 的 `emit_task`。
///
/// 副本修复在后台任务里推进进度与终态，插件不在内部持有 `AppHandle`。
#[async_trait]
pub trait TaskEventSink: Send + Sync {
    async fn emit_task(&self, task_id: Uuid, status: &str, progress: u8, error: Option<String>);
}

/// 发布策略插件：存储、多云组与资产仓储，任务引擎，凭据库与 provider 注册表，
/// 以及后台任务事件出口。
pub struct PublishStrategyPlugin {
    storages: StorageRepository,
    groups: StorageGroupRepository,
    assets: AssetRepository,
    tasks: TaskEngine,
    credentials: CredentialStore,
    registry: Arc<ProviderRegistry>,
    events: Arc<dyn TaskEventSink>,
    manifest: PluginManifestV2,
}

impl PublishStrategyPlugin {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        storages: StorageRepository,
        groups: StorageGroupRepository,
        assets: AssetRepository,
        tasks: TaskEngine,
        credentials: CredentialStore,
        registry: Arc<ProviderRegistry>,
        events: Arc<dyn TaskEventSink>,
    ) -> Self {
        Self {
            storages,
            groups,
            assets,
            tasks,
            credentials,
            registry,
            events,
            manifest: manifest(),
        }
    }

    fn group_view(record: StorageGroupRecord) -> Value {
        let members = record
            .members
            .into_iter()
            .map(|member| {
                json!({
                    "storageId": member.storage_id.to_string(),
                    "storageName": member.storage_name,
                    "providerKey": member.provider_key,
                    "role": member.role,
                    "priority": member.priority,
                })
            })
            .collect::<Vec<_>>();
        json!({
            "id": record.id.to_string(),
            "name": record.name,
            "strategy": record.strategy,
            "members": members,
        })
    }

    /// `publishStrategy.create_group`：校验与 1.4.16 `create_storage_group` 一致。
    async fn create_group(&self, payload: &Value) -> Result<Value, PluginFailure> {
        let name = payload
            .get("name")
            .and_then(Value::as_str)
            .ok_or_else(|| invalid("name missing"))?
            .trim();
        if name.is_empty() {
            return Err(invalid("Storage Group name cannot be empty"));
        }
        let strategy = payload
            .get("strategy")
            .and_then(Value::as_str)
            .ok_or_else(|| invalid("strategy missing"))?;
        if !matches!(strategy, "mirror_all" | "primary_with_backups") {
            return Err(invalid("Unsupported storage group strategy"));
        }
        let members_payload = payload
            .get("members")
            .and_then(Value::as_array)
            .ok_or_else(|| invalid("members missing"))?;
        if members_payload.len() < 2 {
            return Err(invalid("A Storage Group requires at least two storages"));
        }

        let mut unique = std::collections::HashSet::new();
        let mut primary_count = 0usize;
        let mut members = Vec::with_capacity(members_payload.len());
        let mut selected_records: Vec<StorageRecord> = Vec::with_capacity(members_payload.len());
        for member in members_payload {
            let raw_id = member
                .get("storageId")
                .and_then(Value::as_str)
                .ok_or_else(|| invalid("member storageId missing"))?;
            let storage_id = Uuid::parse_str(raw_id)
                .map_err(|error| invalid(&format!("storage id: {error}")))?;
            if !unique.insert(storage_id) {
                return Err(invalid(
                    "The same storage cannot appear twice in a Storage Group",
                ));
            }
            let raw_role = member
                .get("role")
                .and_then(Value::as_str)
                .ok_or_else(|| invalid("member role missing"))?;
            let role = match raw_role {
                "primary" => {
                    primary_count += 1;
                    "primary"
                }
                "mirror" => "mirror",
                "backup" => "backup",
                other => return Err(invalid(&format!("Unsupported deployment role: {other}"))),
            };
            let storage = self
                .storages
                .get(storage_id)
                .await
                .map_err(|error| internal(error.to_string()))?
                .ok_or_else(|| invalid(&format!("Storage {storage_id} does not exist")))?;
            if !storage.enabled {
                return Err(invalid(&format!("Storage {} is disabled", storage.name)));
            }
            let priority = member
                .get("priority")
                .and_then(Value::as_i64)
                .unwrap_or(0)
                .max(0) as i32;
            members.push(NewStorageGroupMember {
                storage_id,
                role: role.into(),
                priority,
            });
            selected_records.push(storage);
        }
        if primary_count != 1 {
            return Err(invalid(
                "A Storage Group must contain exactly one primary storage",
            ));
        }
        // 私有 R2/S3 不能与公开目标混组：与 1.4.16 的校验口径一致。
        validate_group_access_intents(&selected_records)?;

        let id = Uuid::new_v4();
        self.groups
            .insert(id, name, strategy, &members)
            .await
            .map_err(|error| internal(error.to_string()))?;
        let record = self
            .groups
            .get(id)
            .await
            .map_err(|error| internal(error.to_string()))?
            .ok_or_else(|| internal("Storage Group was created but could not be reloaded"))?;
        Ok(Self::group_view(record))
    }

    async fn list_groups(&self) -> Result<Value, PluginFailure> {
        let records = self
            .groups
            .list()
            .await
            .map_err(|error| internal(error.to_string()))?;
        Ok(Value::Array(
            records.into_iter().map(Self::group_view).collect(),
        ))
    }

    /// `publishStrategy.delete_group`：只删群组本身；默认目标守卫与管线清理由命令层先行完成。
    async fn delete_group(&self, payload: &Value) -> Result<Value, PluginFailure> {
        let raw_id = payload
            .get("groupId")
            .and_then(Value::as_str)
            .ok_or_else(|| invalid("groupId missing"))?;
        let id = Uuid::parse_str(raw_id).map_err(|error| invalid(&format!("group id: {error}")))?;
        self.groups
            .delete(id)
            .await
            .map_err(|error| internal(error.to_string()))?;
        Ok(json!({ "ok": true }))
    }

    /// `publishStrategy.repair_asset`：用在线且哈希匹配的副本重建失败/降级云端副本。
    ///
    /// 入参 `{ "assetId": "..." }`，返回 `{ "taskId": "..." }`。校验与建任务同步完成，
    /// 后台修复任务在插件内 `tokio::spawn` 派生，不依赖 tauri 运行时。
    async fn repair_asset(&self, payload: &Value) -> Result<Value, PluginFailure> {
        let raw_id = payload
            .get("assetId")
            .and_then(Value::as_str)
            .ok_or_else(|| invalid("assetId missing"))?;
        let asset_uuid =
            Uuid::parse_str(raw_id).map_err(|error| invalid(&format!("asset id: {error}")))?;
        let context = self
            .assets
            .repair_context(asset_uuid)
            .await
            .map_err(|error| internal(error.to_string()))?
            .ok_or_else(|| invalid("Asset not found"))?;
        let task = self
            .tasks
            .create(
                "repair_asset",
                json!({ "assetId": raw_id, "assetName": context.name }),
            )
            .await
            .map_err(|error| internal(error.to_string()))?;
        let assets = self.assets.clone();
        let storages = self.storages.clone();
        let tasks = self.tasks.clone();
        let credentials = self.credentials.clone();
        let registry = self.registry.clone();
        let events = self.events.clone();
        tokio::spawn(async move {
            run_repair_task(
                assets,
                storages,
                tasks,
                credentials,
                registry,
                events,
                asset_uuid,
                task.id,
            )
            .await;
        });
        Ok(json!({ "taskId": task.id.to_string() }))
    }
}

/// 用 `ProviderRegistry` + `CredentialStore` 构建 provider，替代内核 `build_provider`。
fn build_provider(
    credentials: &CredentialStore,
    registry: &Arc<ProviderRegistry>,
    record: &StorageRecord,
) -> Result<Arc<dyn StorageProvider>, String> {
    registry.build(record, credentials, |key| {
        format!("Provider {key} is not wired in this build")
    })
}

/// 后台副本修复：逻辑与 1.4.16 `run_repair_task` 逐行一致。
///
/// 从在线且哈希匹配的副本下载字节，重传到每个失败/降级副本；全程不触碰 tauri，
/// 进度与终态经 `TaskEventSink` 上报宿主。失败时标任务失败并回报错误。
async fn run_repair_task(
    assets: AssetRepository,
    storages: StorageRepository,
    tasks: TaskEngine,
    credentials: CredentialStore,
    registry: Arc<ProviderRegistry>,
    events: Arc<dyn TaskEventSink>,
    asset_id: Uuid,
    task_id: Uuid,
) {
    let result: Result<(), String> = async {
        tasks
            .mark_preparing(task_id, 5)
            .await
            .map_err(|error| error.to_string())?;
        events.emit_task(task_id, "preparing", 5, None).await;

        let context = assets
            .repair_context(asset_id)
            .await
            .map_err(|error| error.to_string())?
            .ok_or_else(|| "Asset not found".to_string())?;
        let failed = context
            .deployments
            .iter()
            .filter(|deployment| matches!(deployment.status.as_str(), "failed" | "degraded"))
            .cloned()
            .collect::<Vec<_>>();
        if failed.is_empty() {
            tasks
                .complete(task_id)
                .await
                .map_err(|error| error.to_string())?;
            events.emit_task(task_id, "completed", 100, None).await;
            return Ok(());
        }

        let mut source_bytes = None;
        for source in context
            .deployments
            .iter()
            .filter(|deployment| deployment.status == "online")
        {
            let Some(storage) = storages
                .get(source.storage_id)
                .await
                .map_err(|error| error.to_string())?
            else {
                continue;
            };
            let Ok(provider) = build_provider(&credentials, &registry, &storage) else {
                continue;
            };
            if !provider.capabilities().download {
                continue;
            }
            if let Ok(bytes) = provider.download(&source.remote_path).await {
                let actual_hash = hex::encode(Sha256::digest(bytes.as_ref()));
                if actual_hash == context.content_hash {
                    source_bytes = Some(bytes);
                    break;
                }
                let message = format!(
                    "远端内容哈希不匹配：期望 {}，实际 {}。该副本不会用于修复。",
                    context.content_hash, actual_hash
                );
                let _ = assets
                    .update_deployment_result(
                        source.deployment_id,
                        DeploymentStatus::Degraded,
                        None,
                        Some(message),
                        Some(StorageErrorKind::Rejected),
                    )
                    .await;
            }
        }
        let bytes = source_bytes.ok_or_else(|| {
            "没有可下载且哈希校验通过的健康副本，已停止修复，避免把错误内容扩散到其他云端"
                .to_string()
        })?;

        tasks
            .mark_running(task_id, 35)
            .await
            .map_err(|error| error.to_string())?;
        events.emit_task(task_id, "running", 35, None).await;

        let total = failed.len();
        let mut remaining_failures = Vec::new();
        for (index, deployment) in failed.into_iter().enumerate() {
            let storage = match storages
                .get(deployment.storage_id)
                .await
                .map_err(|error| error.to_string())?
            {
                Some(storage) => storage,
                None => {
                    let error = "Storage no longer exists".to_string();
                    assets
                        .update_deployment_result(
                            deployment.deployment_id,
                            DeploymentStatus::Failed,
                            None,
                            Some(error.clone()),
                            Some(StorageErrorKind::NotFound),
                        )
                        .await
                        .map_err(|db_error| db_error.to_string())?;
                    remaining_failures.push(error);
                    continue;
                }
            };
            let provider = match build_provider(&credentials, &registry, &storage) {
                Ok(provider) => provider,
                Err(error) => {
                    assets
                        .update_deployment_result(
                            deployment.deployment_id,
                            DeploymentStatus::Failed,
                            None,
                            Some(error.clone()),
                            Some(StorageErrorKind::Authentication),
                        )
                        .await
                        .map_err(|db_error| db_error.to_string())?;
                    remaining_failures.push(format!("{}: {error}", storage.name));
                    continue;
                }
            };
            match provider
                .upload(UploadRequest {
                    path: deployment.remote_path.clone(),
                    content_type: Some(context.mime_type.clone()),
                    body: bytes.clone(),
                })
                .await
            {
                Ok(upload) => {
                    assets
                        .update_deployment_result(
                            deployment.deployment_id,
                            DeploymentStatus::Online,
                            upload.public_url,
                            None,
                            None,
                        )
                        .await
                        .map_err(|error| error.to_string())?;
                }
                Err(error) => {
                    let message = error.to_string();
                    assets
                        .update_deployment_result(
                            deployment.deployment_id,
                            DeploymentStatus::Failed,
                            None,
                            Some(message.clone()),
                            Some(error.kind()),
                        )
                        .await
                        .map_err(|db_error| db_error.to_string())?;
                    remaining_failures.push(format!("{}: {message}", storage.name));
                }
            }

            let progress = 35 + (((index + 1) * 55) / total) as u8;
            tasks
                .mark_running(task_id, progress)
                .await
                .map_err(|error| error.to_string())?;
            events.emit_task(task_id, "running", progress, None).await;
        }

        if remaining_failures.is_empty() {
            tasks
                .complete(task_id)
                .await
                .map_err(|error| error.to_string())?;
        } else {
            tasks
                .complete_with_note(
                    task_id,
                    format!("仍有云端副本修复失败：{}", remaining_failures.join(" | ")),
                )
                .await
                .map_err(|error| error.to_string())?;
        }
        events.emit_task(task_id, "completed", 100, None).await;
        Ok(())
    }
    .await;

    if let Err(error) = result {
        let _ = tasks.fail(task_id, error.clone()).await;
        events.emit_task(task_id, "failed", 100, Some(error)).await;
    }
}

fn storage_requests_private(record: &StorageRecord) -> bool {
    matches!(record.provider_key.as_str(), "r2" | "s3")
        && record
            .config_json
            .get("access_mode")
            .and_then(Value::as_str)
            == Some("private_requested")
}

fn validate_group_access_intents(storages: &[StorageRecord]) -> Result<(), PluginFailure> {
    let expected_count = storages.len();
    if storages.iter().any(storage_requests_private)
        && (storages.len() != expected_count
            || storages
                .iter()
                .any(|storage| !storage_requests_private(storage)))
    {
        return Err(invalid(
            "私有 R2/S3 不能与公开、未知或已删除的目标组成同一发布组，请拆分工作流",
        ));
    }
    Ok(())
}

fn invalid(message: &str) -> PluginFailure {
    PluginFailure::new(InvokeErrorCode::InvalidPayload, message.to_string())
}

fn internal(message: impl Into<String>) -> PluginFailure {
    PluginFailure::new(InvokeErrorCode::Internal, message)
}

#[async_trait::async_trait]
impl BuiltinPlugin for PublishStrategyPlugin {
    fn manifest(&self) -> PluginManifestV2 {
        self.manifest.clone()
    }

    async fn invoke(&self, method: &str, payload: &Value) -> Result<Value, PluginFailure> {
        match method {
            "publishStrategy.create_group" => self.create_group(payload).await,
            "publishStrategy.list_groups" => self.list_groups().await,
            "publishStrategy.delete_group" => self.delete_group(payload).await,
            "publishStrategy.repair_asset" => self.repair_asset(payload).await,
            _ => Err(PluginFailure::new(
                InvokeErrorCode::UnknownMethod,
                format!("unknown publish-strategy method {method}"),
            )),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manifest_is_valid_and_matches_kernel_entry() {
        let item = manifest();
        item.validate()
            .expect("publish-strategy manifest must validate");
        assert_eq!(item.id.as_str(), PLUGIN_ID);
        assert!(item.default_enabled);
        assert_eq!(item.kind, PluginKind::Native);
        assert_eq!(item.contributes.len(), 2);
        assert_eq!(item.permissions.len(), 2);
    }

    fn storage(provider_key: &str, access_mode: &str) -> StorageRecord {
        StorageRecord {
            id: Uuid::new_v4(),
            name: format!("{provider_key}-{access_mode}"),
            provider_key: provider_key.to_string(),
            category: "object".to_string(),
            credential_ref: None,
            config_json: json!({ "access_mode": access_mode }),
            capabilities_json: json!({}),
            enabled: true,
            created_at: chrono::Utc::now(),
            updated_at: chrono::Utc::now(),
        }
    }

    #[test]
    fn private_r2_cannot_mix_with_public_targets() {
        let private = storage("r2", "private_requested");
        let public = storage("r2", "public");
        assert!(validate_group_access_intents(std::slice::from_ref(&private)).is_ok());
        assert!(validate_group_access_intents(&[private, public]).is_err());
    }
}
