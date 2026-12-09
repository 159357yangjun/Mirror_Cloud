# 插件化命令映射（100 条 `#[tauri::command]`）

- 生成时间：2026-11-16，基线 `main@69ec25d`
- 数据来源：本会话对 `apps/desktop/src-tauri/src` 的静态扫描（`#[tauri::command]` 正则，O），P0 扫描合计 99 条；P1 新增内核命令 `plugin_invoke` 后为 100 条（`check_contracts.py` 复核：前端 99 / Rust 100 / 注册 100）
- 迁移动线：P1 只改传输与注册方式，不改命令名；P2 起按本表逐插件搬移；P4 收敛内核命令

## 统计

| 归属 | 条数 | 迁移阶段 |
|---|---|---|
| 内核 | 38 | 保留（P4 收敛到 ≤30） |
| `workflow` | 6 | P2 |
| `publish-strategy` | 4 | P2 |
| `reconcile` | 4 | P2 |
| `cloud-browser` | 14 | P2 |
| `portable-migration` | 21 | P2 |
| `integrations-os` | 9 | P2 |
| `ai-assistant` | 3 | P2 |
| `diagnostics` | 1 | P2 |
| 合计 | 100 | — |

## 内核命令（38）

来源文件：`commands.rs`（16）、`commands/plugins.rs`（10）、`commands/plugin_import.rs`（2）、`commands/updater.rs`（4）、`commands/integrations.rs`（3）、`commands/storage_entries.rs`（2）、`commands/plugin_invoke.rs`（1，P1 新增）。

| 命令 | 来源 | 说明 |
|---|---|---|
| `bootstrap_snapshot` | commands.rs | 启动快照，P1 增加插件/能力列表 |
| `get_default_publish_target` / `set_default_publish_target` | commands.rs | 发布默认目标 |
| `create_s3_storage` | commands.rs | 内核兜底 provider（R2/S3/MinIO） |
| `create_object_storage` / `create_webdav_storage` / `create_repository_storage` | commands.rs | P4 收敛为 `create_storage(provider_key, config_json)`，校验交给插件 schema |
| `list_storages` / `delete_storage` / `test_storage` | commands.rs | 通用，按注册表分发 |
| `publish_files_with_workflow` / `publish_urls_with_workflow` / `publish_clipboard_image_with_workflow` | commands.rs | 发布闭环入口，工作流步骤由插件提供 |
| `delete_asset` / `list_assets` / `list_tasks` | commands.rs | 资产与任务查询 |
| `list_plugins` / `list_marketplace_plugins` / `list_plugin_execution_logs` / `install_marketplace_plugin` / `set_plugin_enabled` / `set_plugin_permissions` / `set_plugin_hooks` / `save_plugin_config` / `delete_plugin` / `run_plugin` | commands/plugins.rs | 插件宿主管理面 |
| `preview_local_plugin` / `install_local_plugin` | commands/plugin_import.rs | v1 声明式插件安装 |
| `check_for_updates` / `get_update_status` / `download_update` / `install_update` | commands/updater.rs | 更新器安全边界 |
| `open_app_data_dir` | commands/integrations.rs | 通用工具 |
| `get_output_preferences` / `save_output_preferences` | commands/integrations.rs | 输出偏好（P4 并入设置命令） |
| `cancel_task` / `retry_task` | commands/storage_entries.rs | 任务队列（与 cloud-browser 同文件，归属内核） |
| `plugin_invoke` | commands/plugin_invoke.rs | P1 统一插件入口：`plugin_id + method + payload`，错误码见 ADR 0003 |

**P2 落地（2026-11-18）— provider 构造抽取**：`github`/`gitee`/`oss`/`cos`/`webdav` 的构造代码已从
`apps/desktop/src-tauri/src/services/provider_factory.rs` 的 `match provider_key` 迁入三个内置插件
`crates/plugins/provider-github`、`crates/plugins/provider-gitee`、`crates/plugins/provider-opendal-extra`
（各自声明 `provider.github` / `provider.gitee` / `provider.oss|cos|webdav` 贡献）。宿主保留 `r2`/`s3`
兜底构造器（`BuiltinS3Constructor`）与 `build_provider` 薄壳（查 `crates/provider-registry` 的
`ProviderRegistry`）。这三个插件不暴露 IPC 命令（`plugin_invoke` 返回 `unknown_method`），能力通过构造注册表
提供给 `commands.rs` 与 `cli.rs`；两处用户可见错误文案（"is not wired in this build" /
"is not supported by the Typora bridge"）不变。

## 插件命令

### `workflow`（6）

`list_recipes`、`create_workflow_from_recipe`、`create_custom_workflow`、`list_workflows`、`set_default_workflow`、`delete_workflow`（来源 `commands.rs`）。

发布入口 `publish_*_with_workflow` 仍在内核；插件只提供步骤定义、命名模板与配方。

**P2 落地（2026-11-18）**：实现在 `crates/plugins/workflow/src/lib.rs`（`plugin-workflow`），上表六条命令改为薄包装委托
`kernel.invoke("workflow", "workflow.<method>", payload)`，方法名为 `workflow.list_recipes` / `workflow.create_from_recipe` /
`workflow.create_custom_workflow` / `workflow.list_workflows` / `workflow.set_default_workflow` / `workflow.delete_workflow`。
原 `commands.rs` 的配方目录（`builtin_recipes`）、`workflow_from_fields` 组合与 `WorkflowView` 映射随实现迁入插件（命令层保留
`workflow_from_fields`/`validate_publish_target` 供默认管线维护路径复用）。命令名、入参与返回结构对前端不变。

### `publish-strategy`（4）

`create_storage_group`、`list_storage_groups`、`delete_storage_group`、`repair_asset`（来源 `commands.rs`）。

**P2 落地（2026-11-18）**：`create_storage_group`/`list_storage_groups`/`delete_storage_group` 已迁入插件 crate `crates/plugins/publish-strategy`，命令层改为薄包装，分别委托 `publishStrategy.create_group` / `publishStrategy.list_groups` / `publishStrategy.delete_group`；群组校验、私有 R2/S3 混组拒绝与 group view 序列化随迁移进入插件。`delete_storage_group` 保留内核的默认目标守卫、`sync_system_default_pipeline` 与 `cleanup_legacy_workflows_referencing_target` 前置逻辑（属于系统默认管线职责，非插件边界）。`repair_asset` 亦已迁入插件：命令层改为薄包装委托 `publishStrategy.repair_asset`，插件内 `run_repair_task` 从在线且哈希匹配的副本下载并补回失败/降级副本，provider 经宿主注入的 `ProviderRegistry` + `CredentialStore` 构建，任务进度/终态经 `TaskEventSink` 上报，不再依赖内核 provider 工厂或 `tauri::AppHandle`。

### `reconcile`（4）

`run_reconciliation_sweep`、`get_reconciliation_settings`、`set_reconciliation_settings`、`get_reconciliation_history`（来源 `commands/reconcile.rs`）。

**P2 落地（2026-11-19）**：四条命令已迁入插件 crate `crates/plugins/reconcile`，命令层改为薄包装，分别委托 `reconcile.run_sweep` / `reconcile.get_settings` / `reconcile.set_settings` / `reconcile.get_history`。扫描核心与节律纯函数随迁移进入插件（`src/sweep.rs` / `src/cadence.rs`，原 `apps/desktop/src-tauri/src/reconcile_cadence.rs` 已删除），依赖从 `&AppState` 改为显式 `SweepDeps`；后台定时器由 `ReconcilePlugin::start_background` 自持，宿主 setup 只注册实例并调用一次（原 `commands::reconcile::start_background_reconciler` 已删除）。`sync_one_storage` 属 `cloud-browser` 组，抽为共享 crate `crates/remote-index` 供两侧共用，未塞进本插件。

### `cloud-browser`（14）

`browse_storage`、`create_temporary_share_link`、`preview_private_storage_entry`、`delete_storage_entry`、`download_storage_entry`、`move_storage_entry`、`create_storage_directory`、`batch_delete_storage_entries`、`batch_move_storage_entries`、`batch_rename_storage_entries`、`queue_batch_delete_storage_entries`、`queue_batch_move_storage_entries`、`queue_batch_rename_storage_entries`（来源 `commands/storage_entries.rs`），以及 `sync_storage_asset_index`（来源 `commands/remote_index.rs`）。

**P2 落地（2026-11-19）**：本组 13 条命令（`browse_storage` … `queue_batch_rename_storage_entries`）已迁入插件 crate `crates/plugins/cloud-browser`，命令层改为薄包装，委托 `cloud.<method>`；`sync_storage_asset_index` 的扫描核心（`sync_one_storage` / `finish_and_report` / 预算记账）已抽到共享 crate `crates/remote-index`，命令仍为内核薄包装。插件不依赖 tauri：宿主侧依赖经 `TaskEventSink`（替代 `emit_task`）与 `GalleryDeleteRunner`（替代 `run_gallery_delete_plugins`）注入；后台批量用 `TaskEngine::create` + `tokio::spawn`（替代 `tauri::async_runtime::spawn`）。`cancel_task` / `retry_task` 留在内核，`retry_task` 末步改委托插件的 `cloud.respawn_batch_task`。内核视图类型 `StorageEntryView` / `BatchStorageFailureView` / `BatchStorageOperationView` 补 `Deserialize`，`PrivateImagePreview.mime_type` 由 `&'static str` 改为 `String`（serde 反序列化所需，线上 JSON 不变）。`check_user_flow.py` 的 10 条 cloud 断言改指向插件源码，未放宽任何条件。

### `portable-migration`（21）

`commands/portable_assets.rs`（10）：`export_portable_asset_manifest`、`inspect_portable_asset_manifest`、`preview_portable_asset_restore`、`stage_portable_asset_manifest`、`list_portable_asset_staging`、`list_portable_staged_items`、`update_portable_staged_item_review`、`discard_portable_asset_staging`、`apply_portable_staged_batch_decision`、`assess_portable_asset_activation`；

`commands/portable_backup.rs`（4）：`export_portable_storage_manifest`、`export_portable_reconnect_map`、`inspect_portable_reconnect_map`、`inspect_portable_storage_manifest`；

`commands/portable_references.rs`（7）：`export_portable_reference_manifest`、`inspect_portable_reference_manifest`、`preview_portable_reference_restore`、`restore_portable_storage_group`、`export_portable_group_mapping`、`inspect_portable_group_mapping`、`restore_portable_workflow`。

**P2 落地（2026-11-20）**：21 条命令的实现已迁入 `crates/plugins/portable-migration`（`src/assets.rs` 10 条、`src/backup.rs` 4 条、`src/references.rs` 7 条），命令层三个文件改为薄包装委托 `kernel.invoke("portable-migration", "portable.<method>", payload)`。该插件只依赖仓储（`StorageRepository`/`AssetRepository`/`AssetStagingRepository`/`StorageGroupRepository`/`WorkflowRepository`），无 `AppHandle`、无任务队列、无网络，因此没有宿主侧注入 trait。命令名、入参与返回结构对前端不变；`Portable*`/`Staged*` 类型由插件模块 `pub use` 再导出以维持契约。三条原本无 `state` 参数的纯读命令（`inspect_portable_asset_manifest`、`inspect_portable_storage_manifest`、`inspect_portable_reference_manifest`、`inspect_portable_group_mapping`）补了 Tauri 注入的 `State` 参数以便委托内核（前端不传该参数，调用方式不变）。

### `integrations-os`（9）

`get_global_shortcut_info`、`set_global_shortcut_enabled`、`get_windows_context_menu_info`、`install_windows_context_menu`、`uninstall_windows_context_menu`、`get_local_api_info`、`regenerate_local_api_token`、`get_typora_integration_info`、`open_typora`（来源 `commands/integrations.rs`）。

**P2 落地（2026-11-23）**：9 条命令逻辑迁入内置插件 `crates/plugins/integrations-os`，内核 `commands/integrations.rs` 改为薄包装，统一经 `kernel.invoke("integrations-os", "integrations.<method>", payload)` 委托。快捷键组合、右键菜单注册表键与命令引号等字面量随实现迁入插件 crate；`commands/integrations.rs` 保留 Local HTTP API、托盘、快捷键事件与 `get_system_diagnostics` 等宿主侧实现。插件经注入式 `IntegrationsHost` trait（9 方法）访问 `AppHandle` 与 `AppState`，由 `lib.rs` setup 在 `app.manage` 之后注册 override。

### `image-transform`（0 条命令，贡献点 `image.resize`）

该组不占内核命令，属于能力贡献（`ContributionPoint::ImageOp`），无 `invoke(` 入口。

**P2 落地（2026-11-23）**：原独立 crate `crates/image-processing` 整体迁入内置插件 `crates/plugins/image-transform`（`plugin-image-transform`），`process_image` / `encode_rgba_png` 与 `ImageProcessingError`/`OutputImageFormat`/`ImageTransformSpec`/`ProcessedImage` 随迁。内核消费方改为直接依赖插件 crate：`crates/workflow-engine`（`use plugin_image_transform::{…process_image…}`）、`commands.rs` 与 `commands/integrations.rs`（`plugin_image_transform::encode_rgba_png`）。插件暴露两个方法 `image.transform`（payload `data`/`mimeType`/`extension`/`spec`，返回 `data` 等 camelCase 字段）与 `image.encode_png`（`rgba`/`width`/`height`），供内核发布管线复用同一份实现；`ImageTransformSpec` 补 `#[serde(rename_all = "camelCase")]`，与插件 JSON 契约对齐。原 `crates/image-processing` 已删除。

### `ai-assistant`（3）

`get_ai_settings`、`save_ai_settings`、`ai_plan_workflow`（来源 `commands/plugins.rs`，P2 拆出）。

### `diagnostics`（1）

`get_system_diagnostics`（来源 `commands/integrations.rs`）。

## P1 落地（2026-11-16）

- 内核 crate：`crates/kernel-api`（清单 v2 类型）、`crates/plugin-host`（注册/开关/贡献/分发）、`crates/kernel`（14 个内置插件装配）；`src-tauri` 仅做 `AppState.kernel` 装配与 `plugin_invoke` 边界转换。
- 可调用方法：P1 只有 `diagnostics.get` 真实返回；其余 13 个插件的方法随 P2 迁移逐个落地，未实现时返回 `unknown_method`（不伪造成功）。
- 前端：`apps/desktop/src/plugin-ui/registry.ts` 的内核页（assets/storages/plugins/settings）直接挂载；插件页（publish/gallery/tasks）统一由构建期收集的 `apps/desktop/src/plugins/*/ui.ts` 模块贡献，禁用插件后页面与导航随贡献点一起消失。原 `page.workflows` 贡献对应的孤儿页已随 P3 删除，方案不再有可达 UI。
- 契约脚本：`scripts/check_kernel_deps.py`（依赖方向）、`scripts/check_plugin_contracts.py`（14 插件/13 贡献/9 贡献点 + schema/ADR/registry 存在性）。

## 契约检查口径（P1 起）

- 内核命令：`invoke(` 的名字必须命中内核白名单（由 `lib.rs` 注册表生成）；
- 插件命令：`invokePlugin('<plugin-id>', '<method>', …)` 必须命中该插件 `plugin.json` 的 `contributes.commands`；
- 双向覆盖：每个命令至少被引用一次，孤儿命令要么标注 `tests_only`，要么删除；
- 迁移期允许同一命令「内核路径 + 插件路径」并存，但同一提交内必须收敛为一条路径。

## 收敛清单（P4）

1. `create_object_storage` / `create_webdav_storage` / `create_repository_storage` → `create_storage(provider_key, config_json)`；
2. `get_output_preferences` / `save_output_preferences` → 并入 `get_settings` / `save_settings`；
3. `list_marketplace_plugins` / `install_marketplace_plugin` → v1 只保留只读列表，v2 再接市场；
4. 目标：内核命令 30 条以内（P1 后 38 条），其余 70 条全部经 `plugin_invoke`。
