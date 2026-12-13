# WORKLOG

## 2026-11-20 — 插件化 P2：portable-migration 迁移

起始 `main@2c0a998`（cloud-browser 已推送）。本轮把 `portable-migration` 组 21 条命令整体迁入独立插件 crate。这是 P2 里耦合最低的一组：只依赖仓储，无 `AppHandle`、无任务队列、无网络，因此不需要宿主注入 trait。

新增：

- `crates/plugins/portable-migration/{Cargo.toml,src/lib.rs,src/assets.rs,src/backup.rs,src/references.rs}`：`plugin-portable-migration`，`PLUGIN_ID="portable-migration"`，`manifest()` 对齐 `crates/kernel/src/builtin.rs:196-202`（name 迁移与备份、权限 `[Capability::FsPaths, Capability::ReadAsset]`、无贡献点、version `2.0.0-dev.1`）。`PortableMigrationPlugin::new(storages, assets, asset_staging, groups, workflows)` 构造期注入五个仓储；`invoke` 按 21 个 `portable.<method>` 分派，未知方法返回 `unknown_method`。模块划分按原文件一一对应（`assets.rs` 10 条 / `backup.rs` 4 条 / `references.rs` 7 条），原 13 个测试整体搬入 + 1 个 manifest 一致性测试，共 14 个。
- 根 `Cargo.toml` members 增 `crates/plugins/portable-migration`（显式路径，`validate.py` 不展开 glob）。

修改：

- `apps/desktop/src-tauri/Cargo.toml` 增 `plugin-portable-migration` path 依赖。
- `apps/desktop/src-tauri/src/lib.rs` setup 在 cloud-browser override 之后注册 `PortableMigrationPlugin::new(storages.clone(), assets.clone(), asset_staging.clone(), groups.clone(), workflows.clone())`。
- `apps/desktop/src-tauri/src/commands/{portable_assets,portable_backup,portable_references}.rs` 全量改写为薄包装（原 909/492/826 行 → 约 190/80/150 行）：命令名、入参、返回结构不变，统一 `state.kernel.read().await.invoke("portable-migration", "portable.<method>", payload)` + `serde_json::from_value`；`Portable*`/`Staged*` 类型改由插件模块 `pub use` 再导出（加 `#[allow(unused_imports)]`，因为它们只作契约再导出）。四条原无 `state` 参数的纯读命令（`inspect_portable_asset_manifest`、`inspect_portable_storage_manifest`、`inspect_portable_reference_manifest`、`inspect_portable_group_mapping`）补 Tauri 注入的 `State` 参数以便委托内核——前端不传该参数，调用方式不变。
- `crates/plugins/portable-migration/src/assets.rs`：`PortableBatchDecisionItem` 补 `Serialize`（内核薄包装 `json!` 需要它序列化）；`build_asset_preview` 等两处 `.collect::<Result<Vec<_>, String>>()?` 改 `.map_err(internal)?`（`?` 无法把 `String` 转 `PluginFailure`）。

验证：

- `cargo check --workspace --tests --offline` exit 0（仅剩 4 处既有告警：`storage-core` StorageErrorKind、`application` StorageId、`plugin_invoke` InvokeErrorCode、`integrations` HttpRequest.method）。
- `cargo test -p plugin-portable-migration` → **14 passed, 0 failed**。
- 静态门全绿：`validate.py`（21 migrations/17 tables/members OK/1.4.16）、`check_contracts.py`（前端 99 / Rust 100 / 注册 100）、`check_plugin_contracts.py`（14/14/9）、`check_kernel_deps.py`、`check_docs_site.py`（16）、`check_workflow_action_pins.py`（55）、`check_release_version.py`（1.4.16，Cargo.lock 28/28）、`check_tauri_dependency_family.py`（tauri 2.11.5）；`check_user_flow.py` → `USERFLOW_CHECKS total=642 failed=0`。
- 本机 Rust 工具链接线完成：`rustup set default-host x86_64-pc-windows-gnu`、`rustup default 1.98.1-x86_64-pc-windows-gnu`、用户环境写入 `RUSTUP_HOME=D:\rust\rustup`/`CARGO_HOME=D:\rust\cargo` 与 `PATH += D:\rust\cargo\bin`；项目内不再需要 `RUSTUP_TOOLCHAIN` 覆盖，`rust-toolchain.toml` 的 `channel = "1.98.1"` 现在落到 gnu 版本。


## 2026-11-19 — 插件化 P2：cloud-browser 迁移

起始 `main@551be54`（reconcile 已推送）。本轮把 `cloud-browser` 组 13 条命令迁入独立插件，宿主侧依赖经注入 trait 解耦：

新增：

- `crates/plugins/cloud-browser/{Cargo.toml,src/lib.rs}`（约 1600 行）：`plugin-cloud-browser`，`PLUGIN_ID="cloud-browser"`，`manifest()` 对齐 `crates/kernel/src/builtin.rs:185-195`（权限 `[Capability::Network]`、贡献 `page.gallery`）。插件不依赖 tauri，宿主侧依赖由两个注入 trait 提供：`TaskEventSink::emit_task`（替代 `emit_task`）与 `GalleryDeleteRunner::run_gallery_delete`（替代 `run_gallery_delete_plugins`）。13 个业务方法（`browse_storage` … `queue_batch_rename_storage_entries`）与原 `commands/storage_entries.rs` 逐字同口径；纯函数辅助（路径归一化、批名渲染、私有预览签名、批量边界 1–100）一并迁入。后台批量改为 `TaskEngine::create` + `tokio::spawn`（替代 `tauri::async_runtime::spawn`），新增 `respawn_cloud_batch_task` 供 `retry_task` 复用。测试模块 9 个纯函数用例。
- 根 `Cargo.toml` members 增 `crates/plugins/cloud-browser`（显式路径，`validate.py` 不展开 glob）。

修改：

- `apps/desktop/src-tauri/src/commands/storage_entries.rs`：1034 → 约 250 行薄包装，13 条命令委托 `kernel.invoke("cloud-browser", "cloud.<method>", payload)`；`cancel_task` 保留内核；`retry_task` 保留校验（kind/status/attempt/requeue），末步改委托 `cloud.respawn_batch_task`。
- `apps/desktop/src-tauri/src/commands.rs`：`load_ai_settings` / `run_enabled_plugins_for_hook` 拆出 `_with(settings, credentials)` / `_with(plugin_repo, settings, credentials, …)` 版本供插件钩子复用（参数名用 `plugin_repo` 以免遮蔽同名子模块）；新增 `AppTaskEventSink`（包 `AppHandle`，实现插件 `TaskEventSink`）与 `AppGalleryDeleteRunner`（实现插件 `GalleryDeleteRunner`）；`StorageEntryView` / `BatchStorageFailureView` / `BatchStorageOperationView` 补 `Deserialize`。
- `apps/desktop/src-tauri/src/lib.rs` setup：在 reconcile override 后注册 `CloudBrowserPlugin`，注入 `AppTaskEventSink` / `AppGalleryDeleteRunner`。
- `apps/desktop/src-tauri/Cargo.toml` 增 `plugin-cloud-browser`、`async-trait` 依赖。
- `PrivateImagePreview.mime_type` 由 `&'static str` 改为 `String`（serde 反序列化 owned JSON 所需，线上 JSON 格式不变）。
- `scripts/check_user_flow.py`：10 条 cloud 断言（cloud delete/move/rename 的 Deployment 状态、应用核心委托、批量边界与模板、gallery-delete 钩子、持久化任务 kind、批处理协作停止）改指向 `crates/plugins/cloud-browser/src/lib.rs`，条件与标签不变，未放宽任何检查；新增 `cloud_browser_plugin` 变量绑定；自指纹行更新为 2589 行。

验证（本机 gnu 工具链，`RUSTUP_TOOLCHAIN=1.98.1-x86_64-pc-windows-gnu` + `D:\mingw64\mingw64\bin`）：

- `cargo check --workspace --tests --offline` → exit 0，仅剩既有 3 告警（`storage-core` StorageErrorKind、`application` StorageId、`plugin_invoke` InvokeErrorCode）。
- `cargo test -p plugin-cloud-browser -p plugin-reconcile -p plugin-workflow -p plugin-publish-strategy -p provider-registry -p remote-index -p kernel -p plugin-host` → 6/9/4/2/27/4/3，合计 55 项 0 失败。
- 静态门（`D:\tools\python312\python.exe`）：`validate.py`、`check_contracts.py`（99/100/100）、`check_plugin_contracts.py`（14/14/9）、`check_kernel_deps.py`、`check_docs_site.py`（16）、`check_workflow_action_pins.py`（55）、`check_r2_live_workflow.py`（10）、`check_tauri_dependency_family.py`、`check_user_flow.py`（642 条对齐工作区，仅未提交时的 HEAD-blob 自指断言，提交后转绿）全过。
- `crates/plugins/cloud-browser/Cargo.toml` 的 `version` 改 `version.workspace = true`，消除 `check_tauri_dependency_family` 的版本不同步告警。

## 2026-11-19 — 插件化 P2：reconcile 迁移与门禁随源码搬位

起始 `main@5c14940`（provider 工厂抽取已推送）。本轮把 reconcile 组 4 条命令迁入独立插件，并把门禁断言从被搬走的源码改指向新位置：

新增：

- `crates/remote-index/{Cargo.toml,src/lib.rs}`（371 行）：扫描核心 `sync_one_storage` / `finish_and_report` / 预算记账 / `RemoteIndexSyncView` 从 `commands/remote_index.rs` 迁出，成共享 crate（`cloud-browser` 与 `reconcile` 共用）。
- `crates/plugins/reconcile/{Cargo.toml,src/lib.rs,src/sweep.rs,src/cadence.rs}`：`plugin-reconcile`，`PLUGIN_ID="reconcile"`，invoke 分派 `reconcile.run_sweep`/`get_settings`/`set_settings`/`get_history`，`start_background` 自持定时器；`cadence.rs` 由原 `reconcile_cadence.rs` 原样复制；`sweep.rs` 用 `SweepDeps<'a>` 显式依赖替代 `&AppState`。补回迁移时漏移植的两个测试（`a_default_install_never_sends_probes_from_the_timer`、`an_unreadable_history_row_degrades_to_nothing_recorded_rather_than_zero`）。

修改：

- `commands/reconcile.rs` 1094 → 80 行薄包装；`commands/remote_index.rs` 391 → 72 行薄包装；`services/provider_factory.rs` 的 `provider_registry()` 返回 `Arc<ProviderRegistry>`；`lib.rs` 提升 `journal` 局部变量、注册 `ReconcilePlugin`、`start_background()` 取代旧调用；删 `src/reconcile_cadence.rs`；根 `Cargo.toml`/`src-tauri/Cargo.toml` 补两条 path 依赖；`scripts/check_user_flow.py` 断言改指向 `crates/plugins/reconcile/src/{sweep,cadence,lib}.rs` 与 `crates/remote-index/src/lib.rs`，并把自指纹行更新为 2588 行。
- `docs/PLUGIN_COMMAND_MAP.md`：`reconcile` 段补 P2 落地、`cloud-browser` 段补 `remote-index` 预置说明。

验证（本机 gnu 工具链）：

- `cargo check --workspace --tests --offline` → exit 0（仅既有告警）。
- `cargo test -p plugin-reconcile -p remote-index -p kernel -p plugin-host -p provider-registry` → 27 + 6 + 4 + 3 通过。
- 静态门：`validate.py`、`check_contracts.py`（99/100/100）、`check_plugin_contracts.py`（14/14/9）、`check_kernel_deps.py`、`check_docs_site.py`（16）、`check_workflow_action_pins.py`（55）、`check_release_version.py`（26/26）、`check_tauri_dependency_family.py` 全过。

未决：`check_user_flow.py` 的 HEAD-blob 指纹断言须在提交后才绿；桌面端 `provider_factory` 二进制测试仍只能等云端 MSVC CI。

## 2026-11-17 — 插件化 P2：async 插件契约、diagnostics 迁移与内核装配

起始 `main@f58e601`（P1 提交之上）。本轮把插件调用改为异步、落地第一个真实插件，其余插件仍为占位实例：

新增文件：

- `docs/adr/0005-async-plugin-invoke.md`：异步 `invoke` 的动机（同步签名无法 `await` 仓储、`block_on` 在 runtime 内 panic）、决策与后果。
- `crates/plugins/diagnostics/{Cargo.toml,src/lib.rs}`：`plugin-diagnostics`，实现 `diagnostics.get`（与 1.4.16 `get_system_diagnostics` 逐字段对齐，camelCase JSON）。

修改文件：

- `crates/kernel-api`：`BuiltinPlugin::invoke` 改 `async_trait`（`&self, method, payload`），依赖加 `async-trait`。
- `crates/plugin-host`：`invoke` async；新增 `register_override`（替换同 id 实例、保留清单/开关，未知 id → `HostError::UnknownPlugin`）；`#[tokio::test]`。
- `crates/kernel`：`invoke` async、`register_override` 包装；`PendingPlugin`/`DiagnosticsPlugin` 的 impl 改 async。
- `apps/desktop/src-tauri`：`AppState.kernel` 改 `tokio::sync::RwLock`；setup 先构造仓储/任务引擎，再 `register_override(DiagnosticsPlugin)`，最后填 `AppState`；`plugin_invoke` 命令 async；`get_system_diagnostics` 改为 `plugin_invoke("diagnostics","diagnostics.get")` + `serde_json::from_value`（视图加 `Deserialize`）。
- `Cargo.toml`：members 加 `crates/plugins/*`；`apps/desktop/src-tauri/Cargo.toml` 加 `plugin-diagnostics`。
- `scripts/check_kernel_deps.py`：ALLOWED 增 `async-trait`（kernel-api/plugin-host/kernel）。

验证（本机）：

- `npx tsc -b`（`apps/desktop`）→ exit 0。
- `py -3 scripts/check_kernel_deps.py` → `kernel deps ok (3 crates checked)`。
- `cargo check`（rust 1.98.1，`D:\rust`）→ **失败**：`linker link.exe not found`（本机无 MSVC C++ 工具链，VS 2022 BuildTools 未装 VC 组件）。Rust 改动未编译（U），交云端 CI。

### 续：ai-assistant 迁移、CI 静态门修复

- `crates/plugins/ai-assistant`（`plugin-ai-assistant`）：设置读写 + 凭据库 + 工作流规划；`commands/plugins.rs` 的 `get_ai_settings`/`save_ai_settings`/`ai_plan_workflow` 改为委托 `kernel.invoke("ai-assistant", …)`，原实现删除（单一实现）。
- `Cargo.toml` members 由 `crates/plugins/*` 改为显式两条：`validate.py` 不展开 glob，CI `Static validation` 即因此失败（run 44077969936）。
- diagnostics `appVersion` 改为构造期注入 `env!("CARGO_PKG_VERSION")`（产品版本），不再误报插件 crate 的 `2.0.0-dev.1`。
- 修复 pre-existing 静态门：`scripts/check_user_flow.py` 的 CHANGELOG 指纹行（2576/188,327/`2aee04b0…`）与 HEAD blob 不一致，按 `scripts/fingerprint_rows.mjs` 实测更新为 2583/189,008/`1d7221bb…`；`69ec25d` 起 CI 即红，非本轮引入。
- 本机验证（`D:\tools\python312\python.exe`）：`validate.py` OK（21 migrations / 17 tables / members OK / 1.4.16）；`check_contracts.py` OK（frontend 99 / Rust 100 / registered 100）；`check_user_flow.py` 642/642 OK；`check_plugin_contracts.py` OK（plugins=14, contributions=14, points=9）；`check_kernel_deps.py` OK。Rust 编译仍只能在云端 CI 做（U）。

### 续：CI `Rust check` 修错

- CI run 44082692431（`b325ce4`）静态门全绿、`Rust format` 绿；`Rust check` 报 `error[E0308]`：`crates/plugins/ai-assistant/src/lib.rs:33` 的 `label: "AI".to_string()` 与 `kernel-api` 的 `Contribution.label: Option<String>` 不符（`description` 同）。改为 `Some(...)` 并 `cargo fmt`。
- `check_plugin_contracts.py` 增加「已落地插件 crate 必须声明同名 `PLUGIN_ID` 与 `pub fn manifest()`」的扫描（`crates/plugins/<id>`）。
- 以上两项：`47e7413`、`74793b5` 本地提交；推送时 GitHub HTTPS 前三次反复 `Recv failure: Connection was reset` / `Failed to connect ... port 443`（`api.github.com` 可达、TCP 探测为 True），后台重试第 4 次成功，`9735f50..369c3bc`。CI run 44085904850（`74793b5`）`desktop-check` 全绿（26 步，含 `Rust check`、`Rust tests`、`Desktop build`、`Docs build`）。

状态：P2 首个插件迁移完成但未经编译验证；下一步按 `docs/PLUGIN_COMMAND_MAP.md` 迁移 provider/publish-strategy/workflow 组。


## 2026-11-18 — 插件化 P2：workflow 插件迁移与内核接线

起始 `main@0216ae1`（P2 前一提交之上）。本轮按映射表迁移 `workflow` 组（6 条命令），逻辑单份实现于插件 crate，`src-tauri` 命令改为薄包装：

新增文件：

- `crates/plugins/workflow/Cargo.toml`：package `plugin-workflow`（deps async-trait/domain/kernel-api/persistence-sqlite/serde_json/uuid，dev tokio）。
- `crates/plugins/workflow/src/lib.rs`：`PLUGIN_ID="workflow"`、`manifest()`（Native、`ReadAsset`、贡献 `page.workflows`）、`builtin_recipes()`（4 条配方与原 `commands.rs` 逐字一致）、`workflow_from_fields()`/`workflow_view()`（camelCase 映射），`invoke` 分发 `workflow.list_recipes` / `workflow.list_workflows` / `workflow.create_from_recipe` / `workflow.create_custom_workflow` / `workflow.set_default_workflow` / `workflow.delete_workflow`，未知方法 `unknown_method`；4 个单测。

修改文件：

- `Cargo.toml`：members 增 `crates/plugins/workflow`（显式路径，`validate.py` 不展开 glob）。
- `apps/desktop/src-tauri/Cargo.toml`：增 `plugin-workflow` 依赖。
- `apps/desktop/src-tauri/src/commands.rs`：删除 `RecipeDefinition`/`builtin_recipes`/`workflow_view`（迁移后无人引用）；六条 workflow 命令改为 `state.kernel.read().await.invoke("workflow", "workflow.<method>", payload)` + `serde_json::from_value`；`list_workflows` 保留 `resolve_default_publish_target`/`sync_system_default_pipeline` 前导逻辑；命令名、入参、返回结构对前端不变。
- `apps/desktop/src-tauri/src/lib.rs`：setup 在 ai-assistant override 之后注册 `WorkflowPlugin::new(workflows, storages, groups)`。
- `docs/PLUGIN_COMMAND_MAP.md`：`workflow` 段补「P2 落地（2026-11-18）」小节。

核对与验证（本机实跑）：

- `D:\tools\python312\python.exe scripts\validate.py` → `JSON/TOML: OK | SQLite migrations: 21 OK | tables: 17 | workspace members: OK | version alignment: 1.4.16`。
- `check_plugin_contracts.py` → `plugin contracts ok (plugins=14, contributions=14, points=9)`（新增插件 crate 扫描通过）；`check_kernel_deps.py` OK；`check_contracts.py` → 前端 99 / Rust 100 / 注册 100；`check_user_flow.py` → 642/642。
- `cargo fmt --all`（rustc 1.98.1，`D:\rust`）已执行，未额外改动工作区。
- `cargo metadata --offline` 更新 `Cargo.lock`（+14 行，含 `plugin-workflow`）。
- **Rust 编译（后续已落地，见下节）**：本机无 MSVC 链接器（`link.exe not found`）；尝试 gnu 目标工具链 `1.98.1-x86_64-pc-windows-gnu`，该工具链安装不完整（`missing manifest in toolchain`），`rustup toolchain install ... --force` 前台 600s 未完成，转后台任务 `pwsh-b144307182314dd9`；该后台任务最终退出码 0，`1.98.1-x86_64-pc-windows-gnu` 安装完成，本地编译通道随之打通。

## 2026-11-18 — 插件化 P2：publish-strategy 插件迁移与本地编译通道

起始 `main@cba817a`（workflow 插件已推送）。本轮迁移 `publish-strategy` 组 4 条命令中的 3 条群组 CRUD，并打通本地 Rust 编译验证：

新增文件：

- `crates/plugins/publish-strategy/Cargo.toml`：package `plugin-publish-strategy`（deps async-trait/kernel-api/persistence-sqlite/serde_json/uuid，dev chrono+tokio）。
- `crates/plugins/publish-strategy/src/lib.rs`：`PLUGIN_ID="publish-strategy"`、`manifest()`（`ReadAsset`+`ProviderConfig`，贡献 `page.publish` + `strategy.primary`，取值对齐 `crates/kernel/src/builtin.rs:164-177`）、`PublishStrategyPlugin::new(storages, groups)`、`group_view()`（camelCase）、`create_group()`（校验与 1.4.16 `create_storage_group` 同口径：name、strategy 枚举、≥2 成员、唯一存储、单 primary、存在且 enabled）、`list_groups()`、`delete_group()`（只删群组）；私有访问意图校验 `storage_requests_private` + `validate_group_access_intents` 搬入插件；`invoke` 分发 `publishStrategy.create_group` / `publishStrategy.list_groups` / `publishStrategy.delete_group`，未知方法 `unknown_method`；2 个单测（manifest 校验、私有/公开混组拒绝）。

修改文件：

- `Cargo.toml`：members 增 `crates/plugins/publish-strategy`。
- `apps/desktop/src-tauri/Cargo.toml`：增 `plugin-publish-strategy` 依赖。
- `apps/desktop/src-tauri/src/commands.rs`：`create_storage_group`/`list_storage_groups`/`delete_storage_group` 改薄包装，委托 `publishStrategy.*`；删除迁移后无人引用的 `storage_group_view`；`delete_storage_group` 保留内核默认目标守卫、`sync_system_default_pipeline`、`cleanup_legacy_workflows_referencing_target` 前导逻辑（系统默认管线职责）。`repair_asset` 因依赖 provider 工厂与 `tauri::AppHandle` 任务事件，暂留内核，待 P3 抽 provider factory 后再迁。
- `apps/desktop/src-tauri/src/lib.rs`：setup 在 workflow override 之后注册 `PublishStrategyPlugin::new(storages, groups)`。
- `docs/PLUGIN_COMMAND_MAP.md`：`publish-strategy` 段补「P2 落地（2026-11-18）」小节。
- 边界序列化补全：`commands.rs` 中 `CreateStorageGroupInput`/`CreateStorageGroupMemberInput`/`CreateWorkflowFromRecipeInput`/`CreateCustomWorkflowInput` 增 `Serialize`，`StorageGroupMemberView`/`StorageGroupView`/`RecipeView`/`WorkflowView` 增 `Deserialize`（薄包装需要双向 JSON 转换；结构体字段不变，前端契约不变）。

核对与验证（本机实跑）：

- 工具链：`rustup toolchain install 1.98.1-x86_64-pc-windows-gnu --profile minimal --force` 后台任务退出码 0，`1.98.1-x86_64-pc-windows-gnu` 可用；编译时 PATH 前置 `D:\mingw64\mingw64\bin`（gcc 链接器），固定环境 `RUSTUP_HOME=D:\rust\rustup`、`CARGO_HOME=D:\rust\cargo`、`RUSTUP_TOOLCHAIN=1.98.1-x86_64-pc-windows-gnu`（`stable-msvc` 已损坏，禁用）。
- `cargo check -p plugin-publish-strategy -p plugin-workflow -p kernel -p plugin-host -p kernel-api --tests` → exit 0。
- `cargo check --workspace --tests` → exit 0（仅剩既有告警：`storage-core` 的 `StorageErrorKind`、`application` 测试的 `StorageId`、`commands/plugin_invoke.rs` 的 `InvokeErrorCode`、`commands/integrations.rs` 的 `HttpRequest.method`，均非本轮引入）。
- `cargo fmt --all` 已执行；`cargo metadata --offline` 更新 `Cargo.lock`（含 `plugin-publish-strategy`）。

状态：publish-strategy 插件已接线并本地静态验证，未提交推送。下一步按映射表继续迁移（`reconcile`/`cloud-browser`/`portable-migration`/`integrations-os`，以及 P3 的 provider 插件与 DDL）。

## 2026-11-18 — 插件化 P2：provider 工厂抽取（注册表 + 三个 provider 插件）

起始 `main@7a1d0a2`（publish-strategy 插件已推送）。本轮把 `apps/desktop/src-tauri/src/services/provider_factory.rs` 的 `match provider_key` 硬编码拆为可注册的构造器表：

新增文件：

- `crates/provider-registry/{Cargo.toml,src/lib.rs}`：`CredentialReader`（`read_json` 返回 `serde_json::Value`，泛型方法会破坏 dyn 兼容性）、`ProviderBuildContext{record, credentials}`、`trait ProviderConstructor{ provider_keys, build }`、`ProviderRegistry`（按键查表、缺凭据引用先失败、未注册键用调用方文案）；3 个单测。
- `crates/plugins/provider-github/{Cargo.toml,src/lib.rs}`：`PLUGIN_ID="provider-github"`，`manifest()`（Native，权限 Network/Secret/ProviderConfig，贡献 `provider.github`）、`GitHubProviderConstructor`（键 `["github"]`）、`ProviderGitHubPlugin`（`BuiltinPlugin`，invoke 返回 `unknown_method`）；3 个单测。
- `crates/plugins/provider-gitee/{Cargo.toml,src/lib.rs}`：同形，键 `["gitee"]`、`GiteeProviderConstructor`；3 个单测。
- `crates/plugins/provider-opendal-extra/{Cargo.toml,src/lib.rs}`：`PLUGIN_ID="provider-opendal-extra"`，贡献 `provider.oss`/`provider.cos`/`provider.webdav`，`OpenDalExtraConstructor`（键 `["oss","cos","webdav"]`，按 `provider_key` 分发 `OpenDalStorage::oss/cos/webdav`）；3 个单测。

修改文件：

- `apps/desktop/src-tauri/src/services/provider_factory.rs`：删原 `CredentialReader` 定义与六个存储构造分支，改为查表薄壳；新增 `BuiltinS3Constructor`（宿主保留 `r2`/`s3` 兜底）与 `provider_registry()`（`OnceLock` 惰性注册宿主兜底 + 三个插件构造器）；`build_provider` 签名与错误文案不变，`commands.rs`/`cli.rs` 调用点不动。
- `apps/desktop/src-tauri/src/lib.rs`：setup 在 publish-strategy override 之后、`AppState` 构造之前，注册三个 provider 插件实例。
- `Cargo.toml` / `apps/desktop/src-tauri/Cargo.toml`：members 与依赖补 `provider-registry` 与三个 provider 插件（显式路径）。
- `docs/PLUGIN_COMMAND_MAP.md`：内核命令表后补「P2 落地（2026-11-18）— provider 构造抽取」说明。

核对与验证（本机实跑）：

- `cargo check --workspace --tests --offline` → exit 0（gnu 工具链）。
- `cargo test`（`provider-registry`、三个 provider 插件、`plugin-workflow`、`plugin-publish-strategy`、`kernel`、`plugin-host`）→ 全部通过。
- `cargo test -p image-hosting-platform-desktop provider_factory` 无法在本机跑：测试二进制以 gnu 工具链链接，加载失败 `STATUS_ENTRYPOINT_NOT_FOUND (0xc0000139)`，交云端 CI（MSVC）判定。
- 静态门：`validate.py`、`check_plugin_contracts.py`（14/14/9）、`check_kernel_deps.py`、`check_contracts.py`（前端 99 / Rust 100 / 注册 100）、`check_user_flow.py`（642/642）全过。

状态：provider 工厂抽取已落地并本地静态验证，未提交推送。`reconcile`/`cloud-browser`/`repair_asset` 原先被阻塞的迁移（依赖 provider 构造）现在可以启动。

## 2026-11-16 — 插件化 P1：内核契约 crate、plugin_invoke、前端 registry

起始 `main@374de7f`（P0 文档提交之上），未改产品行为。本轮按「P1 只改传输与注册方式，不改命令名」执行：

新增文件：

- `crates/kernel-api/src/lib.rs`：清单 v2 类型（`PluginId`/`PluginKind`/`Capability` 8 值/`ContributionPoint` 9 值/`PluginManifestV2::validate`/`PluginFailure`/`PluginInvokeError`/`BuiltinPlugin` trait），7 个单测。
- `crates/plugin-host/src/lib.rs`：`PluginHost`（注册、启用/禁用、贡献查询、`plugin_invoke` 分发、错误码补齐），4 个单测。
- `crates/kernel/src/lib.rs` + `builtin.rs`：14 个内置插件清单与实例（`native` 校验、`default_enabled=true`），`Kernel::with_builtin_plugins()`、`provider_owner()`；`diagnostics.get` 返回静态状态，其余方法 `unknown_method`；4+2 个单测。
- `apps/desktop/src-tauri/src/commands/plugin_invoke.rs`：Tauri 边界，锁中毒映射 `internal`。
- `apps/desktop/src/plugin-ui/{types,registry}.ts`、`PageHost.tsx`：7 个页面映射（内核 4 + 插件 3），`import.meta.glob` 收集插件入口。
- `scripts/check_kernel_deps.py`：三个新 crate 的依赖方向（只允许 workspace 基础依赖）。
- `scripts/check_plugin_contracts.py`：14 插件/14 贡献/9 贡献点、schema 顶层属性与权限枚举、ADR/registry/`plugin_invoke` 存在性。

修改文件：

- `Cargo.toml`（members +3）、`apps/desktop/src-tauri/Cargo.toml`（deps+2）、`lib.rs`（`AppState.kernel`、setup 装配、handler +1）、`commands.rs`（模块导出）；`App.tsx` 改用 `<PageHost/>`。
- `docs/PLUGIN_COMMAND_MAP.md`：P1 新增 `plugin_invoke` 后 100 条（内核 38），补 P1 落地与偏差说明。
- `.ai/baseline/2026-11-16-p1.md`：P1 静态基线（crate 12,642 行、src-tauri 23 文件/14,232 行、前端 66 文件/9,139 行、100 命令、98 处 `invoke(`）。

核对与验证（本机实跑）：

- `npx tsc -b`（`apps/desktop`）→ exit 0。
- `py -3 scripts/check_kernel_deps.py` → `kernel deps ok (3 crates checked)`。
- `py -3 scripts/check_plugin_contracts.py` → `plugin contracts ok (plugins=14, contributions=14, points=9)`。
- `py -3 scripts/check_contracts.py` → `frontend invokes: 99 | Rust commands: 100 | registered: 100`（OK）。
- `py -3 scripts/check_workflow_action_pins.py` → 55 refs passed。

缺口与限制：

- 本机无 `cargo`/`rustc`，三个新 crate 与 `plugin_invoke` **未编译**（按 AGENTS.md 交云端 CI 验证，U 级）。
- 本机 Python 3.10 缺 `tomllib`，`validate.py`/`check_tauri_dependency_family.py`/`check_release_version.py` 无法本地运行（CI 环境跑）；`check_user_flow.py` 的 640 条流程未跑。
- `page.workflows` 已在清单声明但未映射 UI（迁移前该页从未渲染，P2 随 workflow UI 迁移补齐）。
- 未推送、未新建分支；DDL 与 2.0.0 仍未授权。

## 2026-11-16 — 插件化 P0：边界 ADR、manifest v2 契约、命令映射与静态基线

起始 `main@69ec25d7a86a0830ad17cc330662fa83218dfb44`（1.4.16），改动前工作区干净（`git status --short` 仅本轮新增文件）。用户批准「内核 + 内置插件」边界与「v1 只做内置插件、第三方放 v2」，要求按阶段执行；本轮执行 P0，不改任何产品代码、不构建、不推送。

新增文件：

- `docs/adr/0001-kernel-boundary.md`：内核保留「应用壳/更新器/插件宿主/存储 port+凭据+S3 兜底/发布闭环/任务队列与 SQLite/基础 UI/CLI 与 Local HTTP 骨架」，其余 14 个内置插件承接；拒绝微内核、feature flag、纯文档三种替代。
- `docs/adr/0002-plugin-manifest-v2.md`：`api_version/schema_version=2`，宿主兼容 v1 声明式清单；`contributes` 白名单 9 键；权限新增 `provider_config`、`fs_paths`；v1 不加载磁盘代码，`native` 必须随构建编入。
- `docs/adr/0003-command-dispatch.md`：内核命令保留原名并收敛 ≤30 条；插件命令统一 `plugin_invoke(plugin_id, method, payload)`，错误码固定 6 种，审计不记录 payload 原文；`check_contracts.py` 改为「内核白名单 + 插件 manifest」双向对账。
- `docs/adr/0004-ui-slots.md`：5 个 slot（`nav.main`/`page.main`/`settings.section`/`settings.storage`/`tray.menu`），构建期 `import.meta.glob` 收集插件入口，禁用即注销；离线可用、不远程加载 UI。
- `docs/schemas/plugin-manifest-v2.schema.json`：JSON Schema 2020-12，15 个顶层属性、9 类贡献点，相对路径禁止 `..`，命令/页面/路由 id 有正则约束。
- `docs/PLUGIN_COMMAND_MAP.md`：99 条 `#[tauri::command]` 逐条归属（内核 37、portable-migration 21、cloud-browser 14、integrations-os 9、workflow 6、publish-strategy 4、reconcile 4、ai-assistant 3、diagnostics 1），含来源文件、P4 收敛动作与契约检查口径。
- `scripts/backup_db.ps1`：默认备份 `%APPDATA%\dev.multicloud.publisher\publisher.sqlite3`（路径与 `apps/desktop/src-tauri/src/lib.rs:87-89` 一致），校验 SQLite 文件头、复制 WAL/SHM、输出 SHA256 边车、默认保留 30 天。
- `scripts/baseline_metrics.py` + `.ai/baseline/2026-11-16.md`：静态基线（crate 11,513 行、src-tauri 14,195 行/22 文件、前端 63 文件/9,049 行、99 命令、98 处 `invoke(`、8 页面、144 docs、64 scripts）。

核对与验证（本机实跑）：

- `docs/schemas/plugin-manifest-v2.schema.json` 用 Python `json.load` 解析通过；命令名覆盖检查 99/99（无遗漏）。
- `py -3 scripts/baseline_metrics.py --out .ai/baseline/2026-11-16.md` 成功，输出 `command_total=99`、`invoke_total=98`。
- `scripts/backup_db.ps1` 用 PowerShell Parser 做语法校验通过；未对真实库执行（需用户在场并另行确认运行的应用版本）。
- `docs/PLUGIN_FIRST_ARCHITECTURE.md` 的数字与附录 A 已按同一口径修正（前端 98 处 `invoke(`，泛型写法另 3 处；原始行口径）。

缺口与边界：

- **运行时性能基线未采集**：发布 p95、冷启动、RSS、安装包体积需真实构建与目标环境，按 `AGENTS.md` 由云端 CI 采集；本轮不伪造数值，P4 复测时补齐同一口径。
- DDL（`plugin_state`、`plugin_capabilities`）与版本号 2.0.0 **仍未授权**，P0 未触库、未改版本号。
- 本轮未执行 `validate.py` / `check_user_flow.py` 全量（无代码变更，且部分检查依赖构建产物）；P1 起每阶段全量跑。
- 本地提交未推送；工作区新增文件将在提交报告中给出 SHA 与 Diff。

## 2026-11-13 — SignPath MSI Artifact Configuration draft grounded in release sample

当前仓库 `main` / HEAD `0999e0496bfc758dca66466e2be384144738976c` 与 `origin/main` 一致；改动前工作区干净。GitHub REST `check-runs` 初次读取时 `desktop-check` 仍 in_progress；随后复查显示 `strict-manifest-and-source-alignment` 与 `desktop-check` 均 completed/success（desktop-check 于 2026-11-13 09:23:36Z 结束）。此状态只属于改动前 SHA；未覆盖本条记录的未提交改动。状态查询链接：[commit checks](https://github.com/159357yangjun/Mirror_Cloud/commit/0999e0496bfc758dca66466e2be384144738976c/checks)。

下载公开 v1.4.16 MSI（21,057,536 bytes）并通过 Windows Installer COM 数据库只读查询 `Property` 和 `File` 表，没有安装或执行它。包身份为 Mirror Cloud 1.4.16，唯一 File 项是 `image-hosting-platform-desktop.exe`，文件版本 1.4.16.0、表中大小 43,947,008 bytes；下载字节 SHA256 `be757d7cfdd6a08220b4a618ee53f0ca73365c2c94df85d9e6de7ee986305dbc`，Windows 报 MSI `NotSigned`。当前 `D:\Mirror Cloud\image-hosting-platform-desktop.exe` 同样报告 `NotSigned`。此样本仅覆盖 v1.4.16 MSI/当前安装程序，不代表未来签名候选。

根据该包结构新增 `docs/SIGNPATH_MSI_ARTIFACT_CONFIGURATION.xml`：根节点按 workflow 上传的 installers ZIP 结构，签名唯一 `*-setup.exe`；在 `*.msi` 内先验证唯一 `image-hosting-platform-desktop.exe` 的 Authenticode，再签外层 MSI。新增 `docs/SIGNPATH_APP_EXE_ARTIFACT_CONFIGURATION.xml`，按实际安装 EXE 的版本资源约束产品名、文件/产品版本、公司名和版权信息。两个 XML 都已通过 SignPath 官方 v1 XSD 校验。配置仍是草案，必须上传 SignPath，检查解析后的文件结构/签名目标，并在实际测试与正式策略下分别试验。同步移除 `release.yml` 中给 installers Artifact Configuration 传入未声明/未使用的 `version` 参数；应用 EXE 配置仍传入其 `version` 参数。未请求签名、未启用 SignPath、未生成签名候选。

调整了 `docs/CODE_SIGNING_LICENSE_INVENTORY.md` 与 `docs/SIGNPATH_APPLICATION_DRAFT.md`，将对真实 MSI 的发现及边界写清；没有声称 NSIS、未来候选或所有依赖已完成 SBOM 审查。此前 v1.4.16 Release 正文只有 Full Changelog，用户授权后使用本机 Git Credential Manager 已有 GitHub 凭据通过 Releases API 加入代码签名政策链接；没有打印或持久化凭据，随后以公开 Release API 复核链接和原 changelog 均在。

SignPath 文档显示，MSI 可做深度签名；Artifact Configuration 的验证指令可验证嵌套文件，并应在签名指令前运行。参考：[deep-signing syntax](https://docs.signpath.io/artifact-configuration/syntax)、[artifact configuration](https://docs.signpath.io/artifact-configuration/)、[GitHub action inputs](https://github.com/SignPath/github-action-submit-signing-request/blob/main/action.yml)。

为加强可验证构建，给 `release.yml` 增加 GitHub `actions/attest@v4.2.2`（固定到官方标签解析出的 commit `1e69f48acb82d1966a394da916b4c1698aa569d6`），在 Authenticode 与 update-manifest 完成后对 `release/*` 逐文件生成构建来源证明。顶层增加 `attestations: write`、`id-token: write`、`artifact-metadata: write`。对应源码 `4a517bbc2431b9a216b3b3e868e6daad2927dcfe` 的 GitHub `desktop-check` 与 `strict-manifest-and-source-alignment` 均 completed/success；但这两个检查没有执行手动发布工作流中的 attestation 运行时，也没有用 `gh attestation verify` 独立验证真实候选资产。参考：[actions/attest](https://github.com/actions/attest)、[GitHub artifact attestations](https://docs.github.com/en/actions/concepts/security/artifact-attestations)。

随后提交 `4b7f38e09807274e78f69c735182729a8696f59d` 的完整 CI 与 strict-manifest/source-alignment 均通过。通过 GitHub Actions REST workflow_dispatch 触发候选 run `43406205980`，`sign_with_signpath=false`，无 tag、不发布 Release。Windows 打包、release-file 上传、依赖锁上传及 `Attest final release artifacts` 均 success；`publish-release` skipped 为预期。run URL: https://github.com/159357yangjun/Mirror_Cloud/actions/runs/43406205980。

随后仅更新验证记录的提交 `7ae831039695efdc7fec534c96a80be9b296c5e9` 同样已获得 `desktop-check` 与 `strict-manifest-and-source-alignment` completed/success。

用 GitHub CLI v2.104.0（Windows x64 ZIP SHA256 `08c06d10482f12c478018cd259f64acbd5f625712cadf331aad19ba973c879e5`）从工件 ZIP 解出 6 个候选文件，逐个运行 `gh attestation verify`，限制 `--repo 159357yangjun/Mirror_Cloud`、`--signer-workflow 159357yangjun/Mirror_Cloud/.github/workflows/release.yml` 和 `--source-ref refs/heads/main`；六项验证全部通过。setup EXE SHA256 `785de3771e5685d2fff6391aec5c319b62ff679c86f1b6e854a08e944d159ffa`，MSI SHA256 `33b08348208de1886271b9f2d395a56ef65d648fb51bc7fb92e6113c2e1379a5`；source ZIP、SHA256SUMS、update manifest 与 `.sig` 也均通过。该验证只证明 GitHub workflow 来源，不是 Authenticode 签名；候选未安装。临时 CLI/工件文件残留于 `%TEMP%\mirror-cloud-attestation-43406205980`：PowerShell 清理操作两次被策略拒绝，尚未清理。

## 2026-11-13 — SignPath 发布签名链路准备中

重新核对当前仓库为 `main`、干净工作树、HEAD `ac49909915c0fb364b1a0ef46060943f87c24321`。GitHub 同 SHA CI run `43391911032` 状态 Success（4m38s，workflow desktop-check）；Docs Site run `43391911079` 状态 Success（build 44s、deploy 11s），无跳过。该 SHA 的 CI 检查不覆盖本条之后的未提交变更。

依 SignPath 官方 GitHub Trusted Build 文档，签名必须基于先上传到 GitHub Actions 的 artifact；OSSC 项目要求相关工作均在 GitHub-hosted runner，SignPath 应用要求正向 Origin Verification。官方 Artifact Configuration 文档说明 MSI 可进行嵌套 PE 验证/签名，并建议用真实样本生成后审查配置，排除不应由项目签名的第三方代码。Tauri 官方文档支持 `tauri build --no-bundle` 后用 `tauri bundle` 分离构建与打包。

在上述依据上，本地修改发布工作流以供配置后试跑：workflow_dispatch 可显式选择 SignPath；签名启用时先构建并提交应用 EXE，等待 SignPath 决策、验证签名后再打 NSIS/MSI，随后提交并验证两个最终安装包；SHA256 与 Ed25519 更新清单仍在已签包后生成。通过 SignPath 官方 v3 发布 commit `f6d04783b4569d051e0c80105fe66e82819d0092` 固定 submit action。未来 release notes 自动含签名政策和隐私页链接。

npm 锁清单初查：桌面112项、网站376项，均有 lockfile license 字段。发现网站工具链 transitive `mdn-data` 两项为 CC0-1.0；OSI 未将 CC0 纳入 approved list，FAQ 记录其申请未获批准且不建议以 CC0 发布软件。它们经 css-tree 用于网站构建，当前未证实被打进桌面二进制；需让 SignPath 确认网站构建依赖是否在“all components”范围。详细表与边界写入 `docs/CODE_SIGNING_LICENSE_INVENTORY.md`。完整 Rust/打包依赖许可证审查、单人 author/reviewer/approver 能否被接受、GitHub/SignPath MFA 状态和候选 Authenticode 验收均未证明。

本地另准备 `docs/SIGNPATH_APPLICATION_DRAFT.md`，包括项目公开信息、申请描述、签名范围及需向 SignPath 提问的单人角色/CC0范围事项；联系人、MFA状态和账户信息留空，不假设或代填用户个人信息。

CI 配置改动现已提交并推送为 `4639d53b8e606c4d220812f9dea9e7ca31fa181e`。同 SHA 云端 CI run `43394223751` 已 completed/success；Rust format/check/tests、桌面构建、Docs build、Action 引用校验等必跑步骤成功，两个仅在失败时上传日志的步骤按条件 skipped。CI 是 `ci.yml` 工作流结果，未签名 release fallback 与真实 SignPath 分支仍未由 `release.yml` 实际构建。

## 2026-11-09 — 1.4.16 正式发布核验完成

常规构建 42465027752 第五次在 WiX 下载遇 HTTP 504。一次性恢复工作流 eeb72240764f3afcd82a6a7ab2aaa42148c8ed2b 检出原不可变标签及源码，经 GitHub 官方资产 API 取得 NSIS、WiX 和插件并锁定哈希。原签名、双安装器冒烟和发布流程均执行成功，恢复构建 42470278680、构建任务 128699193487、发布任务 128701480885。移除一次性工作流，常规工作流未改动。

公开 latest 为 v1.4.16。六项公开下载资产与云端工件及 GitHub SHA256 一致，固定公钥 Ed25519、506 个源码文件及三把构建锁独立核验通过。正式 NSIS 16,535,392 B，SHA256 d84b6578be11d77f63ac6749a086601099b64b8b0e40e87ef6fd248fab9e308a，区别于候选。证据在会话 outputs/formal-1.4.16-public-verification.json。D 盘验收覆盖已安装候选和真实桥接 CLI；正式包本机升级由用户执行。

## 2026-11-08 — 1.4.16 正式构建受依赖下载阻塞

G3记录 a782b9d425939980022901f2dfe3911f50ce2574 已推送，CI 42465024459 与七页 42465024309 成功。不可变正式标签 v1.4.16 对象 31b47e1f718c0121d6b6c4c9eef6b63d92f1c5a9 指向 0372e95dc44be57cee17eb1d36fa6804693d726d，标签CI 42465027747 成功。正式构建 42465027752 四次在 Build Windows bundles 因外部依赖下载 HTTP 504 失败，分别为 NSIS 3.11、WiX 3.14、Tauri NSIS 插件、WiX 3.14。发布步骤跳过，公开 latest 仍 v1.4.15。标签保留原目标，待下载恢复后重跑原任务。证据见会话 outputs/1.4.16-formal-publish-blocked.json。

## 2026-11-08 — 1.4.16 实际候选升级 G3 通过

用户授权接手覆盖安装、重启、合成图验证与发布。已确认无运行任务，正式 1.4.15 副本及最新 DPAPI 备份完整。旧独立候选关窗后仍在后台，已停止该进程。签名 NSIS 使用项目更新器参数安装退出0，D 盘程序与安装登记均为 1.4.16，已装 EXE SHA256 bbe418fa6a6e1c0bcac739a455699502e5d9b32e1f45e6a43f572a79c4862035，与 MSI 参考归一化后相同。

SQLite 完整性、9张业务表及原设置在新上传前完全一致，含17条资源和4个插件。默认Gitee、樱粉主题和壁纸可见。用安装后程序的 Typora CLI 将用户原链接和一张合成新图放入同一批次，退出0、两条链接按顺序返回，仅新增一条资源。保留云端测试图。验收基于现有用户环境，Typora 编辑器界面和公网访问未测。证据见会话 outputs/candidate-1.4.16-g3.json。

## 2026-11-08 — 1.4.16 正式发布准备及签名候选核验

用户要求正式发布 Typora 修复。更新桌面声明及13个 Cargo 锁工作区版本到 1.4.16，外部依赖保持原样。冻结源 0372e95dc44be57cee17eb1d36fa6804693d726d 的七项检查全部通过，见会话 outputs/1.4.16-ci.json。候选 42462704395 成功，正式发布步骤跳过。已独立核验 Ed25519、SHA256、六项资产、506个源码文件及三把构建锁。NSIS 16,536,665 B，SHA256 c3b790022c5e3a5564c99e7243f274e4004d63a83a73c9e601e27f4f39234670。

只读解包候选 MSI 并运行实际程序，截图同一 Gitee URL 原样返回、退出0，测试数据库未创建。用户选择自己安装候选并反馈。已复核正式1.4.15副本，数据库DPAPI备份已在内存恢复并检查18表。候选桥接复验不代替实际升级；G3待用户安装与验收，正式标签尚未创建。

## 2026-11-08 — Typora 网图误报签名候选已交付

用户授权推送 main 并打测试包。首轮 CI 42459487975 报 Rust 格式差异，按工件修正两处后冻结源 ed46b06004c3d472a45756da5714bdb07a033d9e。CI 42459705800/128666155903、原生Windows及SQLite 42459705823、七页 42459705822 均成功，三条 Typora Rust 回归在 CI 日志中通过。签名候选 42460108963/128667374189 成功，正式发布任务跳过。六资产、Ed25519、506个源码文件和三把构建锁核验通过。候选NSIS SHA256 9f840e7a249d4178cbee627b6a832076ca8f3001b90a3648d7a1f147d8fd76f9。

本机从已验证 MSI 的只读数据库提取 CAB 并解包程序。实际 Windows 运行正式1.4.15及候选对照，使用截图中同一个 Gitee URL，正式版退出1提示文件不存在，候选退出0并原样返回 URL。两个链接保持顺序，混合批次仍拒绝缺失本地文件，右键上传仍只处理本地文件。未生成测试数据库或写入云端。未覆盖正式安装，实际 Typora 界面由用户验收。证据在会话 outputs/typora-candidate-1.4.15-native-bridge.json、typora-candidate-1.4.15-cloud-verification.json。

## 2026-11-08 — Typora 误报候选准备

已用本机正式1.4.15对示例HTTPS地址复现退出1和 Image file does not exist，未创建数据库或访问远端。按用户要求，本次候选只包含已上传网图的桥接修复，官网不随候选部署。保留1.4.15版本并用候选源码标识区分。静态合约99项、用户流程640项和文档16项通过。候选构建与原生验证结果另记。

## 2026-11-08 — Typora 已有网图误报调查

只读核对用户截图中的 Gitee 记录，确认目标 URL 已登记为 online。失败命令传入同一 HTTPS URL，旧版桥接以本地 PathBuf 调用 is_file，触发 Image file does not exist。Typora 需按输入顺序收到相同数量的 URL。新增 Typora 专用入口，原样返回已有 HTTP(S) 图片 URL，仅将本地路径交给原有上传流程。加入 URL 批次、混合批次缺失文件和无泄漏错误的回归用例。

从远端主线 be3efedd27a27161b974d23b6468ee8b27dd1e73 快进后修改。文档检查16项及差异检查通过。本机无 cargo，Rust 回归和原生 Typora 验收待运行。跨设备发布使用现有自定义公开域名能力，尚需选定端点并从不同网络实测。当前记录属于源码修复阶段。

## 2026-11-05（UTC）— 正式1.4.15重启与数据保真复验

用户重新打开D目录正式1.4.15，EXE哈希与正式参考一致，关于页无候选标记。重启后签名更新检查报告当前与最新均为1.4.15，暂无更高版本。与升级前DPAPI备份比较，SQLite完整性、9张业务表和原设置均通过，原有8条资源及4个插件配置保留。原默认Gitee、樱粉主题和壁纸可见。帮助中的Typora配置进入快捷集成并显示桥接就绪。

通过安装后程序的 `--typora-upload` 向原Gitee目标上传一张合成图，退出0并返回一条Gitee URL，原资源均保留并新增一条。本轮基于曾运行候选的现有用户环境，验证了命令行桥接。Typora编辑器界面和图片链接公网访问待单独验证，云端测试图保留。README、官网首页及更新教程同步正式版本和下载链接。发布与更新证据见会话outputs/formal-1.4.15-updater-e2e.json。

## 2026-11-05（UTC）— 正式1.4.15发布及安装已核对

G3记录e7531892964e1d346661f4f5d3838300e265f0c4推送main，CI41993591828与七页41993591747成功。不可变正式标签对象b87c798364216ecfa84393bd28119c6bc5bad436指向已测源码800f8786cd98ef9fda7e938a48b8dc3a27ca7038。正式构建及发布41994352437、标签CI41994352366成功。独立核对六项公开资产、固定Ed25519公钥签名、505个源码文件及三把构建锁。正式NSIS 16,546,560 B，SHA256 1e2d0f49e9f841b9b25263d58e6646d7fb96a207acc693c112bb181572bc36eb。

复核正式1.4.14副本与加密备份后，使用副本启动并手动检查，发现正式1.4.15。原生下载和签名/SHA256校验通过，临时文件与公开正式包哈希一致。通过应用内立即安装和安装并退出触发，点击工具报窗口进程ID不可用，后续独立核实旧客户端退出且D目录正式EXE已写入，SHA256 fd90b9ad990632143d34d8e3f62213028024bf526667b11899abda06cfac0f2f，匹配已验证正式MSI解包参考经安装格式标记归一化后的哈希。安装后SQLite初检通过，等待用户重新打开，随后验证重启、数据、功能和官网部署。证据在会话outputs/formal-1.4.15-public-verification.json与formal-1.4.15-updater-e2e.json。

## 2026-11-05（UTC）— 1.4.15 候选实际安装升级 G3

从 D:/Mirror Cloud 正式1.4.14执行覆盖升级。复核固定公钥Ed25519签名及候选SHA256，候选源800f8786cd98ef9fda7e938a48b8dc3a27ca7038、构建41970382973，NSIS SHA256 8b4a8e17721c4f55b74cf69802494680acc63e0beee13ba17033a0cd2b912088。已保留原正式EXE并用DPAPI备份数据库，内存恢复校验18表。确认任务均已完成后，直接执行NSIS `/S /NS`，退出0；安装登记和D目录EXE均为1.4.15。已装EXE SHA256 38ef32958dbbd401a6f7d0148358bbbc0009e5945f202815381857f8746e4f7f，与已核验MSI解包参考在归一化Tauri安装格式标记后相同。

重启D目录程序，界面显示候选800f8786cd98、默认Gitee、樱粉主题与原壁纸。SQLite完整性通过，9张业务表与原设置在上传前一致，含原7条资源与4个插件配置，比较排除时间戳和更新检查缓存。原生从关于与诊断打开教程并点击Typora配置，进入快捷集成并显示Typora集成。用已安装EXE的 `--typora-upload` 向原Gitee目标上传一张合成图，退出0并返回一条Gitee URL，保留全部原资源并新增一条。云端测试对象保留。

本机共用先前独立候选曾访问的数据。测试覆盖实际安装、重启、数据保真和CLI桥接，正式发布及正式客户端从检查到安装的路径留待下一阶段。Typora编辑器界面和链接公网访问未测试。证据见会话outputs/candidate-1.4.15-g3.json及关联收据。

## 2026-11-05（UTC）— 第1批帮助入口原生验收完成并返回正式14

用户已单独明确允许运行独立候选。先确认正式14诊断0运行/0失败，临时退出；候选启动前磁盘重算EXE等于9a1680125a280c0ce2036e593ce7b1f5afa9029e9fb34e5fbdd4edf3e3065de1，从独立MSI解包目录运行，原生显示1.4.15/候选800f8786cd98。未运行NSIS安装器、未覆盖D程序、未更改凭据/权限或上传云端；只进行导航与滚动。期间检测到用户切换窗口/分类，重新读取状态后继续，未复用旧坐标冒充新状态。

原生九项观察通过：10张帮助卡及新名称；从关于与诊断点Typora进入快捷集成（与正式14负例对照）；从云端配置点复制进入上传与复制；同页同output分类先滚动使设置标题移出屏幕，再从帮助点复制恢复顶部；API进入接口与安全且Token保持遮罩（未操作复制/重置）；版本进入关于与诊断（未点击检查/下载/安装）；上传记录与云端文件帮助入口进入同名页面顶部；通用全部设置从云端文件进入output顶部。页面跳转不等同远端列表可达验证；本轮仅观察1013x597窗口/鼠标操作，不扩大为额外DPI或键盘验收。

验收后退出独立候选并重新运行D:/Mirror Cloud正式1.4.14，无候选标识，默认Gitee与樱粉/原壁纸保留，D程序仍56d7fb73d808adaa34d877ee637dd6e7ac257ac0bbe42756378679377360bdbf。与mirror-cloud-before-1.4.15-help-run一致备份内存恢复比较：九张业务表及原设置完全相同（排除时间戳和update.lastCheck），assets7、插件4均保持，SQLite完整性ok。Agent未读取/输出凭据值；本轮无新合成云端对象。

本批源码与签名候选帮助验收完成。冻结源800f8786cd98ef9fda7e938a48b8dc3a27ca7038不变，G0/G2见前条；G2记录7ee76f0ec8e6ec7bb6031acd69deb1b881cd0002对应CI41971774283/七页41971774412 success。README改为候选帮助验收已完成、正式15未发布。未创建v1.4.15 tag，未做实际安装升级G3，正式发布不自动进入本批；本机及正式频道仍1.4.14。若后续要求发布，必须先补升级G3再建不可变tag，不能沿用本轮导航验证代替。证据在会话outputs/1.4.15-help-native.json、1.4.15-help-preservation.json、1.4.15-help-delivery.md；源码/六资产/三锁保持原候选收据。

## 2026-11-05（UTC）— 第1批同源G0/G2完成，等待独立候选原生验收

冻结源码800f8786cd98ef9fda7e938a48b8dc3a27ca7038已推送main，17文件；同SHA七项completed/success：CI41969186639/job127053182604、原生Windows/SQLite41969186685/job127053182294、R2离线41969186602、Windows UI41969186742、构建身份41969186676、发布策略41969186675、七页41969186701。已通过GitHub连接器读取CI完成日志，新增6项真实JSX闭包/宿主回调回归全部通过；Rust246通过/0失败/1受保护真实R2忽略。本地23组unit和其他检查见前条，不把离线/云端检查等同本机原生交互。

在本机正式1.4.14实际复现旧入口问题：先选设置“关于与诊断”，打开帮助并点击“Typora 配置”，帮助关闭但仍停在关于与诊断，未到快捷集成；未改设置值或写入云端。独立原生负例证据在会话outputs/1.4.15-old-help-native.json。

G0全部通过后无tag候选41970382973完成success，windows-bundle127056992226成功、publish-release127060323143按预期skipped。六资产独立下载，固定公钥Ed25519、三资产SHA256、505源码与冻结Git树（UTF-8 CRLF规范化）及三实际构建锁核验通过。候选NSIS16,537,995 B/SHA256 8b4a8e17721c4f55b74cf69802494680acc63e0beee13ba17033a0cd2b912088。由已核验MSI仅解包得到独立EXE43,922,944 B/SHA256 9a1680125a280c0ce2036e593ce7b1f5afa9029e9fb34e5fbdd4edf3e3065de1，尚未运行。正式1.4.14及保留副本仍匹配56d7fb73d808adaa34d877ee637dd6e7ac257ac0bbe42756378679377360bdbf，D目录未覆盖；SQLite已再次DPAPI一致备份并内存恢复完整性验证18表。一次性核验脚本已按精确路径删除。

下一步按Computer Use操作时确认，临时退出正式14后运行独立15候选，只核对帮助分类、同页滚动、名称与按钮可达性，完成返回正式14；不把本轮原生帮助验收当作安装升级G3，不自动发布正式15或执行新云端上传。正式频道仍v1.4.14，未创建v1.4.15 tag，官网/社区索引/WASM不插入。逐文件与CI/签名/源码证据在会话outputs/1.4.15-help-delivery.md、1.4.15-ci-tests.json、candidate-1.4.15-cloud-verification.json、candidate-1.4.15-verification.json、candidate-1.4.15-exe-reference.json。

## 2026-11-04 — 执行第1批帮助入口与过期描述修正

用户接受“下一次只做第1批”后回复执行。修改前本地主仓库main干净、HEAD与认证API远端均3f7ee311039fc1fdbd2e2e499729ae6e4d2696b8。帮助旧图库/资源/快速发布名称与当前导航不一致，Typora等只调用setPage、未选择设置分类，已实际读取确认。现在内部导航携带SettingsSection，先设分类再设页面，帮助跳转始终滚动到主区顶部（包括已在相同设置分类）；普通非设置帮助跳转保留用户的设置分类。复制/Typora/API/更新分别指定output/integration/security/about，通用设置默认output；新增API与版本卡，保留原7步顺序、权限/链接访问边界与布局样式。未触发任何设置更改、网络、权限或安装动作。

新增实际HelpCenter JSX按钮闭包与AppShell回调离线回归6项，修复前1通过/5失败，修复后6通过；覆盖四种旧设置分类、同页顶部位置、先分类后导航并关闭、普通页面不改设置分类。640流程检查通过。准备1.4.15 Cargo/npm/Tauri与13workspace锁成员；依赖、公钥、identifier与DDL不变。TASKS将缓存修复“未另发包”更正为已随1.4.14发布，移除过时测试对象计数，不改历史审计结论。本轮本地23组unit/99前后端及注册契约/640流程/16文档约束/13锁成员与版本一致/tsc和Vite均通过；build仅有现存chunk/dynamic-import警告。新增回归显式接入现有CI的已安装依赖测试步骤。project_state --write生成快照，--verify 13facts/0problems，但UPDATE_REPO API不可达项SKIP，另用已认证GitHub连接器读取远端HEAD，不能将SKIP记通过。当前未提交/未有新同SHA云端或候选，后续实际结果另记；不创建正式tag。

## 2026-11-04 — 正式1.4.14更新闭环与网站收尾完成

本轮正式13保留副本实际检查到正式14并通过发布签名，实际下载16,533,785 B；受控临时文件磁盘SHA256独立重算等于正式公开包eb733e85abad25e160933fa06b92c8fd77e437c0a1f9b67c889b99404c80236d。用户另行明确允许正式安装后，经客户端“立即安装→安装并退出”执行；最终点击工具返回前台PID不可用，随后确认旧进程退出、D目录载荷已由候选变为正式，并重新启动实际程序核验，不把工具错误写成点击API成功，也未由Agent另行启动安装器绕过应用内路径。

当前D:/Mirror Cloud正式1.4.14、无候选标识，EXE 43,922,944 B/SHA256 56d7fb73d808adaa34d877ee637dd6e7ac257ac0bbe42756378679377360bdbf。与独立解包的已验证正式MSI参考仅唯一Tauri MSI/NSS类型标记不同，规范化后全字节匹配（MSI原始EXE哈希22ea8be8ad2ca6e12c44fece1d6a6fae1d278d58191c7dbc7e7c540a00774a81）。安装前DPAPI备份镜像恢复完整性18表通过，正式重启后上传前九业务表及原设置完整相等（排除时间戳与update.lastCheck）；插件配置/授权、默认Gitee、樱粉与原壁纸保留。正式版实际Typora CLI新上传exit0/1URL，资源6->7、旧ID全保留，证明原凭据功能复用；未读出凭据，未验证链接公开访问或Typora编辑器UI。

正式14启动后自动检查生成current/latest14、updateAvailable=false，旧正式13的有更新缓存未造成重复提醒；候选的独立13->14跨版本缓存复测见前条。完整正式检查/验签/下载/安装/重启/保真/上传本机复验通过，但起点是保留正式13可执行文件、共用数据/安装登记此前已运行候选14，不称独立干净机器直接跨版。合成云端测试对象和本地禁用插件夹具继续保留，不擅自清理。

网站正式14说明源码2c8cf511a80c33da151fcd02364c3c85908b25c4对应CI41965601998、七页41965601897、Docs41965601822（build127041767731/deploy127042037610）全部success；41浏览器断言通过，首页/更新/插件教程独立HTTP200且新内容匹配。正式包源仍冻结aa58f755，tag与六公开资产不变。本批产品与网站工作完成；证据见会话outputs/formal-1.4.14-updater-e2e.json、formal-1.4.14-preservation.json、formal-1.4.14-upload-probe.json、1.4.14-final-site-live.json及release-1.4.14-report.md。此收尾仅五份记录，不改产品载荷。

## 2026-11-04 — 正式1.4.14发布与公开资产独立核验

G3后创建唯一不可变v1.4.14，tag对象a39801abd8639141fe88bb188baa9f9e6548d751，目标aa58f75568fe4b9a01cdc774002b4c07add2b061；正式Release Bundle41964583299/windows-bundle127038517249/publish127040560988及tag CI41964583270均success。G3记录6e888997e44de8109f328e8bcbc74eff3a6297a8对应CI41964539862与七页41964539923成功。

正式公开六文件全部独立下载，与GitHub size/digest及云端artifact字节一致；固定公钥Ed25519、三SHA256、504源文件/冻结Git树及三份实际构建锁通过。正式NSIS 16,533,785 B/SHA256 eb733e85abad25e160933fa06b92c8fd77e437c0a1f9b67c889b99404c80236d，与候选不同，不复用候选哈希。正式latest已为1.4.14；README/网站首页/更新教程同步正式版本与缓存修复说明，STATE.generated脚本刷新。新网站提交尚待实际部署，不能用前次部署冒充本次。

本机D目录仍候选14，正式包尚未安装；正使用保留的真实正式13副本验证检查/下载，正式具体安装须操作时确认。用户数据已再次DPAPI备份并恢复验证18表。真实正式13->14更新安装、正式14重启数据/新上传尚待，不复用候选G3称正式已完成。独立核验JSON与逐文件报告在会话outputs/formal-1.4.14-public-verification.json、formal-1.4.14-build-locks.json及release-1.4.14-report.md。

## 2026-11-04 — 1.4.14候选G3复验完成，准备正式发布

当前D:/Mirror Cloud实际程序1.4.14，原生界面候选标识aa58f75568fe，已实际重启。安装器欢迎页曾观察到，但Next操作因窗口失效/前台PID失败；用户继续安装后确认实际落盘，不能声称安装器末页由Agent完整操作。旧D目录一度仅剩卸载程序的中间状态已不适用。当前EXE 43,922,944 B/SHA256 e6902c536fcece8b7989d7313c045e743e7d555bcf3c800acfd68956d86fb50e。已签名候选MSI用系统msiexec /a仅解包作参考，退出0；其EXE哈希a44818c823a2e2322e336fd28d7f37ac18f9a32e1dc01b3508241d13e517fcdb，与已装EXE仅Tauri __TAURI_BUNDLE_TYPE_VAR_MSI/NSS标记两字节不同，替换此唯一标记后全部字节一致，不称两格式原始哈希相同。

实际升级后、上传前SQLite完整性ok，九张业务表内容（排除created_at/updated_at）及原设置（排除update.lastCheck）与mirror-cloud-before-1.4.14-ready备份完全一致；四插件配置/授权保留。默认Gitee、樱粉和原壁纸原生可见。实际候选--typora-upload复用原Gitee凭据上传合成图exit0/1URL/资源5->6，旧ID全保留；无凭据值输出，未验证公开链接访问，也未操作Typora编辑器UI，测试对象保留。

缓存实际复测：先运行保留的正式1.4.13，通过其原生检查更新生成current/latest13缓存（UTC2026-11-05T03:51:10Z），退出后启动D候选14，未点击候选检查按钮、未改数据库，启动自动生成current14/latest13/no-update新缓存（03:51:25Z），侧栏无旧更新提示。此为跨版本缓存真实复测；手动清理侧栏的4项源码回归与本地22组测试另记，不能混为原生人为构造旧红点验收。

G3矩阵此次通过范围：保留数据、凭据功能、默认目标、CLI桥接、主题壁纸、插件及新上传；安装器结束页未由Agent观察、非独立干净机器。证据会话outputs/G3-candidate-1.4.14.json、candidate-1.4.14-preservation.json、candidate-1.4.14-upload-probe.json、1.4.14-cache-native.json。冻结待发布源码仍aa58f75568fe4b9a01cdc774002b4c07add2b061，不把记录提交冒作候选源码；同SHA八项/G2收据见前条。下一步按已有条件授权创建一次v1.4.14、等待正式构建并逐文件验签/哈希/源码/锁，正式13副本用于后续真实签名更新；正式包未产出前不称发布完成。当前系统代理重新探测为7897，旧7900不可达，仅命令级使用，不改全局。

## 2026-11-04 — 网站上线与1.4.14 G0/G2完成，等待候选安装验收

冻结候选源码aa58f75568fe4b9a01cdc774002b4c07add2b061已推送main（17文件）。八项同SHA检查均completed/success：CI41821628103/job126545924951、原生Windows/SQLite41821628300/job126545926715、七页41821628218、R2离线41821627974、Windows UI41821627940、构建身份41821628018、发布策略41821628166及Docs41821627979。Rust明细246通过/0失败/1受保护真实R2忽略，不记真实R2已验收。本地22组unit/99契约/640流程/tsc与Vite结果见前条。

Docs41821627979首轮静态构建成功，但Chromium启动未开放DevTools，0项页面断言执行；原源码仅重试失败作业，attempt2 build126547337539/deploy126547670774成功，41项浏览器断言通过。首页与use/plugins、use/updates独立HTTP200且新版本/教程内容匹配；电脑/手机首页截图目视核对通过。保留首次失败事实，不记首次全绿。

G0同源CI成功后触发无tag候选41822449820；windows-bundle126548688341成功，publish-release126556991334按预期skipped。独立下载六资产并验证源码内固定公钥Ed25519、三资产SHA256、504源码文件与冻结Git树（仅UTF-8文本CRLF规范化）及三份实际构建锁文件。NSIS 16,541,082 B，SHA256 02563e19f91bc9d21b0e1fde200adb90bbcb36d3a301ed14d0b6ac28f54e8589。候选仅含已验证缓存显示修正；不含新功能/依赖/DDL/公钥/identifier变更。

正式频道仍为v1.4.13，v1.4.14正式tag不存在；未安装或运行1.4.14，也未做其G3。D目录正式1.4.13及保留副本哈希f32573cf5536f9dd95ae8205779db5c331f03b3c24b5ce7cb229698ed0e8d04f一致；SQLite已用DPAPI一致备份并内存解密恢复完整性验证。旧缓存current/latest均13、无更新且24h内，可用于新客户端忽略跨版本缓存的实际复测。下一步按Computer Use操作时确认安装已核验候选，重启比较九张业务表、配置/凭据功能、主题壁纸、插件及新上传；G3前不创建正式tag。完整逐文件报告及JSON/截图在会话outputs/release-1.4.14-report.md、1.4.14-ci.json、1.4.14-site-live.json、candidate-1.4.14-cloud-verification.json。

## 2026-11-04 — 执行教程同步、网站部署与1.4.14候选准备

用户对“同步README/插件教程、部署网站、缓存修复随下一补丁打包”回复执行。修改前D:/image-hosting-platform main干净，HEAD及认证API远端均ea0970b7bcc2fce23f643bb7c567209380b399e8。README改正式1.4.13，插件架构改为1.4.13已发布；网站新增use/plugins与use/updates教程并接入既有使用菜单和首页，明确当前正式13、候选14、敏感权限及旧缓存处理边界，不声称社区索引/WASM已提供。

准备1.4.14仅纳入已通过六项云端的缓存修正14f4e58；Cargo/npm/Tauri及13个workspace锁成员同步版本，外部依赖、公钥、identifier和DDL不变。STATE.generated由脚本刷新。原7900系统代理可访问Git；旧7897已失效，直连reset，按本轮探测使用命令/进程级7900，不改全局配置。本地网站build因未安装Astro不能运行，文档16项通过；不装额外工具，按既有Docs/CI消费锁文件在云端构建、浏览器验证与发布。新教程未部署、新候选未产出，不提前记成功；实际结果见后续收据。 本轮本地版本/13锁成员、文档16项、99/99/99契约、640流程、22组unit与桌面tsc/Vite均通过，diff检查通过。project_state --verify facts=13/problems=0，但UPDATE_REPO API不可达项SKIP；远端main另由本轮7900原生Git读取仍为基线SHA，不能将SKIP写作通过。

## 2026-11-04 — 更新缓存修复同源云端核验完成

后续未发布源码14f4e5858ff4bff48ca533f95650d8e6ba5e204f已推送main；六条实际工作流均completed/success：[CI41804857563](https://github.com/159357yangjun/Mirror_Cloud/actions/runs/41804857563)/job126489242778、原生Windows/SQLite41804857548/job126489242023、Windows UI41804857561、构建身份41804857589、R2离线41804857615、七页41804857628。源码4项新增回归及本地22组unit/99契约/640流程/build结果见前条；云端成功不代替该缓存修正尚未在已安装正式包中发布的事实。本批正式1.4.13签名更新和数据保留验收已完成，当前D目录正式程序保持运行，未创建新tag或移动旧tag。完整逐文件/提交/实际CI报告在会话outputs/release-1.4.13-report.md与cache-fix-ci.json。

## 2026-11-04 — 正式签名更新全路径完成；修复升级缓存提示（未另发包）

用户明确批准安装正式1.4.13。保留的正式1.4.12进程中，实际点“立即安装”及“安装并退出”，后端自己复验并启动静默NSIS，旧进程退出；agent没有另行从文件管理器/命令行启动正式安装器。D:/Mirror Cloud程序随后与已验正式NSIS静态提取的payload逐字节哈希匹配：EXE43922944B/SHA256 f32573cf5536f9dd95ae8205779db5c331f03b3c24b5ce7cb229698ed0e8d04f，正式安装件16541832B/SHA256 d26c10ace1a70770db3fe93a2303383e72880e40143b726cc7903e7a002ff233。实际重开D目录UI1.4.13，无候选标记。

正式重启后，与mirror-cloud-before-formal-1.4.13.sqlite.dpapi解密快照比较：九张业务表记录完全一致（排除created_at/updated_at），原设置无缺失/变化（排除update.lastCheck）；SQLite integrity_check通过，四插件配置/开关/授权/触发器及无API版本的旧官方模板保留。樱粉、原壁纸和默认Gitee仍可见。正式D程序实际--typora-upload经现有凭据上传一张合成图成功，返回1URL，资产4→5且旧ID全保留；凭据未读出/回显。再点正式版检查，显示暂无比1.4.13更新的正式版，无签名错误。

至此“正式1.4.12检查→独立验签→下载→客户端确认安装→退出→正式1.4.13重启→数据与新上传复验”已实际通过。边界：起点是保留的真实正式1.4.12可执行文件，共用数据库和D程序注册此前已跑过1.4.13候选；不冒称从未运行候选的独立机器。Typora为真实CLI桥接入口，非编辑器UI；未验公开链接访问、真实R2或个人MP4。证据会话outputs/formal-1.4.13-updater-e2e.json、formal-1.4.13-data-preservation.json、formal-1.4.13-upload-probe.json。四张合成Gitee测试对象及三个关闭的本地样例插件保留，未删除。

真机发现非阻断显示缺陷：新程序复用24小时内旧currentVersion检查结果，首次启动仍提示发现已装版本；手动检查更新了设置卡片但没有清侧栏，检查后再次重启才消失。源码已证实getUpdateStatus未按当前编译版本失效，SettingsPage onSuccess未同步store。仅main修复：旧版本/无payload/已过期缓存返回fresh:false/result:null，启动重新检查；手动检查同步或清除侧栏提示。新增4项真实包装函数/成功回调回归（红1通过3失败→绿4/0），纳入test_unit；22组unit、99/99/99契约、640流程、tsc/Vite和diff通过，既有chunk/动态导入警告保留。此次修复尚未打包发布，不将本机正式60f源包冒称包含修复；v1.4.13 tag/资产不动，无新tag/版本/依赖/DDL。

本条提交前，新修复同SHA云端CI仍待提交后读取。当前已安装正式版完成范围内闭环，源码缓存修复与已发布包分别留证；私钥异地备份、社区索引/WASM及上述未测范围不扩写为完成。

## 2026-11-04 — 1.4.13正式G4/G5与签名客户端下载完成

G4：一次创建不可变v1.4.13，附注tag对象4e24287a9acdb7e3878c911ef542ad16b94399ad固定已测产品源60f0a34c898cf3ef88c470ff019381ef0fa476e5；不是后续文档HEAD。G5：[正式构建41800825443](https://github.com/159357yangjun/Mirror_Cloud/actions/runs/41800825443)完成success，windows-bundle126475859060、publish-release126478877951均成功；标签CI41800825440成功。[正式Release](https://github.com/159357yangjun/Mirror_Cloud/releases/tag/v1.4.13)公开且latest。六公开文件逐字节哈希与GitHub digest/云端artifact13308330538一致，固定公钥Ed25519、501源码和三锁独立核验通过。正式NSIS16541832B/SHA256 d26c10ace1a70770db3fe93a2303383e72880e40143b726cc7903e7a002ff233，与候选字节不同；详见会话outputs/formal-1.4.13-public-verification.json。

从保留的正式1.4.12副本实际启动，原生版本核对后点击检查，UI发现1.4.13并明确发布签名通过；实际点下载，显示“已下载并通过发布签名和SHA256校验（16,541,832 B）”。受控随机目录文件独立磁盘哈希与上述公开正式包匹配。当前停在“立即安装”；正式安装操作时确认已请求，尚未获答复，未启动该正式安装器。D:/Mirror Cloud磁盘仍为候选，当前运行的是保留1.4.12副本；不能把已发布/验签/下载扩写为完整更新安装和重启通过。最新18表数据库DPAPI备份mirror-cloud-before-formal-1.4.13.sqlite.dpapi已恢复校验。

G3记录提交e4f8494f32dc1394a59156677b9a107b741e794f已推送，仅五文档40新增/28删除；其CI41800703984与七页41800703921均成功。本轮文档验证曾因STATE.md重写遗漏固定文案失败，恢复原句后640/0；16文档、diff及13facts/0problem通过，远端tag陈旧比较不可达SKIP。没有产品变更、额外依赖、DDL或猜测修复。余项：用户确认后从当前1.4.12真正点击立即安装/安装并退出，经安装器替换D目录候选为正式，重启复核正式标记、哈希和保真矩阵，再记录完整签名更新是否通过。

## 2026-11-04 — 候选插件原生验收及实际安装G3完成

固定被测源60f0a34c898cf3ef88c470ff019381ef0fa476e5，候选NSIS16542951B/SHA256 77adb8aa7ab7720888db8ff7bda1ec366b96a9f23cc59e9b5fd1886867c72a17。用户明确批准运行独立候选、授权提示自行操作，后另批准覆盖D:/Mirror Cloud安装候选。先保留实际可运行的正式1.4.12副本于会话outputs/baseline-1.4.12-preserved，SHA256 9d2ec952c18958057dbc5bd7e6e438eda9ec88dae53982dc72319dfb20f5fb25；实际启动确认1.4.12。各阶段18表SQLite只读一致性快照经DPAPI加密并解密恢复/integrity_check通过，未落盘明文或导出凭据。

先将旧1.4.10升级到正式1.4.12：旧应用内“安装并退出”被“安装包路径不在受控更新目录，已拒绝”拦截。旧代码把canonical parent与非canonical受控目录比较，当前正式1.4.12已同时canonicalize，不新增修复。随后依用户批准用同一已核验正式NSIS手动升级，实际安装/重启1.4.12和签名同版本检查通过；旧1.4.10全路径仍记安装失败，不把外部验签算成旧客户端能力。

候选原生验收：文件选择/身份API1Schema1权限触发器预览、取消不安装、预览后修改文件仍安装固定快照、安装默认关闭/read_asset、重复ID不覆盖全部通过。唯一ID的API2/Schema2及official.fake拒绝；旧官方无版本Manifest配置保留并显示兼容表单。文本/布尔/数字/整数/枚举编辑保存和进程重启保留通过；HTTP公网URL、越界数字、小数整数禁用保存，缺必填URL草稿关闭可保存但开启被拒绝。实际CLI候选上传合成Gitee图并生成CANDIDATE-1.4.13模板标记，之后测试模板已关闭。

Webhook默认关闭、无敏感授权；开启单独显示网络/外部写入请求。首次用户报告“不开启”与实际授予并开启不一致，未判产品缺陷或通过，立即停止测试插件。用户随后撤销，UI/DB确认只剩read_asset；再次由用户明确点击左侧“不开启”，UI/DB确认仍关闭且无敏感授权。复测通过，首次差异原因未知保留。没有主动执行Webhook或记录真实凭据。

G3实际执行：NSIS选择Do not uninstall，目标D:/Mirror Cloud；同意关闭旧进程，Installation Complete成功，Finish后实际启动D目录。原生1.4.13/候选60f0a34c898c，EXE43922944B/SHA256 aa0abb4b6f66c4fb9e7607d712715f1d8888205c3f306fd9d6a3f34dd3336d10与已提取候选一致。与安装前加密快照比较，九表全部原业务记录及设置保留，四个插件配置/开关/权限/触发器保留；默认Gitee、樱粉及原壁纸可见。安装后再实际--typora-upload经现有凭据成功上传新合成图，返回一条URL并增加一条资源。桥接入口实测，不冒称Typora编辑器UI或返回链接公网访问已验；真实R2、个人MP4和壁纸字节比较不在本轮。

证据位于会话outputs/G3-candidate-1.4.13.json、candidate-1.4.13-native-validation.json、candidate-1.4.13-installed-data-preservation.json、candidate-1.4.13-installed-upload-probe.json及baseline-update-to-1.4.12.json。三次合成Gitee测试对象及三个本地样例插件仍保留，测试插件均关闭。当前只记录G3；下一步按既有条件授权在确切被测60f源创建一次不可变v1.4.13，正式包另验公开六资产/签名/源码/三锁，再从保留1.4.12实测正式更高版本更新，安装时确认另按Computer Use规则执行。

## 2026-11-03 — 1.4.13修正候选G0/G2与独立验件完成

固定源60f0a34c898cf3ef88c470ff019381ef0fa476e5：[CI41761819146](https://github.com/159357yangjun/Mirror_Cloud/actions/runs/41761819146)和七页41761818872成功，Rust246/0/1真实R2忽略；基础091ef4e的七项与原生检查为同产品代码补充证据，不混成同SHA七项。13facts/0problem快照复验通过，匿名UPDATE_REPO核对仍SKIP。50个外部Actions引用固定SHA校验通过。

[无tag候选41762347677](https://github.com/159357yangjun/Mirror_Cloud/actions/runs/41762347677)成功，windows-bundle126352697742成功、publish-release126355858655跳过。候选自身Rust246/0/1、教程HTTP、锁不变、NSIS/MSI smoke、签名配对和验件成功。独立下载artifact13290489317/60390907B，重算digest4eab9014542e350f299ddb1d389db8f82f1af84eaddb674bb9ddce4d10742012匹配；六资产、源码固定公钥Ed25519、SHA256SUMS、501源码及ZIPcomment一致，UTF-8 CRLF/LF按公开验件规则规范化比较；三份构建锁artifact13290519309/95774B/digest aa61dcd295725d70aad39a5fbe3fe502641ac3e4fcea575a422b10d858ebad01也匹配冻结源。

候选NSIS16542951B/SHA256 77adb8aa7ab7720888db8ff7bda1ec366b96a9f23cc59e9b5fd1886867c72a17。latest仍v1.4.12，v1.4.13 tag不存在。证据和文件在会话outputs/candidate-1.4.13-*，验收见1.4.13-acceptance.md。当前本机仍1.4.10，已下载校验1.4.12并做18表加密DB备份，安装时确认待用户答复；没有把旧1.4.12反馈复用为新候选G3。本笔仅记录G0/G2，不替代候选源，也未正式发布。

## 2026-11-03 — 候选源码状态快照修正与缓存复用

补查确认091ef4e的STATE.generated仍记录旧版本，project_state --verify报version_declared/repository漂移1项。当前用脚本刷新并规范origin后复验13facts/0problem；为使交付源码也通过此项，改用修正提交重新冻结候选。初次候选41758695818已成功结束，windows-bundle126340912227成功、publish-release126349587546跳过；取消API返回409，未实际取消。旧产物保留但不作为本轮交付。原产品代码和依赖版本不变，不把原候选二进制复用于新SHA。

Release Bundle增加两个已固定SHA的actions/cache步骤，路径与键分别精确对应现有CI debug缓存及原生release缓存，包含依赖锁和工具链摘要。Cargo仍完整执行fmt/check/test --locked、Tauri构建、锁不变检查、NSIS/MSI smoke、签名配对与验件；缓存命中与最终结果按新run记录，不以旧CI替代。

## 2026-11-03 — 1.4.13 G0通过，旧客户端实际下载完成

固定源091ef4e3633daa6d82a50146c06d43489afb9d1e的七项push均成功；CI41756938053/job126335144324原始test result累计246/0/1真实R2忽略，原生41756938033/job126335144426通过NSIS/MSI安装卸载与SQLite重启保留。按顺序触发无tag候选41758695818，当前打包中，不提前记为G2通过。

更新后的Computer Use恢复可操作。按用户指定核对D盘一级目录、程序版本与真实UI，当前D:/Mirror Cloud为1.4.10候选c4d8a540a1f9。先用SQLite只读backup取得一致快照，DPAPI加密到会话outputs，解密回读、18表与integrity_check验证通过；无明文DB落盘。旧客户端实际发现正式1.4.12，经下载按钮完成下载，界面显示SHA256通过；磁盘16480162字节及完整哈希997839522f02e0fb0ac105f01396fed9805c00156bb2ced95c07361bd8135e68匹配已核验正式资产。当前未启动安装器，安装时确认已请求。旧客户端只做SHA256，不把外部独立验签冒称旧客户端自带签名。

补查project_state --verify发现快照version_declared/repository漂移1项；将旧origin重定向规范为用户给定Mirror_Cloud地址，并用--write刷新。复验13facts/0problem，UPDATE_REPO匿名API不可达按SKIP记录。此后续记录提交不改变冻结候选源码。

## 2026-11-03 — 已授权执行1.4.13候选与验收

用户对下一步方案回复“执行”：统一1.4.13版本、无tag签名候选、插件真机交互与G3、条件正式发布、当前1.4.12经更新器升级正式1.4.13。基于干净70db93a，云端文档CI41756223420及七页41756223082已成功。仅修改版本声明和13个workspace锁成员，不升级外部依赖、不改identifier/DDL/签名公钥。签名密钥和Secret沿用已配置项，不重新生成。保留现有1.4.12作为未来正式更新基线；候选隔离方案须先核实，未实操不写PASS。

## 2026-11-03 — 插件前三项源码与自动回归完成，本地目录同步

固定产品源 1d3aa9ab2c40b7ac5efc325a4a5ab086343e5843。[CI 41678849682](https://github.com/159357yangjun/Mirror_Cloud/actions/runs/41678849682) 成功，job126066734155 的 Rust fmt/check/tests、插件 Node、契约、桌面和文档构建通过；原始 test result 累加为 246通过/0失败/1真实R2忽略，新增预览 TTL/容量、旧官方兼容、Manifest/配置、原子重复插入/并发、回环 HTTP 及脱敏测试均通过。[原生 Windows/SQLite 41678849564](https://github.com/159357yangjun/Mirror_Cloud/actions/runs/41678849564) job126066733655 成功，覆盖原生启动、干净机 SQLite 重启保留、NSIS/MSI安装卸载和锁不变；[七页契约41678849544](https://github.com/159357yangjun/Mirror_Cloud/actions/runs/41678849544) 成功。

首轮实现源5d04eb4的UI、R2离线、构建身份和发布策略检查成功，首轮CI失败已在下方保留诊断；不将它写成修正源同SHA七项检查。修正仅测试导入及CI缓存回退，对应源码自己的三项触发检查全部成功。本地21组Node、36对话框模拟、640流程、99/99/99命令和tsc/Vite均通过。

用户明确本地位置为 D:/image-hosting-platform。核对干净main、旧HEAD3f5d1e1、origin仓库重定向后，以fetch+merge --ff-only同步至1d3aa9a，无覆盖、重置或新分支；未修改origin地址。当前记录是后续文档提交，不替代已测产品源。新插件原生导入/授权交互、真实R2写入及更高签名版本完整下载/安装没有新增实操，仍作为后续具体验收项。

## 2026-11-03 — 插件测试编译诊断与修正

源码 5d04eb41ff527dfe3eb8bead907d2b5e1e6b7ae7 的 CI 41677009748：格式、生产 cargo check、插件 Node 与契约检查通过；Rust tests 在 persistence-sqlite 新增测试模块因缺少 serde_json::json 宏导入编译失败（五处）。读取 job 126060235630 的原始编译日志后补一个导入，不修改测试断言或跳过用例。CI 增加同 Windows debug 缓存前缀回退，仍由锁文件和 Cargo 校验实际依赖/增量有效性，不改变检查命令。修正源码须等待自己的同 SHA 云端结果。

## 未发布 — 插件扩展前三项

- 本地 JSON Manifest 选择、权限/兼容声明预览、后端一次性确认与原子不覆盖安装；安装默认关闭，不授予敏感权限。
- 宿主 API / Schema 显式版本校验，历史官方插件声明补齐，桌面与 Typora/CLI 共用解析入口。
- 基于受限 Schema 生成文本、地址、开关、数字和枚举表单，前后端独立校验；密钥继续通过系统凭据库配置。
- 插件请求增加超时、重定向策略、响应体积限制及错误/AI Key 脱敏。
- 仅 main 源码变更，未生成新版本或修改 v1.4.12 tag；社区索引和 WASM 不在本批。云端编译、测试及原生文件选择交互以对应源码实际证据为准，当前提交前仍待云端验证。

## 2026-11-03 — 1.4.12 正式发布与签名检查反馈

不可变 v1.4.12 固定产品源 `75d05c838713f2a027f70e038825891f7c01c234`。[正式构建 41667783285](https://github.com/159357yangjun/Mirror_Cloud/actions/runs/41667783285) 的 windows-bundle 与 publish-release 均成功，标签 CI 41667783389 成功。[正式 Release](https://github.com/159357yangjun/Mirror_Cloud/releases/tag/v1.4.12) 已公开、非候选，latest 指向此版本。G5 独立下载六个公开文件，与云端归档、GitHub digest、签名清单及 SHA256SUMS 一致；源码 494 文件和三份锁核对通过。

正式 EXE 为 16480162 字节，SHA256 `997839522f02e0fb0ac105f01396fed9805c00156bb2ced95c07361bd8135e68`，与 G3 候选字节不同。用户在当前 1.4.12 点击检查更新后回复“检查正常，没有签名错误”。这是用户报告的签名检查通过；同版本没有更高更新符合预期。没有将其扩写为正式包真机重装或更高版本完整“检查→下载→安装”已经实操。原始反馈及公开核验见本轮 outputs/G5-user-update-check-1.4.12.json、formal-1.4.12-public-verification.json。后续更高版本继续独立验收下载/安装。

## 2026-11-03 — 1.4.12候选G0/G2/G3完成，推进正式发布

固定产品源75d05c838713f2a027f70e038825891f7c01c234。G0同SHA七项push检查均成功，CI41658385923为Rust236通过/0失败/1真实R2忽略；Windows原生/SQLite及UI均通过。G2无tag候选41660103880成功，NSIS/MSI安装卸载、依赖锁不变、签名配对与清单签名/验件通过，publish-release按候选规则跳过。artifact13243961643/60245878B，完整归档SHA256为1ee7d77587c5a729c793c8b962b3458752d1547b5fe7f07d58c20282e7fd13f2；六个资产、494个源码文件和三锁独立核验通过（UTF-8文本按CRLF/LF规范化比对）。

G3：用户在明确1.4.12候选/75d05c8、资源数据库、云端配置凭据、默认目标、Typora、插件、主题壁纸与新上传的提问后回复“全部通过”。这是用户报告真机验收，非agent操作。候选EXE16468387B/SHA256 b10f38e194ed57d3ec06181fd6b0fe07371f6f5537d272fc7b374a30fd97aad8；原始确认见本轮outputs/G3-user-confirmation-1.4.12.json。正式重建包尚未产生，不假定字节相同，也未声称正式新客户端完整更新路径已经实操。

按既有授权在已测75d05c8上创建一次不可变v1.4.12，再云端正式构建。当前记录不替代被测产品源。G4/G5尚待实际结果，完成后独立核对公开六文件、签名、完整哈希和源码；用户真机正式包复验另记。插件前三项仍按用户要求在本轮更新闭环后推进。

## 2026-11-03 — 已授权推送、Secret配置与1.4.12候选准备

用户明确执行下一阶段，并确认更新闭环完成后继续本地Manifest安装/API兼容版本/自动配置表单。签名源码a0ce3a7已推送main，Secret通过GitHub公钥SealedBox加密上传并核对元数据。首轮CI41656192538的Rust格式、check和tests步骤已成功，整体结果以实际run为准；历史成功不替代1.4.12同SHA门禁。

准备下一补丁1.4.12，统一5份版本声明文件及Cargo锁13个workspace成员，不升级外部依赖、不改变identifier、不占用正式tag。签名私钥的加密PKCS8备份已实际恢复并验签；随机恢复口令保存在Windows凭据库，异地副本仍需用户保存。检测本机实际安装1.4.10，已用SQLite只读backup获得一致性快照并DPAPI加密、回读恢复校验，没有改真实库。

Computer Use初始化/重置和备用CUA均报failed to write kernel assets (os error 3)，没有操作应用UI或把这当产品失败。已向用户请求旧1.4.10→现有正式1.4.11的检查/下载/安装实际反馈；下一候选G3和新签名客户端的后续更新仍须分别验收。未凭代码通过直接发布，也未开始插件运行代码修改。

## 2026-11-03 — 签名更新本地实现，云端与真机待验收

基于 main 的 3f5d1e1c169b3ee91f9439a08f49b34cbf60211d，在隔离本地 main 工作树实现：固定源码 Ed25519 公钥、带版本/平台/文件名/大小/哈希的签名清单、公开资产更新检查、下载前后及安装前验证、严格 IPC 目标与大小限制、随机下载目录和句柄。保留旧 SHA256SUMS 三资产契约；旧客户端第一次升级仍不能补获得新验签能力。

发布流程新增签名配对预检、清单签名及独立验件；Secret 仅在相关步骤注入。新增 Node/Python 跨语言向量、发布验件正反例及 Rust 签名/磁盘/目录/分块大小用例。ring 0.17.14 已存在锁文件，本批只加入桌面直接依赖边，不升级外部依赖。版本和 identifier 不变。

本地 Node 5项通过；97命令契约、版本/13锁成员、48 Actions pin、JSON/TOML/21迁移回放、Tauri依赖族及前端 build通过；既有大chunk/动态导入警告保留。前端复用与锁一致的已有依赖，没有安装新工具或依赖。Rust代码通过官方Rust Playground的rustfmt格式化，不将其等同于固定1.98.1云端检查或Rust编译测试。用户流程检查提交前仅因fingerprint对旧HEAD不一致；提交后须复验640项。

新私钥已存Windows凭据库，回读签名验证成功；公钥SHA256为c5da5a6d069f9422c780f13362248b1a85ec0eaa6c1c0ea3696a0d2b286fcaa4。私钥没有进入源码/磁盘交付文件；GitHub Secret尚未配置，未声明已备份。公开凭据信息见本轮outputs/update-signing-key-info.json。

剩余：按AGENTS明确授权推送后核对同SHA Rust CI；配置MIRROR_UPDATE_SIGNING_SEED；下一版本与无tag候选构建需明确授权，再按docs/UPDATE_SIGNING.md分别验收旧客户端首次升级、签名客户端更高版本更新和G3数据保真。尚未推送/构建候选/打tag/发布/升级用户应用，不能宣称完整或安全自更新已实操。

## 2026-11-02 — G4/G5完成：1.4.11正式发布并核验

不可变v1.4.11 tag对象23fa0451f96d095eb7fbf17a9e64e310380f4e79固定产品源b7595e94f4edad2920621bf5a7c7df9091a3552e；旧v1.4.10对象/目标未改。[正式构建41455840690](https://github.com/159357yangjun/Mirror_Cloud/actions/runs/41455840690)成功，windows-bundle125312156090、publish-release125321396531均成功，标签CI41455840706成功。正式构建重新执行Rust229/0/1真实R2忽略、教程HTTP200、依赖锁不变及NSIS/MSI安装卸载检查；候选身份环境为空。

G5：[正式Release431533688](https://github.com/159357yangjun/Mirror_Cloud/releases/tag/v1.4.11)已公开且非prerelease/draft，四项公开资产可下载。逐项公开下载内容与云端归档、SHA256SUMS及GitHub asset digest一致；源码488个非目录文件和ZIPcomment匹配产品源，三锁匹配。正式setup.exe 16433671字节/SHA256 8b08fc37ff935153621f56e06f20f34a0f66cf493f59158c59095aae0cc572b7；归档59955442字节/SHA256 eed4493a6f8b6f9930c43307084893a76ee80508c068d8a479ecd20203951360。正式EXE不同于候选，用户G3报告仍明确只属于候选，不冒称正式二进制已在用户机复验，也不把SHA256说成独立签名。安装包/归档全程内存校验，未落盘；完整结果在会话outputs/release-2026-11-02/formal-1.4.11-verification.json。

认证API的releases/latest已指向v1.4.11；当前网络匿名同接口因GitHub API额度耗尽返回403，公开文件下载200正常。这是实测网络限制，不写成客户端更新成功或构建缺陷。源码版本比较：旧于1.4.11才提示，已安装1.4.11候选同版本不提示，可手动安装正式包。旧版客户端“检查→下载→安装”全路径本轮未操作，不能与候选升级保真或云端安装器smoke混淆。发布说明已简化为本次修复/导航布局/下载升级和验证边界。

## 2026-11-02 — 新候选G3用户验收通过，推进正式发布

用户明确针对1.4.11候选b7595e9（run41450636695/artifact13144899114）答复“以上项目全部通过”：版本、SQLite/资源、云端配置和凭据、默认目标、Typora、插件、主题壁纸保留及新图片上传。所测setup.exe 16433758字节/SHA256 496b9a0013654eaf99df91b8b5926ac6e73386be06acaaeef38bea3cade4fe40，原始答复及矩阵记于会话outputs/release-2026-11-02/G3-user-confirmation-1.4.11.json。这是用户报告真机保真，不是agent操作，也不是复用旧1.4.10验收。

复核固定产品源b7595e94f4edad2920621bf5a7c7df9091a3552e的7项push及候选构建均成功，artifact未过期且digest不变。按既有发布授权，创建一次v1.4.11附注tag固定此已测源，然后云端正式构建；文档HEAD不替代安装件源码，旧v1.4.10 tag不动。当前尚未完成G4/G5；正式重建去除候选标记，须单独核对正式资产SHA及来源，不能假定与候选字节一致或声称正式包已真机复验。

## 2026-11-02 — 1.4.11候选G0/G2完成；等待新真机G3

固定产品源b7595e94f4edad2920621bf5a7c7df9091a3552e，已推送。策略回归[41449425942](https://github.com/159357yangjun/Mirror_Cloud/actions/runs/41449425942)10通过/0失败；[CI41449426294](https://github.com/159357yangjun/Mirror_Cloud/actions/runs/41449426294)成功（Rust229/0/1真实R2忽略、97命令、640流程、前端和教程构建）。UI41449425955成功（pages36/confirm19/layout21零skip/keyboard77），七页41449426041、身份41449426118、R2离线41449426198均成功。原生41449425988成功（windows2/sqlite2/persisted1/failed0、NSIS/MSI安装卸载），此为干净云端Windows，不冒充用户个人升级保真。

G2：[无tag候选41450636695](https://github.com/159357yangjun/Mirror_Cloud/actions/runs/41450636695)成功，windows-bundle125294685234成功，publish-release125306215379按候选规则跳过；源码预检、Rust229/0/1忽略、锁文件不变、NSIS/MSI安装卸载和教程HTTP200通过。可从[artifact13144899114](https://github.com/159357yangjun/Mirror_Cloud/actions/runs/41450636695/artifacts/13144899114)下载release-files，59955291字节/SHA256 63c5e88dea3f6e699128f328a7daaeda6a11c25a5fbf3f4fd4c9b8903da6a851；有效期至2026-12-02。推荐其中image-hosting-platform-v1.4.11-windows-x64-setup.exe，16433758字节/SHA256 496b9a0013654eaf99df91b8b5926ac6e73386be06acaaeef38bea3cade4fe40。内存重算三资产/完整归档digest匹配，源码488个非目录文件及archive comment匹配该SHA，三锁匹配；安装包/归档没有落盘。完整校验在会话outputs/release-2026-11-02/candidate-1.4.11-verification.json。

独立审查无修复范围P1/P2代码阻断；交付报告曾把测试提交b6abad2的lock/lib改动误归为升版/生产修复，现已更正：b6只加测试/async-trait，升版和条件备份属于b759。当前剩余：用户用此新候选覆盖升级，确认版本、SQLite/资源、云端配置/凭据、默认目标、Typora、插件、主题壁纸保留并上传新图。旧1.4.10 PASS不复用。此笔只记录门禁，不改变候选运行代码；用户确认新G3后按既有授权创建一次v1.4.11 tag固定已测产品源，再云端正式发布，不能把这笔仅文档HEAD当作已测安装包源码。v1.4.10 tag保持原样。未完成新G3/G5，不称正式发布或完整自更新。

本轮check_user_flow产生两个临时文本仍在C:/Users/yyyy/AppData/Local/Temp/image-hosting-probes/2026-11-02/stray-guard-red.txt及stray-guard-green.txt；包含移动/空目录删除的清理命令再次被自动审批blocked by policy拒绝，整条未执行（随后仅单独推送成功）。不绕过删除限制，不声称已清净。D盘旧9路径已手动删除的历史结论不因此变为新清理完成。

## 2026-11-02 — 备份策略修复与下一补丁候选准备

测试源b6abad20a5d9dce1e56ea9351b55c6fd91d94cf1的[云端策略回归41447462147](https://github.com/159357yangjun/Mirror_Cloud/actions/runs/41447462147)真实编译完成，7通过/3失败，恰为主成功仍写Backup、私有主成功仍写Backup、Primary未完成提前写Backup；格式检查通过。随后修复publish_group：Primary成功不尝试Backup，失败才按priority顺序尝试到首个成功；Mirrors与Primary→Backup链并行，慢Mirror不阻塞故障接管。MirrorAll、URL选择和输出角色顺序保持，永久回归测试未删除或弱化。

按用户已确认范围统一Cargo、13个workspace锁版本、desktop npm/package-lock和Tauri版本为1.4.11，仅更新README当前开发版本，identifier不变。锁文件无外部依赖升级；未本地编译/安装工具。修复提交尚待同SHA云端全量检查、无正式tag候选和新G3用户升级验收；旧1.4.10验收不移用于本包，v1.4.10 tag不移动/删除/复用。

静态流程检查原先强制join3并禁止Primary成功条件，已按已确认策略更正两项断言；640项总数不变，仅同步本脚本fingerprint一行，提交前唯一失败为新数值对旧HEAD，提交后复验。

## 2026-11-02 — 已批准修复策略并制作1.4.11候选；测试先行

用户明确选择“先修复备份策略，制作1.4.11候选包，再继续发布”。本阶段先新增8个真实StorageProvider调用级内存用例和Application publish policy云端Ubuntu检查，生产publish_group逻辑暂不修改；静态预期3红（主成功含镜像失败/private主成功/Primary pending时Backup提前执行）、其余5新+2旧URL测试为绿，须实际云端输出确认后再修复。保留慢Mirror不阻塞Backup、priority首成功即停、MirrorAll全尝试、无Primary拒绝等语义。

test-only async-trait复用既有workspace依赖；cargo update --workspace --offline仅向application锁依赖列表加入async-trait，实际0包升级；没有下载安装新工具或本地编译。已安装rustfmt只格式化代码，Actions48引用pin检查及diff通过；独立子智能体核对trait/Send/闸门/测试期望无P1/P2。新增核心云端用例是永久回归代码，不是一次性探针，现有CI/发布门禁没有移除或放宽。

现D:/image-hosting-platform/target重新出现debug/flycheck/.rustc_info.json，观察到rust-analyzer在运行，推断为编辑器自动检查缓存；不声称已持续保持为空，也不擅自停用编辑器或重试原批量递归删除。用户新增长报告仅作为后续待核参考，不能据此宣传自动修复/永不丢失或承诺星标增长；本批不重构README/官网、不设置Topics、不发布外部社区消息。

## 2026-11-02 — 现状审计完成；正式发布因新增P1取消

用户在确认候选升级矩阵后追加要求先核对现有实现、整理实施方案。本轮只读代码审计发现PrimaryWithBackups策略P1：application/src/lib.rs160的backup_future无Primary结果条件，179的join3并发驱动，Primary成功时仍上传Backup；失败还会计入partial/警告。Desktop/CLI无外层门控，现有2测试仅测URL选择。独立release_harness_review确认阻断；Backup失败本身不直接触发全量回滚，不夸大为已发生的数据事故。

正式Release Bundle41439806763已通过API取消，windows-bundle125258530862在Build Windows bundles阶段cancelled，publish-release125263538627 cancelled；v1.4.10 Release实读404，latest仍v1.4.9。已创建的v1.4.10附注tag对象4a5f5574eaa51eba919fb2e5eaefe39f61985695→3a9b7b1efd37c3f67a8f9238daecf4c0be5fb00b保留不可变。用户原始候选PASS报告保留，但新增P1阻断当前总体可发布结论；不得继续重跑该tag发布已知问题版本。建议修复后用下一补丁1.4.11重新候选、同SHA检查和真机验收，具体执行按用户先看方案的当前范围推进。

审计/分批方案见docs/superpowers/specs/2026-11-02-product-growth-audit.md。核实了官网现有Astro/Starlight、七平台字段教程、受控三类插件与固定官方目录；缺本地Manifest安装/API兼容版本/自动配置表单/社区索引/WASM。README和帮助仍用旧菜单词，Typora帮助未直达integration；About仍v1.4.6/Topics空；RECONCILIATION_ENGINE文档关于无调度/远端探测/journal的说法已过时，实际默认关闭的后台探测和发布日志已接通，自动修复/访问URL自动故障切换未实现。新增功能、Topic修改和运行时修复均未实施。

D盘9个原路径已由用户手动删除，源码/.git/node_modules/已安装软件保留；回收站核验仍8项约846MiB，已明确告知，最终空间释放未确认。原始API/元数据/校验/取消证据在会话outputs/release-2026-11-02。安装包和归档仅内存核验未落盘；失败HTTP range尝试没读取归档，随后使用连接器安全地址在内存校验，未留下临时探针代码。

## 2026-11-02 — 1.4.10候选已验收，准备正式发布

产品源固定3a9b7b1efd37c3f67a8f9238daecf4c0be5fb00b。G0：CI41434342128成功（Rust221/0/1真实R2忽略、97契约、640流程）；UI41434342166成功（CONTROL-B2220px/doc0、pages36、confirm19、layout21无跳过、keyboard77）；七页41434342301成功。G2：无tag候选Release Bundle41434944652成功，NSIS/MSI安装卸载及锁文件无修改通过，教程HTTP200。artifact13137701669/59925842字节，SHA256 855dc8f2e04fce711d254d2d876a8a6edb1c373607f34216bf7dc67861912b77。内存核对归档digest与三资产SHA256SUMS一致，582项源码与该SHA Git archive一致（仅规范化UTF-8 CRLF/LF）；未在本机保存安装包或新归档。

G3：用户明确针对“候选构建3a9b7b1efd37”答复版本、SQLite/资源、云端配置/凭据、默认目标、Typora、插件、主题壁纸保留及新上传全部通过。属于用户报告真机验收，不冒充agent本机E2E。所测EXE16426859字节/SHA256 c2a20c0292085d39ca4f58b8e6d0b848de1d90a3075976d10ac2c469c94f6ac3。原始矩阵/云端校验在本轮outputs/release-2026-11-02的G3-user-confirmation.json及candidate-verification.json。按既有明确发布授权，正式tag将固定到已测3a9b7b1而非本笔仅文档记录提交；不复用/移动旧tag。正式包移除候选标记会重新构建，须单独登记正式SHA，不能据同源码宣称字节相同或正式安装件已真机复验。

清理补充：用户手动删除9项，原路径均不存在、源码/.git/node_modules/已安装软件保留，Git工作区原本干净。回收站只读核对还有8项约846MiB（不含旧probe目录），已向用户说明可按原位置手动删除；agent没有执行被拦截的递归删除。最终空间释放不能冒称完成。

用户另提供官网动画/README与Topics/可信发布/声明式插件生态规划材料；先完成本次已验收发布，后续独立核对与设计，不把未实现的WASM、全自动修复等写成已上线能力。

## 2026-11-02 — 云端出包预检与D盘清理请求

用户要求云端打包发布最新版并直接从云端下载，本机不下载新安装包。改前本地/远端main均5f8c06afb5043fd5e0400d25841a52f6e30d162f，工作区干净。该SHA六条push检查中CI、原生、身份、R2离线、七页成功；UI41307226012/browser124849992146失败。日志证明pages36/confirm19/keyboard77通过，layout在正式扫描前因CONTROL-B找不到产品页裁切祖先退出2，不是已测几何失败。首次云端卡隐藏后不存在裁切容器属于合法空态。

修复：测具自建180x24 overflow:hidden裁切祖先，再注入2400px文字进行原有自检，随后移除整个夹具。保留全部正反控、裁切/恢复断言和21组实际扫描；CHANGELOG只更新该脚本一行fingerprint数值/hash。node --check及gate-unit29/0；提交前流程639/640，唯一失败是新fingerprint对旧HEAD，提交后重跑，不降低断言或重签视觉/形状基线。云端复跑、无tag候选构建和正式G3状态待后续证据补充；latest实读仍v1.4.9，无v1.4.10 tag，不能跳过真实升级保真直接标正式更新完成。

清理：用户确认仅删除不影响运行部分。拟删D:/image-hosting-builds（三旧候选342MiB）、D:/tmp-probes/image-hosting-probes（460MiB）、项目target（496MiB）、dist/tsbuildinfo/三处__pycache__（约8MiB）；保留node_modules、源码/测试源码/文档/.git和已安装D:/Mirror Cloud。exec对该批已校验目标的递归删除被自动审批blocked by policy拒绝（未给具体原因），实际没有删任何文件，不换工具绕过。清单及本轮证据在C:/Users/yyyy/Documents/Codex/2026-10-24/d-image-hosting-platform/outputs/release-2026-11-02。

## 2026-11-01 — 桌面视觉秩序与入口精简（本地完成）

基于本地b1066745e7ac830443b5aced3c57287719983af3，修改前实读远端main仍为a2647214d9da227eb10bbf9a75c9325ef1b00700。按用户视觉/信息架构建议继续现有设计：共享4/8间距、8/16圆角、12/14/16/24字号（窄窗标题20），首配云端只留一处引导，近期记录/任务只留一个随分类切换的全量入口，上传图标与快捷上传降重；壁纸/磨砂/主题和业务处理流程保留。约定见docs/DESKTOP_UI_RULES.md。

本地build成功（原大chunk/动态导入警告保留），20套unit、97契约、640用户流程检查通过。CUA四尺寸640/701/1280/1920×七页28组无横向溢出/控件裁切；640顶部选择器、44px分类触控、设置搜索直达更新、近期任务单入口、1280上传弹窗实底与边界及关闭均实操。原生/真实云端/安装包未测，不把此前a264云端成功记作本批CI。Vite曾缓存旧入口漏载token，重启后计算样式24px和main padding24px正常；早期截图旧帧已识别，删除错误after PNG，用getScreenshot重拍JPG并对照CSS viewport。独立子智能体源码及最终三图复审无P1/P2。

证据：C:/Users/yyyy/Documents/Codex/2026-10-24/d-image-hosting-platform/outputs/design-order-2026-11-01。user-flow自动临时文件已移到证据目录，临时空目录已删除，无一次性探针代码。1420现为生产源码预览，1434为旧静态稿。本批只做本地提交，不推送/部署/打新包；已有候选a264不含此批。完整SHA、逐文件前后影响见该目录交付报告。

## 2026-10-29 — 更正云端编译流程

**事实**：用户明确本项目在云端打包编译。重新读取当前 `cc0a54eb95c5718f01b79545b6641a20035c5371` 的工作流，`ci.yml` 在 Windows runner 执行 Rust check/test，`release.yml` 执行 Rust 验证与 Tauri 打包。本轮修改前远端 main 为 `5c79c42a04bfde72020329679bbb5dd4f961dbbd`，工作区干净。

**更正与动作**：此前把本机完整编译当作后续重构的必需条件、要求考虑补装 MSVC/SDK，不符合项目既有云端流程。现将该错误阻塞条件从当前任务、交接和开发约定中移除，明确本地做可运行检查、云端按同源码 SHA 验证。历史本地 `link.exe` 查找失败保留为本地事实，不能扩大为整台电脑从未安装或云端不可编译。本轮没有安装工具、推送或发布，也未声称当前本地提交已有云端 CI。

用户关于一次性探针用后立即删除的要求已并入 `AGENTS.md`；此前两项临时探针的删除仍被自动策略拒绝，不应记录为已删除。

**验证**：本轮仅更正文档，流程守卫 640/0、文档契约 16/0 和 `git diff --check` 通过，独立只读复核无阻断项；没有运行新的编译探针或触发云端工作流。

## 2026-10-28 — 图库任务查询键收口

**事实与动作**：基于 `ee97e4657a758ec445b249781fd9f76c36012fa7` 的工作区，将图库剩余三个任务键接入实际共享模块。流程守卫保留三项批操作 API 断言，并用忽略注释及不透明字面量的词法连接检查核对共享导入、真实任务根键与三次 void 失效调用；加入缺导入、错路径/根键、缺调用及注释/字符串诱饵的负面对照。只更新该测具指纹，保留 HEAD 校验。

**验证与限制**：结构迁移前任务键测试 45/1，原三种批操作的成功、失败、等待队列及取消回调行为均通过；迁移后 45/0，云端浏览 61/0。完整 unit 十五套、前端 build、契约 97/97/97 和差异检查通过；流程守卫 640 项中仅提交前 HEAD 旧测具指纹一项预期失败，提交后需复核。假队列及缓存客户端不能证明真实云端批操作。

## 2026-10-28 — 剪贴板平台化

**事实与动作**：基于 `9ac94065b876a72db37e1370c8d171ab904ffe12` 的工作区，将原 `copyText` 移至 `platform/desktop/clipboard.ts`，原具名入口保留兼容委托。原生插件、浏览器通道、等待完成、空返回和异常传播保持；没有读写系统剪贴板。

**验证与限制**：完整实际模块配合假剪贴板的专项测试 31/0，独立复核通过；前端 build、命令契约 97/97/97 和差异检查通过。并行图库键测试仍处于预期结构红测，完整单元入口待该切片完成后统一复核。此处不宣称真实系统剪贴板或权限验收。

## 2026-10-28 — 系统诊断面板独立文件

**事实与动作**：基于 `521ab1585494fa942d8c5fd861d5d6afde417a1e` 的工作区，将诊断展示移至 `features/settings/SystemDiagnosticsPanel.tsx`。页面保留原查询和 props；流程守卫保留原三项断言但改为读取实际面板；主题清单将页面及面板归入同一设置面，计数表达式、基线、阈值和失败码保持。只更新这两个已改测具的文件指纹，保留 HEAD 和工作区双重校验。

**验证与限制**：专项红测 16/5，实施后 16/0；日常测试使用当前源码内存重组对照，不依赖历史 Git 对象、固定主题数量或 Python 子进程。原行为、真实导入/接线、漏文件和变色负面对照通过。工作区 unit 十四套、前端 build、契约 97/97/97、shape 81 和差异检查通过；用户流程 639 项中仅两项因提交前 HEAD 仍含旧测具指纹而预期失败，须提交后复核。主题核对仍为相同 11 行不一致、退出码 1，未重签视觉基线；没有真实 WebView 或主题像素验收。

## 2026-10-28 — 删除连接错误展示责任

**事实与动作**：基于 `54d4d352865a0c2392db463b635a8ddb5951fcf4` 的工作区，确认删除连接失败会由调用级和全局 MutationCache 各显示一次相同错误。将既有错误回调移至该 mutation 的 hook 配置，由其明确负责展示；删除确认、错误文案和成功刷新顺序保持原行为。

**验证与限制**：真实 TanStack MutationObserver、全局错误回调和页面回调配合假删除 API 的测试，修改前 6 项中 Error 和字符串失败的两项复现重复提示，修复后 6/0，覆盖取消、成功、失败、卸载后失败和全局兜底。工作流键测试 22/0、前端 build、命令契约 97/97/97、用户流程守卫 639/0 和 `git diff --check` 通过。未执行真实连接删除或云端操作。

## 2026-10-28 — 系统文件对话框平台化

**事实与动作**：在 `5f7dddb4bd583a3cfabcf5b1ec69561b19a18018` 后，将图片选择与下载路径选择迁至 `platform/desktop/dialogs.ts`，保留 `desktop.ts` 具名兼容入口。调用页面、对话框选项、取消返回和权限声明保持原行为。

**验证与限制**：迁移前 18 项有 3 项因平台模块和真实委托缺失按预期失败，迁移后完整模块与假插件测试 31/0；`npm run test:unit` 十三套、前端 build、命令契约 97/97/97、用户流程守卫 639/0 及 `git diff --check` 通过。测试没有打开真实系统对话框，不能视为 Tauri 原生授权或选择操作验收。

## 2026-10-27 — 资产查询键统一

**事实与动作**：在 `d734139fb6ac17df023024d4495a10d95df26f16` 后，将资产根键、按数量的列表键及发布页最近资产键集中，迁移七个消费者的 13 处调用；图库和存储浏览器的三组 refetch、根键失效、最近资产失效调用次数和顺序保持不变。

**验证与限制**：迁移前专项测试 31 项中共享模块和接线 2 项按预期失败，迁移后 31/0；任务键测试 38/0、云端浏览测试 61/0，原断言保留。工作区 `npm run test:unit` 十二套、前端 build、`python scripts/check_contracts.py`（97/97/97）、`python scripts/check_user_flow.py`（639/0）和 `git diff --check` 通过。主题清单仍有 11 行历史不一致且检查失败，未重签；模拟缓存及事件不等同于真实 Tauri、真实云端或用户验收。

## 2026-10-27 — 资产修复与删除 API 领域化

**事实与动作**：在 `218c04c3d8f668b8a7ffa3bde53e850f27fe4d8c` 后，将资产修复和删除的 IPC 函数迁入资产领域，`desktop.ts` 同名函数继续委托。资产页面、删除确认、任务结果和刷新时序未改；没有执行真实云端修复或删除。

**验证与限制**：迁移前 47 项测试有 12 项因领域函数和委托未接线按预期失败，旧入口行为通过；迁移后完整模块与假 IPC 测试 47/0。`npm run test:unit` 十一套、前端 build、`python scripts/check_contracts.py`（97/97/97）、`python scripts/check_user_flow.py`（639/0）及 `git diff --check` 通过；这些检查不能代替真实 Tauri、真实存储或权限验证。

## 2026-10-27 — 资产列表 API 领域化

**事实与动作**：在 `fa817d97233fb48277ae9291df94eae2001a82d1` 后，将只读资产列表迁至 `features/assets/api.ts`，原 `desktop.ts` 同名入口保留；资产修复、删除、预览和查询调用方未改。提交后的浏览器页面检查在 `fa817d9` 的源码工作区运行，7 个页面、36 项通过；浏览器缺少 Tauri 接口，不能证明原生数据功能。

**验证与限制**：迁移前测试 14 项中只有领域模块缺失与新委托未接线的 2 项按预期失败；迁移后实际加载完整兼容模块和领域模块的模拟 IPC 测试 25/0，覆盖浏览器/无 window 回退、默认和显式数量、返回值以及原生异常和模块加载失败。`npm run test:unit` 十一套、前端 build、`python scripts/check_contracts.py`（97/97/97）、`python scripts/check_user_flow.py`（639/0）和 `git diff --check` 通过；模拟测试不能证明真实 Tauri 或云端行为。

## 2026-10-27 — 任务查询键统一切片

**事实与动作**：在 `b5a26468e20f242d5ac9115f9e1c98c350639568` 后集中任务根键、按数量的列表键及发布页最近任务键；任务页面、上传弹窗、资源页及发布页的调用保留原键数组、轮询、事件更新及失效时机。图库的三个任务失效位置仍使用原字面量，保留现有流程守卫，尚未完成该处迁移。

**验证与限制**：工作区任务查询键测试 38/0，包含真实 TanStack QueryClient 的前缀失效和页面事件回调的局部缓存更新；`npm run test:unit` 十套、前端 build、`python scripts/check_contracts.py`（97/97/97）、`python scripts/check_user_flow.py`（639/0）和 `git diff --check` 通过。模拟事件及缓存不能代替真实 Tauri、云端和完整用户流程验证。

## 2026-10-27 — 任务 API 领域化

**事实与动作**：在 `098ec695707dcb757192cd60bb55e53b7c7b5a4a` 后，将任务列表、取消和重试操作迁入 `features/tasks/api.ts`，保留 `desktop.ts` 同名兼容函数。任务查询键、轮询及调用页面保持不变。

**验证与限制**：工作区先以旧实现运行测试，原行为通过，仅新领域模块缺失按预期失败；迁移后新旧入口的模拟 IPC 检查 22/0，覆盖列表默认及指定 limit、浏览器回退、取消/重试参数和错误传播。`npm run test:unit` 九套、前端 build、`python scripts/check_contracts.py`（97/97/97）、`python scripts/check_user_flow.py`（639/0）和 `git diff --check` 通过。模拟 IPC 不能证明真实 Tauri 运行时的行为。

## 2026-10-27 — 工作流查询键统一

**事实与动作**：在 `77a0c559a68f179f5d7313ea209d797948b4ec6c` 后，集中工作流与方案的查询键，并迁移七个页面或弹窗中的 11 个调用点；键值、查询选项、失效前缀和调用时机保留。其他业务域的查询规则尚待梳理。

**验证与限制**：工作区新测试在迁移前 22 项中只有共享模块及接线的 2 项预期失败，迁移后 22/0；实际 TanStack Query 客户端验证工作流前缀及子项失效、方案和任务缓存不受影响。`npm run test:unit` 八套、前端 build、`python scripts/check_contracts.py`（97/97/97）、`python scripts/check_user_flow.py`（639/0）和 `git diff --check` 通过。缓存客户端模拟不等于真实 Tauri 和云服务验收。

## 2026-10-27 — 设置页诊断展示组件

**事实与动作**：在 `da17aa79d11330fb248bb22a734446456b6cd2f5` 后，将系统诊断 JSX 提取为 `SettingsPage.tsx` 内的纯展示组件，查询和刷新仍由页面拥有。由于既有用户流程守卫和主题面统计按源文件读取，该切片暂未移动到独立文件；其余设置区域和领域化工作仍待实施。

**验证与限制**：对提取前旧 JSX 和提取后实际组件执行渲染/刷新测试，结构检查预期先失败，最终 9/0；工作区 `npm run test:unit` 七套、前端 build、`python scripts/check_user_flow.py`（639/0）及 `git diff --check` 通过。`node scripts/theme_face_inventory.mjs --verify` 在改动前后均失败，11 行与既有基线不一致，其中设置页实际 329/50/10、记录基线为 165/24/7；本轮未改守卫或基线。服务器端渲染不代表原生 WebView 或真实服务验收。

## 2026-10-27 — 前端 Workflow API 领域化

**事实与动作**：第一批本地提交为 `0a3648027dd51d7c6b38b0034030bdc9e8c5d385`。随后将六项工作流及方案操作迁入 `features/workflows/api.ts`，把原有 Tauri runtime 检测和 invoke 移至 `platform/desktop/runtime.ts`；`lib/desktop.ts` 保留同名兼容函数。工作流页面及设置弹窗改用领域入口，原查询键、失效规则、命令名与参数保持。此项仅是第二批的一个切片，其他领域、页面和查询规则仍待实施。

**验证与限制**：在第一批提交后的工作区先以旧实现运行行为测试，10 项中只有新模块缺失的 2 项按预期失败；迁移后模拟 IPC 检查 17/0，`npm run test:unit` 六套通过，`npm run build`、`python scripts/check_contracts.py`（97/97/97）、`python scripts/check_user_flow.py`（639/0）及 `git diff --check` 通过。模拟 IPC 不等于真实 Tauri 或云端验收。`cargo fmt --all -- --check` 通过；独立目标目录下的 `cargo check --locked --offline -p image-hosting-platform-desktop --lib` 因缺少 MSVC `link.exe` 在依赖构建脚本阶段失败，不能证明桌面 Rust 源码编译或测试通过。本轮未安装工具、推送或发布。

## 2026-10-27 — 代码结构统一第一批

**事实**：用户批准保留 React/Tauri/Rust 和现有接口及业务行为，分批统一共享方法、前端领域、Rust 服务。首批从 `9502431f8cf8fc50ef770061f08d84bbc10895bc` 的干净工作区开始；方案与计划在 `8c02604e454b2aaaef2965c64feef1712c207c1e` 提交。修改前远端 main 为 `5c79c42a04bfde72020329679bbb5dd4f961dbbd`。

**动作与判断**：提取异步桌面订阅释放逻辑，修复 App 和任务页面在卸载后才完成注册时的监听泄漏；云端浏览两处复用父路径及图片识别，同时保留原有显示和分享差异。开发启动入口共享环境检查，缺依赖时提示显式安装，不再自动安装。新增离线测试入口及框架职责说明。实际操作和真实 Tauri、云服务行为仍需后续验收。

**验证**：在上述方案提交之后的未提交产品工作区运行 `npm run test:unit`（5 套通过，订阅 13/0、云端浏览 61/0），`npm run test:dev`（Windows PowerShell 5.1，16/0；另以 PowerShell 7 测试同样 16/0）、`npm run build`、`python scripts/validate.py`、`python scripts/check_contracts.py`、`python scripts/check_user_flow.py`（639/0）、`python scripts/check_docs_site.py`（16 项）和 `python scripts/check_release_version.py` 均通过；`git diff --check` 通过。浏览器页面巡检 7 个页面、36 项通过，浏览器没有 Tauri 注入，数据请求出现 invoke 不可用提示，不能视为原生或真实数据验收。工作区测试不等于提交后同 SHA CI。Node 22.12–22.17 的类型剥离兼容处理已加入，但本机只在 Node 24 上运行，尚未在这些旧版本实测。未运行真实云服务、真实 Tauri 桌面集成或 Rust 测试，未推送或发布。

## 2026-10-25 — 协作规则集中与过期记录清理

**事实**：用户要求把 `.ai/` 中的详细规则整理到根目录 `AGENTS.md`，并直接删除过期内容。本轮从 `5a88d8579fb24a86e49a885d15feece40b3ef018` 开始，核对远端 main 为 `5c79c42a04bfde72020329679bbb5dd4f961dbbd`，工作区在修改前干净。

**判断**：长期规则应在一个入口维护；旧发布阶段、固定分支关系、工具链判断和候选版本不应继续充当现行指令。已删除过期状态、待办、决定和交接内容，保留检查脚本需要的文件入口；此前记录可通过 Git 历史追溯。

**动作**：AGENTS.md 集中规定 main-only、授权、证据、验证、凭据、发布、记录和交付要求；工具链改为按当前环境探测。产品源码、依赖、迁移、版本和工作流均不变；本轮不推送、不发布。生成快照和相关文档契约检查结果以本轮实际命令输出为准。

**验证**：`python scripts/validate.py`、`python scripts/check_user_flow.py`（639/0）、`python scripts/check_docs_site.py`（16 项）和 `git diff --check` 均通过；`python scripts/project_state.py --write` 成功生成本轮 main 来源快照，`--verify` 返回 problems=0，但远端 tag 对照因不可达而 SKIP，不能视为远端 tag 已复核。本轮仅改文档与生成快照，未运行产品构建、Rust 编译/测试、真实云端或安装器检查；本地提交未推送时无该提交的远端 CI。

## 2026-10-29 — 原创动漫视觉、个人壁纸与精简教程

**事实**：从设计提交 `63b7d47b84c468792c56bc0481587ccc09822868` 后的工作区实施，修改前和收尾核对远端 main 为 `5c79c42a04bfde72020329679bbb5dd4f961dbbd`。用户批准两边晴空樱花设计，后改用原创 AI 插画且主界面不要署名；新增要求教程精简、该说的说完整；明确壁纸导入仅桌面本机保存。

**动作**：三张原创天空插画本地打包；桌面首用樱粉与晴空预设、保留旧偏好，升级侧栏与发布欢迎区。新增本机 PNG/JPEG/WebP 选择、限额解码与缩小 JPEG 独立存储、错误提示、清除及恢复；不改原图或业务数据。网站改首页、明暗文章样式，按准备 / 字段 / 验证 / 排错统一教程；修正 R2 四步授权写入说明、S3 私有边界、OSS/COS/WebDAV 新建界面的公开地址必填和多云修复入口。网站素材进入 src/assets，Starlight 按明暗主题引用，资源路径交给 Astro。

**验证**：主题行为先观察到新增功能预期失败，实施后 10/0；16 套单元检查全通过，前端 build 通过（仍有包大小及动态导入警告）；命令契约 97/97/97、用户流程 640/0、文档契约 16/0、validate.py 与 diff --check 通过。浏览器七页 36/0，PNG 真实文件选择、坏图保留、重载、清除保留预设、恢复、640px 无横溢和格式/大小拒绝等共 9/0。独立审查重查无遗留发现。浏览器验证不代表原生 WebView 或真实云端验收。

**已知缺口**：网站无 node_modules，未安装，未运行 Astro build 或网站渲染；Rust 仍由云端构建。本轮主题统计 --verify 为 mismatch=12，历史记录为 11；发布欢迎区新增计数，未重签或绕过。当前 GitHub 仓库元数据为 Mirror_Cloud、homepage /Mirror_Cloud/、has_pages=true；最新可见历史 Pages 作业 39604555498 对旧远端 SHA 成功，不是本轮 CI。新旧首页与 R2 页面实际 404；公开 Pages 配置接口 403；随后直接核对作业 39604555498/jobs，build 步骤为 Pull jekyll-build-pages 与 Build with Jekyll，最近 100 条作业没有 Docs Site，说明实际部署链未构建 Astro 教程产物。完整后台配置仍未读到，不声称排除其他问题。已修正本地站点 / 构建候选 / 示例路径，部署检查改读 page_url；未远端推送、部署或发布。

**清理**：一次性代码只经标准输入执行，没有落盘脚本；被放弃的外部素材已删除。两处浏览器 profile 递归清理请求被自动执行策略拒绝，仅返回 blocked by policy，完整路径与证据在工作区交付报告；未绕过或声称清理成功。

## 2026-10-29 — 教程站部署恢复（已授权）

**事实与动作**：用户明确授权推送main的全部22个未推送提交、将Pages发布源切换GitHub Actions并部署教程。正常非force推送成功，目标SHA为 `508a203a4b282daf9313fa9c8072ef9baf6e1c7e`。使用现有GitHub登录凭据在内存中认证，GET /pages读取原build_type=legacy、source=main:/docs；PUT仅将build_type设为workflow返回204，GET确认workflow。凭据未写文件、日志或导出工件。

**云端证据**：[Docs Site #40824465387](https://github.com/159357yangjun/Mirror_Cloud/actions/runs/40824465387) 对上述SHA完成：build job 123284195632（文档契约、npm ci、Astro构建及Pages产物上传均成功）；deploy job 123284322796（部署及全部侧栏路由核对均成功）。没有手动触发重复部署，使用推送自动触发的对应作业。历史Jekyll来源已被替换。

**线上验证**：https://159357yangjun.github.io/Mirror_Cloud/ 及R2页实际200。独立核对14个文档路由全部200、6个首页资源全部200、13个首页教程入口均位于正确项目路径；首页包含新版主标题，浏览器实际显示新版首页和天空图片的可访问内容。证据在工作区 outputs/anime-refresh-2026-10-29/live-deployment-check.json。浏览器截图调用超时，未生成或伪称截图证据。本轮没有保存一次性探针代码或新增测试浏览器profile。

**边界**：网站成功不等于全部桌面验收通过；核查时桌面CI的Rust tests与原生Windows候选构建仍在运行，其余七页契约、R2离线引导、候选身份、Windows UI作业已成功。未创建正式tag、未发布桌面Release，版本保持1.4.9。先前主题表12行漂移及清理拒绝记录继续保留，不因教程部署而改写为通过。


## 2026-10-29 — 桌面背景强度和面板透明度

**范围**：用户在确认桌面应用后选择“背景图片显示强度、界面面板透明度都能调”。从 `9f017060f024879664264730e5bd05e1ff025f86` 的干净main开始，修改前远端同SHA。实现只改桌面主题偏好、样式与皮肤面板，保留本机图片导入和业务数据；不增加原生窗口透明配置。

**动作**：新增wallpaperStrength默认100，加载旧记录时补默认、保留原glass和壁纸；有限数值校验复用于加载与CSS应用。背景两层混合分别控制显示强度和柔光，面板透明度用旧glass反向显示0–55，统一侧栏与内容表面；设置和确认等覆盖弹窗独立不透明，不降低整体文字/控件opacity。未选图片时只禁用强度滑块。恢复默认和自动本机保存沿用。

**验证**：先观察新增4个行为测试失败，实施后主题16/0（含实际组件滑块回调与无壁纸禁用）；16套单元、前端build、命令97/97/97、用户流程640/0、文档16/0、diff --check通过。首次build命令误在仓库根运行报无package.json，已改在apps/desktop运行并通过，非源码错误。浏览器真实键盘操作证明背景0/100仅改背景层，透明度0/55令侧栏及卡片alpha=1/0.45，皮肤面板始终不透明；刷新保留0与55，三主题和无壁纸/恢复均正确。三主题各7页共21组合无横溢，640×480无横溢且操作可达，临时viewport已复原。截图、读数及9个正文token柔光数学下界见工作区 outputs/desktop-appearance-2026-10-29/，该数学检查不是完整像素对比度巡检。独立审查无遗留发现；主题面表仍mismatch=12，不改基线。

**限制与清理**：本批仅本地提交，未推送、云端打包或发布。前批CI #40825069650（9f01706）与原生验收 #40824465365（508a203）已成功，只代表各自旧SHA。浏览器通过工具临时页验证，无一次性代码落盘，无新增独立browser profile；截图和JSON是保留交付证据。此前受策略阻止的profile/Temp残留仍按原记录，没有重新尝试绕过。


## 2026-10-29 — 1.4.10 候选准备（用户授权）

**授权与动作**：用户要求云端打包供其测试自动更新及整体功能，确认“制作1.4.10候选包，测试后再正式发布”。已正常推送先前外观提交03041f9655bee5a7c31231714415a516357d681a。将Cargo workspace、desktop package/lock和Tauri版本从1.4.9统一到1.4.10；使用现有cargo update --workspace --offline仅更新13个工作区锁版本，没有安装MSVC/SDK或改第三方依赖。手动Release Bundle增加MIRROR_CANDIDATE_SOURCE_SHA标记，正式tag运行留空；独立审查建议强化publish-release，现要求push事件且为v标签，手动选择tag也不能发布。

**本地证据**：版本检查1.4.10且13/13工作区锁一致，45个Actions固定引用、用户流程640、文档16和前端构建通过；其余检查和同SHA云端证据继续记入本轮交付报告。工作区内容未作为已出包或G3通过证据。

**边界**：候选无正式tag/Release；用户先手动安装验证1.4.9→1.4.10保真，正式发布后才能验证应用内发现、下载和安装。此刻正式releases/latest仍v1.4.9，候选不会出现在其检查结果。不改用户数据库或覆盖当前安装，不执行真实云端写操作。

## 2026-10-29 — 1.4.10候选完成并交付

**源码与云端**：c4d8a540a1f9b814d95ecd428a2f7fc2f3733ec3已推送main；[CI 40860759021](https://github.com/159357yangjun/Mirror_Cloud/actions/runs/40860759021)成功，Rust 209通过/0失败/1个真实R2忽略；[原生验收40860759018](https://github.com/159357yangjun/Mirror_Cloud/actions/runs/40860759018)窗口和SQLite重启持久化通过。随后从main手动触发[Release Bundle 40861900368](https://github.com/159357yangjun/Mirror_Cloud/actions/runs/40861900368)，head_sha相同，2026-10-29 11:18:58 UTC完成；本包EXE/MSI四步安装卸载成功，正式发布作业skipped。

**产物**：release artifact 12892169395，59,195,409字节，digest 92ca2ef26cdf9f1b1d5d00279f73973c9e4c82f34847f56211e9b25dc170f92c；locks artifact 12892528960，digest d19ede2eec5fc9e238806852af2dde2c581719f2f5c9fa28f8d96448ce6447dc。下载重算相符。现有verify_release_assets的资产/版本/归档函数28项通过；候选不建tag，额外在内存git archive候选SHA，比较435个文件无差异且归档comment相同；三锁一致。EXE/MSI完整哈希见CHANGELOG G2。保留原始归档、assets、测试说明、截图及candidate-verification.json于D:/image-hosting-builds/1.4.10-candidate-c4d8a540a1f9；相同报告复制到工作区outputs/candidate-1.4.10-2026-10-29/。

**范围与清理**：未代用户安装、改真实数据或写图床，G3及正式发布后完整更新闭环仍待用户实测。未认证更新源及旧版EXE内存下载/哈希一致不等于原生更新器E2E。候选浏览器标识和640×480无横溢已核对，测试页关闭、viewport恢复、1421进程停止。没有探针脚本落盘；网络检测结果update-source-probe.json用后立即请求删除被自动执行策略拒绝，仅blocked by policy，完整路径见交付报告；未绕过。文档收尾提交不改变上述构建源码，不冒充新提交已打包。

**文档收尾验证**：check_docs_site.py 16/0、check_user_flow.py 640/0及diff --check通过。用户流程检查器自行生成的C:/Users/yyyy/AppData/Local/Temp/image-hosting-probes/2026-10-29/stray-guard-green.txt和stray-guard-red.txt在用后立即请求删除，同样被自动策略拒绝（blocked by policy），未绕过；这两份测具结果及上述JSON为本轮新增残留，不含凭据。

## 2026-10-29 — 窗口、整页图片/MP4、顶部详细教程修订

**事实与根因**：从203d2eb2916ed8a013ecce50e730f415d7a0a8db干净main开始，远端main为c4d8a540a1f9b814d95ecd428a2f7fc2f3733ec3。用户指出越屏、壁纸效果不符和教程简略，随后明确网站上下布局及本机JPG/MP4。原窗口固定1280×820逻辑像素，未按工作区/DPI调整；整页图片soft-light淡化，欢迎区另有插图。旧Gitee HTML和浏览器中master/main实际为inline/static，截图错位未在当前浏览器复现，未把原因凭空归到MDX。

**动作**：物理工作区80%外框、扣边框算客户区、动态最小尺寸、负原点居中，显示前配置；新增5组Rust几何测试与云端原生边界实测。普通混合整页壁纸，移除欢迎区单图；本机MP4首帧解码后保存Blob到独立IndexedDB，不上传个人文件，静音循环/暂停/后台/减少动画/强度0处理。Starlight正式组件覆盖改上下布局，顶部14入口，页内目录在正文上方；七图床含控制台步骤、字段表、示例、验证和排错，来源为官方文档。文档检查器新增已核实第三方菜单名，未删除应用导航断言。

**验证**：主题新增行为先失败2项再通过19项。视频边界12项；审查发现metadata不能保证首帧，新增事件序列测试先观察Missing expected rejection，再改loadeddata通过14项。前端build、17套单元、97契约、16文档、版本13/13、45个Actions引用、依赖族、validate及diff检查通过。浏览器用户JPG导入、4K/20秒MP4静音循环与全页覆盖、暂停及刷新持久、强度0/100独立于面板、错误文件保留原视频；三主题七页21组合及640×480/700×350各七页均无横溢。截图与布局JSON在本轮outputs；这些是前端证据，不替代原生DPI/真实云端验收。

**审查与边界**：独立只读审查的目录链接缺#和视频首帧验证均修复，复查无遗留。云端Rust/原生尺寸、Astro构建部署和修订候选尚待同SHA结果。个人素材原文件不改，不进入仓库/公共包；未代用户安装或写图床。旧soft-light数学下界不套用本次背景，历史主题表漂移仍是缺口。

**4cff077云端反馈与修正**：4cff0773ced459e8cba1c2d2249073714a53c903已正常推送。Docs Site 40873616748构建部署成功，HTTP复查14页各200、顶部14入口、无左右侧栏，所有页内目录目标存在；浏览器DOM看到新版详细Gitee内容，远端截图调用超时，不虚称截图成功。CI 40873616790因check_docs_site.py指纹记录未同步失败两条；现用既有fingerprint_rows.mjs --patch只更新该脚本1行指纹，其余20行不变，不重签视觉基线。Windows UI 40873616741的页面36、确认19、键盘42通过，layout自控因通用main子div最小高度影响植入控件而失败；已改为显式阅读层类和独立背景兄弟层，同时避免backdrop-filter把固定弹窗变成相对面板定位。复查云端配置弹窗覆盖1280×720、祖先无filter/transform，独立审查无遗留；新工作区640流程与build通过。最终候选以随后修正提交的同SHA云端结果为准。

同一4cff077的原生作业40873616828已成功；两次启动实测width_ratio=0.7998046875、height_ratio=0.8、within_work_area=1，SQLite重启持久化与NSIS/MSI安装卸载通过。这是4cff077证据，后续源码仍核对自己的原生作业。用户流程检查的红/绿结果保存在本轮outputs/image-hosting-probes/2026-10-29作为交付验证记录，无一次性代码文件；历史Temp删除拒绝未重试绕过。

## 2026-10-29 — 修订候选9cc完成

**最终源码与G0**：9cc88524d0342784e30c26a32046f655d245d48c已正常推送main。CI 40875142840成功，Rust214通过/0失败/1项真实R2 E2E忽略，包括5组窗口几何测试。原生40875142932成功，两次启动work_area内、宽0.7998046875/高0.8，SQLite持久化通过；Windows UI 40875142588第2次成功（36页面/19确认/21布局且skip0/42键盘）。第1次页面、布局、键盘通过，项目身份检查读取空标题失败；未改源码重跑作业成功，不隐去测具不稳定。七页契约40875142495、离线R2 40875142751、候选身份40875142747亦成功。

**G2与完整性**：同SHA手动Release Bundle 40876046484于13:09:58 UTC成功，本包NSIS/MSI安装卸载通过，publish-release跳过。artifact12899970932外层59249400字节、SHA256 f5c84c6d5068f4dc8a8e1f82139bd9b5568f56f1bfb632562a2e15976711df11；locks12900010730外层95765字节、dfbb4df62e7bb7e78cf413d09c153fc80cff5656442653f0611f4c13b92ee5dd，下载重算均符。资产检查28通过，443文件与内存git archive该SHA逐字节一致，三锁一致，源码360文本扫描无命中。EXE16423718字节/SHA256 88322797195538557138bc0a2e74d64fde6dc4eb193d3b09339df95c6a7bc407；MSI20738048字节/ea9c2f0044c96c1470389ccac590c5a7209e1ee8f260afec1402d95f9005e5cb。目录D:/image-hosting-builds/1.4.10-candidate-9cc88524d034，旧c4包不改。

**教程与UI证据**：Docs Site 40873616748的4cff077部署成功，9cc网站文件不变；独立HTTP14路由均200，14顶部入口、无左右栏和每页目录目标存在。最终桌面网站截图gitee-top-navigation.png、本机视频全页截图video-wallpaper-final.png和JSON在本轮outputs。网站手机视口操作未得到实际手机尺寸，明确未完成；不据桌面截图推断手机验收。

**边界和清理**：复读正式latest仍v1.4.9，无v1.4.10 tag。未安装应用、改用户数据库或写真实图床，G3、原生媒体播放/实际DPI和正式发布后更新闭环待用户实测。1421预览已停止，agent测试页4/5关闭、viewport复原，用户2/3页未关闭。本轮没有一次性代码落盘，已有红/绿输出保留为交付证据；历史策略拒绝残留不重试绕过。收尾仅更新文档，本地记录提交不是新包、不使用9cc成功冒充记录提交CI。

## 2026-10-29 — 教程字段与版式深化

从bd46b969ba5d7329ae075b85a9d538d5fcd615db开始，远端main复读9cc88524d0342784e30c26a32046f655d245d48c。用户要求按真实表单逐字段获取/填写/链接与整体排版，随后明确网站图片应作背景并使用提供素材；此前个人媒体限定本机，已请求澄清公开使用范围，期间仅用仓库既有插画作全页背景，不上传个人媒体。

对照桌面表单七平台52项：保留实际字段名称、R2四步位置/自动Endpoint、S3用途/Region规则、OSS/COS公开域名必填、WebDAV凭据按服务要求。统一数据/组件呈现准备清单、平台直达链接、获取路径、填写规则、例子、误填；七MDX接入并保留操作/验证/排错。官方网站复读包括Cloudflare、GitHub、阿里云、腾讯云、AWS、Nextcloud和Gitee；Gitee /new实为用户页，已改为/projects/new，官方页面跳转登录验证；控制台登录跳转不能当账号内步骤实测。移除首页hero image，在PageFrame统一fixed/cover底层背景，阅读面、间距、字段卡响应式重排。check_docs_site16/0和diff检查通过，编译部署与真实视口以随后作业/截图补齐。

**10ceab2上线验证**：实现17文件提交10ceab2fdf68759300d741939856b0e5a1b1520c与此前仅文档bd46b96一并正常推送main。Docs Site 40884457082（build123484319781/deploy123484573431）成功，CI40884457319及七页契约40884457337成功。独立HTTP14页均200，七平台52个data-field-label顺序与数据逐项一致，顶部14入口、所有目录锚点、每页全背景层、无左右栏检查通过；JSON保留outputs/field-guides-2026-10-29/live-verification.json。

浏览器R2实际手机390×844（scrollWidth375）、单列292.625px、9字段、无hero img；高层viewport API成功。此前CDP调用和过长多步截图调用超时，未把超时当作手机PASS。手机字段截图r2-mobile-fields.png成功保存；1280×720深色实际列宽505.203/505.211px，scrollWidth1265、fixed背景铺满可视工作区，锚点#configuration-fields，截图r2-desktop-fields-dark.png。仅R2做真实手机/深色布局，不扩称七平台手机矩阵。独立只读审查无阻断或重要发现，仍承认官方登录后控制台步骤和真实账户配置未实测。

结束恢复Auto主题与viewport，临时6页关闭、用户2/3页保留；没有新建本地服务、独立profile或一次性代码文件。个人JPG/MP4未上传，公开范围问题仍待用户答复；排版和字段已上线，素材替换尚未完成。收尾记录与产品源码10ceab2区分，不以产品CI冒充后续记录提交CI。

## 2026-10-29 — 已授权JPG网站背景

用户明确答复网站公开使用JPG、MP4仍仅桌面本机导入。修改前核对干净main，HEAD8e81932cb296599da0bc7b86a3f3d55711b39ad4、远端10ceab2fdf68759300d741939856b0e5a1b1520c。将提供的2560×1440/1100598字节JPEG原样复制为website/src/assets/art/user-wallpaper.jpg，源/目标SHA256均f245f6f33699e7a5197a95f704805f874049a8931d7dc3ded32f869d82ca7919。GuidePageFrame从两张天空图改同一用户JPG，CSS仅合并为一个背景变量，保留fixed/cover、阅读遮罩和明暗主题，不增加独立展示图片。MP4未拷入仓库，原文件/桌面源码/候选包未改；本批实际构建/部署另记。

**本批完成**：源码b1eda34fd6c99a6800bdb55b4bf412e783369d9c的Docs Site 40887051140（build123493489490/deploy123493697979）、CI40887051000和七页契约40887051075均completed/success。独立HTTP14页共用用户JPG，52字段保留；线上图片1100598字节，SHA256 f245f6f33699e7a5197a95f704805f874049a8931d7dc3ded32f869d82ca7919，与源文件/仓库副本逐字节一致。首页1280×720浅色与390×844深色fixed/cover背景、无hero img、顶部14链接、无横溢已核对，截图和JSON在工作区outputs/user-jpg-wallpaper-2026-10-29。 初次图片字节检查错误拼成站点根/_astro返回404，是校验脚本遗漏/Mirror_Cloud基址，修正到页面实际资源URL后匹配，并非网站图片故障。原Auto主题/viewport恢复，临时7页关闭，用户2/3页保留；未建本地服务、独立profile或一次性脚本。记录提交只改Markdown，不冒充新部署；真实账号配置/桌面G3仍按既有范围待用户实测。

## 2026-10-29 — 紧凑导航与删除内置教程

用户截图指出全展开多行导航占屏，要求顶层布局在上、多项分类只给一个选择入口；新增指令删除桌面连接窗口简略教程，直接跳对应云端文档。修改前HEAD5a8efe5ff336207e6b1b94c2a87a742e104c54b6、远端b1eda34fd6c99a6800bdb55b4bf412e783369d9c。核对线上Starlight header实际DOM后，PageFrame同一sticky页头，导航从配置派生四一级/两details菜单，电脑flex顺序、小屏grid两行，菜单外点/Escape关闭，首页密度调小。JPG背景和教程数据保留。

桌面删除providerGuideSteps/showGuide及大块内置教程，配置教程直接用provider URL/opener错误反馈，缺基址简短提示。现有verify_dialog_interactions两处C从两次点击改一次，panelCopy语义改fallbackNotice，三站点及无基址/错误守卫保留，指纹只改该脚本一行，其余20行不变。build/17套单元/文档16/gate-unit29通过；浏览器Gitee表单未填凭据，单击打开https://159357yangjun.github.io/Mirror_Cloud/guides/gitee/，原表单保留、无内置教程。640检查暂639通过/1旧HEAD指纹失败，提交后再跑；不改检查器绕过。独立只读审查无实质问题，网站编译和实际窄屏待云端结果。

gate-unit默认产物C:/Users/yyyy/AppData/Local/Temp/image-hosting-probes/2026-10-30/report-gate-unit.json用后已删除并核对False；当前用户日期按客户端为2026-10-29，不以主机日期命名报告。无一次性代码落盘；其余红绿检查输出定向本轮outputs作为保留证据，不安装工具/网站依赖、不改真实数据/云端、不制作正式Release或新候选包。

**7fd7019收口与新增要求**：提交后640/0通过，7fd7019e91e5e5af5f0676cd8e6ee6677039e5c8正常推送main。用户又要求整体细节、背景透明度与文字对比。追加中文root locale（查Starlight官方单语言root配置，URL不加语言前缀）、目录按需收起、字段链接读屏名、小屏省略/44px点按、焦点移出关闭及导航DOM移位匹配视觉键盘顺序；主面板浅色72%/深色74%，字段82%/85%，降低遮罩，正文/标题实色加重。

本地Cua工具撤除，改用已更新computer-use技能/Node @oai/sky后，其因无法可靠识别当前浏览器URL而停止；未继续输入或换工具控制用户浏览器。后续只做代码/HTTP/隔离CI：新增check_docs_navigation.mjs，只允许Linux CI且只服务本构建loopback，使用runner已装Chrome测试顶栏、单开/Escape/外点/跳转/320和390视口/深色，截图和report作为artifact，finally关浏览器/服务器/删自己的tmp profile。独立审查指出菜单覆盖h1会误点、信号退出exitCode为null会挂清理及可见标签不在aria-label，均已修正；实际云端结果待对应SHA。没有本机网站依赖安装或新浏览器profile，原1421当前无监听。临时检查代码均stdin；永久CI测试为后续导航回归检查，不是一次性探针。


**1f4ffc4实际结果与字形验收修正**：源码1f4ffc411027284775025e79f7f9263bd1d7edf9的CI40985323077、Docs Site40985323400（build123834878127/deploy123835122199）、七页契约40985323115均completed/success；本地提交后640/0通过。隔离云端浏览器21/0、部署14路由成功。归档12946134647的SHA256为85d596bf11eb18cdb00dc802f2bc15d361773531837518d298b7a8a9ae4eb08c，已下载核对并检查截图：布局/壁纸正确，但runner缺中文字库，中文为方框，因此不能用此截图宣布文字验收完成。修正仅云端浏览器步骤安装fonts-noto-cjk，网站中文字体回退改为微软雅黑/PingFang/Noto；增加CDP实际CJK字形与明暗两主题正文/链接最差背景4.5:1对比度验收，报告保留实测比值。正文链接明确浅色深莓红、深色浅粉。未安装本机依赖，未重试已停止的用户浏览器操作；修正后的云端结果仍待实际运行。


**183c0c3云端诊断**：Docs40986065396/build123837269945构建成功，实际CJK字形及24项浏览器检查全部通过；结束时rm临时profile报ENOTEMPTY，job失败且部署123837503806跳过，不能称此SHA部署成功。诊断来自完整作业日志：Chrome父进程退出后子进程仍可能落盘。仅对自有临时目录的Node rm增加有上限的maxRetries=10/retryDelay=200，不吞掉最终清理失败、不跳过断言；新SHA重跑。本机未创建该目录，不涉及用户文件。


## 2026-10-29 — 紧凑导航、透明度与在线教程收口

- 已完成并上线：四个顶部一级入口、两组收起的分类选择；电脑一行/手机两行，当前页、单开、Escape回焦、外点/焦点移出关闭。中文root UI、折叠本页目录、明确字段获取入口与中文字体回退。
- JPG仍为用户授权的全站固定背景；主面板浅色72%/深色74%不透明，字段82%/85%，降低壁纸遮罩。正文实色、标题/字段加重，浅色链接深莓红、深色浅粉；最差背景实测浅色正文7.7929/链接4.7871，深色正文6.3775/链接5.5597，均大于4.5:1。
- 最终部署源码06d1d60f5a2a01faae68392fc67e5a0160c84fa0，Docs Site40986288329的build123837982590/deploy123838192005均成功；实际CJK字形及24项浏览器断言通过，临时profile清理正常。七页契约40986288382成功；主CI40986288525已completed/success（Rust214通过/0失败/1项真实R2忽略）。
- 独立线上HTTP14路由/52字段/4一级入口与14链接/目录锚点/新CSS通过，JPG1100598字节及SHA256 f245f6f33699e7a5197a95f704805f874049a8931d7dc3ded32f869d82ca7919匹配。最终截图与report归档12946977859的digest 88e623d07e9fe1493fdf76297e2d26adfe232bf4fa46198d33376387743234a6，1864330字节，已下载校验并目视检查。
- 桌面StorageSetupDialog删除简略内置教程，配置教程单击对应在线文档；现有缺基址/opener错误/R2确认保留，实际Gitee点击已测。对应源码7fd7019的七条相关云端工作流均成功；17套本地单元、build、文档16、gate-unit29、Actions46与640用户流程通过。最新改动仅网站/CI，未新打桌面包，现有候选仍9cc88524d034；不能称用户现装程序已有教程入口变更。
- 边界：本地浏览器控制因当前URL无法可靠确认而停止；云端测试仅自有构建loopback与独立Chrome，不操作用户浏览器/账户。不安装本机依赖、不做真实云端写入、G3升级保真或正式发布。MP4仅桌面本机，未公开。

本轮证据目录：C:/Users/yyyy/Documents/Codex/2026-10-24/d-image-hosting-platform/outputs/compact-navigation-2026-10-29。183的Docs因清理失败、CI因下一次推送取消，历史不改写；06只增加Node rm的有界重试，断言不减。


## 2026-10-29 — 项目结构、页框与实用教程

用户要求优化整个项目结构和布局，并明确网页内容简单实用、不文艺。沿用已批准结构设计和技术栈，本轮实现共享页框、共享存储工厂及教程模块化；不变更IPC、数据库/凭据定位、发布策略或正式版本。修改前本地4ee3b19与远端1d3c763分叉均为文档，正常合并63e152e53a76319b635bf8ed803e6494db801986保留全部内容，仅纳入远端新增历史分支审计文件，不执行其中分支清理。

- 桌面PageLayout统一七主页面及旧Workflows页的宽度/留白，PageHeader主题token、标题与操作换行；发布欢迎区和页头改直接说明用途。未改变页面业务状态，未引入fixed包含块。
- 已保存连接的Provider构造抽到services/provider_factory.rs；commands/cli保留薄包装和各自未知Provider错误，保持缺引用→配置解析→typed凭据读取→构造顺序。7项离线Rust测试覆盖七Provider、读取次数、失败顺序/透传和私有S3冲突；只用内存假凭据，不访问用户keyring或真实云端。Rust执行待新SHA云端，不以rustfmt冒充编译。
- 七平台说明拆data/providers，统一导出保持。52字段canonical JSON SHA256前后同为1149d216d039676d099e1877a9bbef5640652c92a2a41ef92ae6137d2b1d6cb7；新增真实TS模块校验加入既有单元入口。
- 网站CSS拆theme/layout/navigation/content/providers/responsive，custom仅有序import；保留JPG整页背景与已验证透明度。首页改简短用途/选择平台/三步上传/使用链接；选择平台默认收起。压缩配置入口面板留白；图片处理说明简化，外观独立页面准确说明PNG/JPG/WebP/MP4限制、暂停及本机保存。现为15教程路由，52字段未删。
- README修正过期dev/feature约定、npm install与必须本机SDK表述，开发线对齐源码1.4.10候选；ARCHITECTURE补真实目录和调用方向。详细规则仍只在AGENTS，未新添框架或依赖。
- 本地桌面build、18套单元、97命令契约、640用户流程、16文档契约、46 Actions pin及Rust格式通过；独立只读审查无实质问题。现有大chunk/无效动态导入警告保留；未重签主题统计历史基线。网站Astro、Rust执行、原生/UI及新增首页浏览器检查待新SHA云端；不使用旧SHA成功代替。
- 当前不重打桌面候选或正式发布，旧9cc安装包不含这些源码变化；网站按既有授权部署。15路由/52字段/截图及新SHA CI结果完成后补录。临时代码均stdin，无本地浏览器控制/新profile，无真实账号操作；outputs仅保留交付证据。


**验收追加的运行环境修正**：1e7d2c77b660bcc25e6ac974d976850b93d09052的CI40989020964/Rust221通过0失败1真实R2忽略（新工厂7项全通过）、Docs40989020969/31浏览器断言与部署、七页契约40989021182成功；线上15路由/52字段/锚点/直接文案和MP4限制复查通过。88原生40988973809、Windows UI40988973758成功，但检查其640云端截图发现浏览器原生调用TypeError提示，因此旧布局PASS不当作“截图无错误”证明。

进一步源码/单测证实runtime旧判定只看__TAURI_INTERNALS__属性是否存在，undefined/null/空对象/非函数也被认原生。修正只要求invoke可调用，保留直接invoke包装与所有原API命令合同；不扩大为全局浏览器调用拒绝政策。5个既有native fixture补成真实可调用桥形状，原正反断言保留。最终同一11项runtime/实际四个存储读取函数用例对git show 1e7旧源码内存执行11项7失败，对新源码11/0；19套单元/build/640通过，独立复审无问题。原截图错误与所有预览原生依赖的关系仍需新SHA截图核对，不预先宣布全部清除；真实WebView/图床结论仍以原生/真实验收边界为准。


**预览后台查询修正**：c9dd996d891b578a1fa7cea33d233cdb0f819e7c的六条云端工作流全部成功，但新UI截图仍有原TypeError。复核发现独立于桥判定的实际来源：Plugins四个query和系统诊断无可用性门控，Assets也订阅同plugins键，浏览器自动请求native-only API后由全局QueryCache通知跨页显示。没有删除toast或更改测具来遮住问题。现将当前6个observer统一enabled:desktopAvailable，插件页明确预览限制并禁用AI保存/规划，诊断browser不请求/不刷新/不显示永久加载；原生true分支维持原请求。独立审查发现的Assets同键遗漏已补。

新增实际TanStack QueryClient/QueryObserver生命周期测试覆盖5类API的6个consumer，native/browser各挂载及invalidate：漏Assets时12项1失败，补后12/0（native实际请求两次，browser0且不loading）。诊断真实渲染用例先17项1失败，修正后17/0；20套单元、build、97命令、640流程通过。只读复审无遗留。云端/干净截图待最终源码实际运行；网站源文件仍与已部署1e7一致。新增回归及其JSON/文本为保留验证证据，比较代码均stdin，不留一次性探针。


**通知叠放测具修正**：2122f25e3eb865b2e77182b5e91b5fa4e31e5aaf的Windows UI40992358645实际pages36/0、layout21/0无跳过、keyboard42/0；confirm失败为toast co-occurrence present=false。原fixture通过后台原生API报错生成toast，本轮已阻止错误自动请求，故测试前提失效，并非放行确认或产品层级回归。修正仅测具：通过实际useToastStore.notifyError发送受控通知，保留present、hitTest、确认框仍开和层级等全部断言，新增通知文案命中。没有删除错误通知或更改产品。

fingerprint_rows --patch只更新verify_dialog_interactions一行，21行其余20不变；新脚本3797行/312141字节/SHA256 8cb0e7eb13ea840bcb698bb06d4f30d58a53b59cae4fca378d3a3adf96a612cc，不重签视觉基线。本地语法及gate-unit29/29通过，结果定向outputs/harness-unit，无默认Temp报告残留；640须提交后按HEAD重新核对，最终云端UI需该源码实际通过。


**全原生读取扫描补漏**：3645最终UI门禁40992999797成功，受控通知已真实出现；但逐张审阅截图仍有1条旧TypeError，不能仅据门禁PASS宣布无错误。全src逐项检查useQuery后定位Settings的listPortableAssetStaging自动读取（另有按批次读取），并发现Gallery和StorageBrowser的原生browseStorage两个有条件入口。新增门控保留原storageId/批次选择条件；没有清通知或更改API合同。

查询回归现在从desktop.ts自动发现直接invoke且无browser fallback的API，递归扫描整个src实际useQuery，共10个observer；真实QueryObserver覆盖原生/浏览器以及图库/暂存无选择两种情况，补前22项4失败，补后22/0。20套单元、build、640流程通过，独立复审查询22/0及云端浏览工具61/0，无其余当前原生observer漏门控。最终截图需新SHA确认；之前12项测试只覆盖枚举的5种API，已明确扩展而不将旧结果当全量覆盖。

报告措辞校正：通知中心hit-test在现有测具里是采集字段，未在confirmVerdict判定命中归属；应称保留hit-test取证，不能称其命中归属断言通过。本轮未伪造或减少原断言，受控文案额外断言已实际云端通过。


## 2026-10-30 — 项目结构与布局最终收尾

事实：最终产品源码 `0c3a340fc50ead34127d6b37526b2db7e7499e14` 已推送main；本次修改前远端读取仍同SHA，工作区无他人修改。CI40994185177/job123863353285 completed/success，日志实际Rust221通过/0失败/1真实R2 E2E忽略，services::provider_factory新增7项逐项ok。原生40994185266/job123863353399成功：两次窗口宽0.7998046875/高0.8、均在工作区；SQLite写入/重启读取通过；NSIS/MSI安装卸载成功，安装器仅runner内部测试、未发布。R2离线40994185289、身份40994185283、七页契约40994185171均成功。

UI40994185267第1次browser job123863353921实际页面36/0、确认19/0、布局21/0无跳过，键盘在App mount超时，checks1/failed1。这是未完成，不能记为42通过；Vite日志仅正常启动，无可据以确定具体加载根因的错误。没有为超时修改产品或放宽等待/断言；同SHA仅重跑失败作业，第2次browser job123972669739与ledger123972672276均成功，实际页面36/0、确认19/0、布局21/0无跳过、键盘42/0。一次重跑成功不能证明超时根因已消除，保留测试启动偶发超时的限制。

首轮UI归档12950223849为9716542字节、SHA256 300dd7a2c4418368e8ca57c1966bdd7d92b6f4a9111e29c349d221ba9cf94f6e；最终12965420156为9717143字节、SHA256 9e0ff846150c9649b112716b95af8509f19fc4f83fe8e53120d3cfb0f77ee89d。均下载后对GitHub digest校验，目视最终云端/设置/插件640、发布1440已无旧TypeError。最终截图与JSON位于本轮outputs/windows-ui-0c3a340-final；原错误截图保留为历史证据，不当作最终结果。通知hit-test仅采集，不称判定命中归属通过。

网站仍使用1e7d2c77b660bcc25e6ac974d976850b93d09052的Docs40989020969部署证据：31浏览器检查、15路由/52字段及JPG字节一致性通过；之后网站文件无差异，没有声称0c3另有网站部署。实用文案和顶部选择、完整字段填写说明并存，原用户JPG整页背景及明暗对比保留。

动作：清理HANDOFF/TASKS过期执行状态和重复历史，只留下当前进度、证据与缺口；CHANGELOG本节及计划改为最终实测结论，历史过程保留本WORKLOG和Git。补交付报告全部提交/文件范围/CI/归档哈希。收尾提交仅这5份Markdown，不推送，所以没有该记录提交的远端Diff/CI；产品测试结论只归属于0c3，网站只归属于1e7。

限制：20套单元及build为本地现有依赖测试，Rust为云端；主题历史11/12行统计漂移未重签，当前数未重测，大chunk和动态导入警告保留。结构后续的设置领域/大组件、发布生命周期与仓储职责仍待后续批次。未新交付用户安装包、正式发版或真实云端写入；原9cc候选不含本轮源码。G3真实升级/图床/凭据/Typora/插件、新上传、实际显示器/DPI/原生MP4和正式更新闭环仍须用户实测；云端干净runner不能替代。没有新建一次性探针脚本或本地浏览器profile，比较/下载代码均stdin；保留outputs交付证据，旧策略拒绝残留以旧报告为准。


## 2026-10-30 — 教程网站质感细化（本地完成，云端待验）

沿用用户批准的顶部导航、整页JPG、透明度和简单实用文案。本轮只改网站：6px轻磨砂、明暗边缘/内高光/阴影、中文字体优先与适度标题字距、移动标题左对齐、字段两列wrapper清零margin、编号和分隔线；主页7个原使用入口变整行可点击，文字/目标保持。没有改桌面、Provider字段/指南正文或依赖。

已有check_docs_navigation保留31条断言，新增实际字段两列dt几何、320/390首页对齐、7个资源目标/触达尺寸、details Space/Enter、资源Tab/focus和reduced-motion。浏览器只在Linux CI自有loopback，不重试先前停止的本机控制。Node语法、7平台52字段canonical hash与16文档契约通过；独立只读复核及新SHA云端构建/截图/部署待完成，不用旧CI代替。本次脚本比较和编辑均stdin，无保存一次性探针。


本轮云端纠正：f0de9d7bf7ce3bf7c3d0e29219e8eb7eb37c5ad3的Docs41069429150/build124109320775已完成构建，但新增Enter检查超时，deploy跳过；report检查31条已通过（包含字段dt同线和Space），并非完整41通过。官方Chromium HTMLSummaryElement/HTMLElement及Puppeteer输入实现表明Enter激活依赖keypress的回车字符；本测具原keydown/up没有text，Space在keyup激活所以通过。现只给Enter keyDown补text/unmodifiedText=回车，不另发char、不改产品或任何断言/等待。待新SHA云端实际证明，不将源码推断记为已通过。

失败归档12984526937已下载核对1221749字节、SHA256 a078cc8b74d1e857ebfb8e440b38d376df9cd747b970e485417ba1b9b596a8c6，保留report和截图到outputs/guide-quality-2026-10-30/cloud-f0de9d7；此批尚未上线，不能称最终网站证据。


0901的Docs41069957244/build124111113328构建成功，Enter关闭/焦点与资源Tab检查已通过；新减少动画断言失败，deploy跳过。源码确认content.css的资源链接规则有.sl-markdown-content限定（0,2,1），responsive.css原覆盖少该限定（0,1,1），后加载仍无法覆盖。补相同限定使reduce下transition:none真正生效；不改变用户正常动效或删断言。浏览器检查补打印真实matchMedia与各duration，便于以后区分媒体模拟与样式。新SHA实际结果待复查。


7b3210d的Docs41070393865/build124112623548实际reduce匹配true且10个目标duration全0，通过；随后390首页左轴断言失败，deploy跳过。读取真实HTML发现.hero > .stack > .copy > h1，内层.copy在手机仍align-items:center；此前只覆盖外层.stack不足。现同一左对齐规则扩到.copy，保留原1px阈值，并打印实际左右坐标。归档12983044409已下载核对3056347字节、SHA256 092d0a75d9aa1f1dbf901a185f5ed66496a00dad5cc87e64af5228b00952bd13；新SHA截图仍待全量通过，不把此失败源码当作已部署。


## 2026-10-30 — 质感精修最终验证与Pages回报纠正

沿用用户批准的顶部选择、整页JPG、原透明度与简单实用文案，增加6px轻磨砂/柔边/内高光、中文字体优先和适度标题字距、字段两列对齐与编号；原7使用入口改为整行链接，手机单列。没有改桌面、依赖、Provider52字段或指南正文。

- 最终产品源码 `ac20ece3f692b76bf9e883d2016d46233f57270c` 已推送。CI41070881002成功，Rust221通过/0失败/1真实R2 E2E忽略；七页契约41070880971成功。Docs41070880980构建和浏览器41/0成功，含原31及实际字段几何/键盘/低运动/320与390检查；两个窄屏h1/正文left均26.59375。
- **发布状态与实际网站分开**：该Docs作业三次创建Pages部署API均500，整体failure，不写PASS。只读Pages配置仍build_type=workflow/status=built；官网组件operational，不能称全站公告故障。独立HTTP已证实新版实际在服务：36个HTML/CSS/JS/JPG与该SHA Pages归档逐字节一致，0不匹配。网页可刷新使用，不把发布状态回报失败解释成旧版仍在。
- 证据：Pages归档12983254792为1487095字节、SHA256 5276a2c2ea9d11acedb6a6215c3c0e6b23bd6d83b8cc3d0e188784fde93086c4；浏览器归档12983204859为3665434字节、SHA256 e140f751e5cee0612b9131065cd8460bd3fe5b60abf551592451a5e2e2ec56d0，均本机下载核对。9截图与report在本轮outputs/cloud-ac20ece，主代理/独立复核手机/字段/资源无可用性阻断。
- 本地Node语法、52字段canonical hash、16文档、640流程与diff通过。磨砂不增加面板不透明度；明暗最差正文7.7929/6.3775、链接4.7871/5.5597均>=4.5。无新增下载字体或依赖，无本机浏览器控制重试/SDK安装，stdin对照无探针脚本。

报告和线上36文件逐字节核对：`C:/Users/yyyy/Documents/Codex/2026-10-24/d-image-hosting-platform/outputs/guide-quality-2026-10-30/交付报告.md`、`published-byte-verification-ac20ece.json`。先前Enter事件测具、低运动优先级、内层copy居中三个问题均修复并被最终41检查覆盖；失败过程仅保留WORKLOG/报告供追溯，不作为待执行指令。

第三次deploy124116145830创建部署仍500，Request ID 9008:A68C2:17AD4F:4D9901:6AE4A8B6；前两次124115145566/124115569754相同500已保留报告。只重试失败作业，没有修改发布源/权限/产品；整体工作流failure。原“线上仍旧版”的暂时判断被独立HTTP推翻：新guide-resources已出现，进一步把该SHA Pages artifact.zip解tar后，对所有36个HTML/CSS/JS/JPG发只读HTTP并比较实际字节，全部一致。以此确认实际服务新版，不据状态推测部署效果，也不据线上字节一致回写GitHub工作流成功。

收尾只改5份Markdown为当前事实，历史失败保留本WORKLOG和Git；源码/网站产物不变，不再为了追求绿色发布状态修改产品或重复发布。没有真实云端写入、新候选、正式版本或桌面变更；原G3/图床/用户更新验收仍不由本轮网站结果替代。收尾记录仅本地提交，完整路径/SHA/检查在outputs报告。


## 2026-10-30 — DeepSeek网站壁纸与本机换壁纸展示

用户明确网站改用C:/Users/yyyy/Downloads/【哲风壁纸】AI拟人-DeepSeek娘.jpg；允许该JPG公开作为整页背景。两段新MP4仅供桌面本机导入，不提交/上传/打包。网站只原样替换website/src/assets/art/user-wallpaper.jpg，2560×1440、574196字节、SHA256 c2069e77410a7ca8047e3875adbb0a404495d13f3b8a7083f6f22141adab58e1；源/目标逐字节相同。CSS、透明度、布局和文案保持。独立核对文档16/0、平台7/字段52及diff通过；新SHA云端和实际线上待验。

桌面请求仍在进行：Computer Use主工具初始化两次均“failed to write kernel assets: 系统找不到指定的路径。 (os error 3)”，重置后仍失败；备用CUA入口同错。尚未取得可操作窗口，不能称完成图片/MP4实际导入播放。先准备本机当前前端预览，不要求安装SDK/软件；不尝试绕过先前浏览器控制停止条件。素材未改原件。


## 2026-10-30 — DeepSeek壁纸收尾与桌面实际缺口


网站壁纸已按用户明确要求换为DeepSeek娘JPG（网站可公开），原样2560×1440/574196字节，SHA256 c2069e77410a7ca8047e3875adbb0a404495d13f3b8a7083f6f22141adab58e1。布局、透明度和文案不变。最终产品源3292fedee22e4a28945c82273a8f931e9f816535已推送；CI41073871719、Docs41073871728、七页41073871866全部completed/success。Docs build124124739937的41浏览器检查通过，deploy124125248016的15路由通过；主代理目视明暗首页为新壁纸。独立HTTP首页/Gitee引用同一新JPG，实际574196字节及SHA与用户源相同。

浏览器归档12985893014已本机下载核对2901931字节、SHA256 722e6498a43bb5beff7aab22199cda0cf50d935401893d23ad2f04b5bf1247c3。截图/report和线上核对位于C:/Users/yyyy/Documents/Codex/2026-10-24/d-image-hosting-platform/outputs/deepseek-wallpaper-2026-10-30，逐提交文件/CI见其中交付报告。本地docs16/0、7平台52字段/0/canonical内容不变、主题19/0、视频14/0及diff通过；原主题/视频测试只验证边界、配置和事件顺序，不冒充真实媒体解码。

桌面展示完成到前端预览启动：现有npm.cmd dev运行 http://127.0.0.1:1420/ ，HTTP200及Vite/app入口已核对，服务保留供用户使用。不是安装版/原生WebView；浏览器外观和媒体仅存在该浏览器本机，不与安装版同步。入口为左下“皮肤”→“导入图片/MP4”。主Computer Use两次初始化（含reset）与备用CUA均failed to write kernel assets: 系统找不到指定的路径。(os error3)，未取得可操作窗口；实际点击导入、播放/暂停/刷新保存及原生WebView仍没跑完，具体缺口由工具故障造成，不能称功能失败或实操通过。ui.ps1另因未签名被系统策略拒绝，直接使用已安装npm.cmd的既有dev任务启动，没有更改系统安全/执行策略或安装工具。

两段MP4仅用户本机，未上传/提交/打包：人物特写8260135字节、5秒、2560×1440/24fps；五条悟26732140字节、4秒、3830×1900/60fps。Windows Shell只读元数据均满足64MiB/600秒/16777216像素限制，不能替代真实播放。比较/编辑/下载和键码检查均stdin，无一次性探针脚本；新JPG公开范围不扩到视频。

收尾只改4份Markdown清理待验状态，保留前序失败事实与真实G3缺口；本地记录提交不推送。没有改桌面代码、真实数据、凭据或图床；没有新候选/正式发布。本机预览与失败GUI操作的范围在报告中明确分开。


## 2026-10-30 — 壁纸融入桌面工作区（实现完成，云端待验）

用户两张本机截图指出发布顶部裁切、设置页巨大灰白底遮壁纸，明确要求壁纸作为界面底层材质、去大边框并优化布局。源码证实app-page-backdrop固定覆盖工作区，默认88%底色与88%卡片叠加，透图约1.44%；PageLayout原居中宽度与大背板错配；切页不复位main滚动。截图顶部具体滚动状态未知，需新场景验证，不将推断当已复现。

本轮移除固定大背板，页头/表单仅局部阅读底色，去PageLayout重复padding和普通页面section外框；不在fixed弹窗祖先加filter/transform。发布删除重复欢迎介绍和badge，上传外层透明、局部文本衬底，来源/输出/最近列表和IPC保持。main按page在useLayoutEffect复位scrollTop，不抢焦点。未改个人壁纸/视频存储和透明度设置值、网站JPG/教程或数据。

本地build、20套unit、97接口契约及diff通过，保留原大chunk/无效动态导入警告；独立只读复核进行中。ux_keyboard_smoke保留原42项，新增4视口真实设置滚动→发布复位、页头几何和无覆盖80%工作区的高alpha大背板，共预期64项（含真实JPG导入2项）；实际云端结果/截图待新SHA，不手动置顶目标页制造通过、不重签旧主题基线。1420预览热更新仍运行，本机CUA故障不重试，视频不上传。没有新用户候选或正式发布。


提交前独立审查修正两项：去框选择器补排除fixed遮罩及全部后代，防无role的存储配置/浏览/多云组弹窗丢失边框与阴影；新640测试先只滚动侧栏导航，再断言main偏移未变后真实点击，避免把可滚动侧栏误报为不可达。不改主目标页滚动来迎合检查。另给云端裸章节标题/刷新及插件预览说明增加局部阅读底色，避免移除全局背板后文字直接压深色壁纸。复查无新增阻断，本地最终build与docs16、流程640通过。新增云端截图将从仓库已公开JPG经真实input导入，不注入CSS/存储冒充壁纸流程，不上传私有MP4。


## 2026-10-30 — 用户确认通透磨砂，接入实际桌面

基于本地a6abf82f99da4d9fb311f81b3c60016fdf2295f5，修改前远端main重新读取为3292fedee22e4a28945c82273a8f931e9f816535。此前工作区布局改动尚未提交，本次一并收口，保持main-only。用户先看独立1432预览，指出重复铺图与过厚底色；移除两幅重复小样并减淡材质后确认效果。外部原型及逐轮截图在outputs/wallpaper-preview，不作为正式应用功能或原生验收。

正式实现复用单一应用图片/视频底层，局部backdrop-filter和8%至2%的轻薄深色渐变；不在布局祖先加滤镜。新增withFrostedGlass仅设深夜/glass18/blur10并保留其他字段，玻璃原义不变、下限从45扩至10，UI透明度最高90%。主题测试原19条保持，新增测试先红24/4再绿24/0。独立审查提示浅主题风险，本机实际复现18%底色与深色文字无法辨认；主题按钮仅在切浅色且glass<45时恢复默认88，旧区间和深夜保留，新增回调红27/1→绿27/0。未改load行为或迁移用户数据。

CUA已恢复，受支持的新标签页实际运行1420：选择预设、经文件选择器导入公开授权的JPG，样式读数18%/10px，个人JPG保留；Gitee未填凭据的配置弹窗遮罩x0/y0/1280x720，面板rgb(16,24,40)不透明。实际截图发现首次存储提示仍沿用不适合深色的旧indigo前景/填色，局部改为共享语义色与深底按钮。此前旧句柄browser.user不可用、服务初次连接拒绝和其错误页被URL策略阻止均如实记录；重启既有Vite并用正常新页面成功，没有绕过错误页策略或安装工具。

最终npm run build、完整20套unit、主题27/0、视频14/0（模拟边界）、97契约、16文档、640流程、node --check及diff通过，构建既有大chunk和动态导入警告保留。独立源码/截图复审未发现遗留P1/P2。Windows UI在原42项基础保留真实JPG导入、四视口滚动/几何检查并增加真实预设/End/Home/浅主题回退和局部材质/祖先检查，预期77项；此处尚未取得云端同SHA结果。证据/日志在outputs/desktop-glass-2026-10-30，等待提交后按授权推送验证。

没有新用户安装包、正式tag/Release、依赖/SDK安装、真实云端写入或个人MP4上传。原生WebView和MP4真实播放/保存、用户G3升级保真仍缺。此前日志“CUA故障不重试”是旧轮次事实，不再作为本轮已恢复工具的执行约束；旧失败不会被改成成功。


### e141cd1同源码云端闭环

产品提交e141cd1b953c15eeb2a82fc25c03c4410e616f5d与前序a6abf82记录一同推送main，未改分支或正式tag。该SHA的六条工作流全部completed/success：Windows UI41161777013/browser124420677487，CI41161776970/desktop-check124420677841，原生41161776967/native124420677616，R2离线41161776939、身份41161776943、七页41161776983。UI一手作业日志及JSON确认页面36/0、确认19/0、布局21/0且skipped0、键盘/材质77/0；本批没有失败后重跑。

CI Rust汇总221通过/0失败/1项real_r2_private_object_e2e按真实凭据和显式写入条件忽略，未称真实R2验收。原生两次窗口宽0.7998046875/高0.8且在工作区内、SQLite写入后重启读取通过；NSIS与MSI在临时runner安装卸载成功。该流程的安装器仅临时测试，未向用户下载交付，也没有发布Release。

浏览器工件13028065439，29897262字节，实算SHA256 fb9da10225317f7d04a0174d276a0c5a5b5fb727491cd2b28180d90a0bc53a19与GitHub digest一致；安全解包JSON及指定PNG到outputs/desktop-glass-2026-10-30/windows-ui-e141cd1，已目视1440/640截图确认为真实导入的单张DeepSeek背景、局部模糊、标题完整，640下正文可滚动。外部ci-results.json、artifact-proof.json与交付报告保留完整SHA/run/job/工件映射和16文件改动范围；本地真实操作截图local-publish/local-settings.jpg单独标记为浏览器层证据。

此后只修改HANDOFF、TASKS、WORKLOG、CHANGELOG和实施计划五份Markdown进行本地提交，不再推送触发重复CI；对应记录SHA待提交后补入外部报告。新用户默认与旧外观保存值原义保留；本机1420仍运行，用户可在皮肤选择通透磨砂。原生个人JPG/MP4完整播放与保存、用户实际DPI、G3真实旧数据和图床/编辑器/插件/更新闭环仍未做，本批不隐藏这些缺口。

## 2026-11-01 — 桌面分类布局与缩放（本地完成）

用户确认静态演示后要求直接修改项目。基于6d717552ddb2278afeb5491365c54933f9fcfc7e，改前远端main实读e141cd1b953c15eeb2a82fc25c03c4410e616f5d，工作区干净，main-only。实施计划见docs/superpowers/plans/2026-11-01-desktop-functional-layout.md。

文字侧栏改为上传/上传记录/云端配置/云端文件/插件/任务/设置；<=700px用文字选择器及上传/外观/帮助。设置六分类可搜索，云端三分类、插件四分类；分类吸顶且hidden保留挂载。迁移重连与云端对话框在分类外。上传来源前置，网格、拖拽区和AI表单响应式；壁纸、主题参数、真实接口和业务行为保持原实现，未复制静态示例数据。

本地build成功（既有chunk和动态导入警告保留）；20套unit通过，97命令契约一致，gate-unit29/0。受支持CUA实操42组页面尺寸+39组分类尺寸无横向溢出/控件裁切；覆盖640x480、701x600临界点至1920x1080。模板草稿切分类保留，更新关键词直达，Token确认弹窗1280x800内完整且取消未执行，实际滚动19.5后切上传复位0。独立审查发现AI双列和UI测具可能点击隐藏侧栏的P1，均已修复复审；测具现在操作可见select、核对h1、拒绝零尺寸，未弱化滚动断言。

证据在C:/Users/yyyy/Documents/Codex/2026-10-24/d-image-hosting-platform/outputs/production-layout-2026-11-01。stdin改动工具没有保留探针脚本；gate-unit自动报告已移至证据目录并清除其临时空目录。计划本地提交，完整SHA/文件报告以同目录交付报告为准。

本批未推送、无该源码云端CI或新安装包；两份Windows浏览器测具仅语法/静态复审，其CDP阶段未在本地运行。默认contrast仍只覆盖可见初始分类，本轮39组几何不能替代全分类对比度。原生WebView、用户DPI、真实图床及G3仍缺；不安装SDK，不上传私有MP4，不操作真实库/云端，不创建正式tag。

## 2026-11-01 — 打包与重新部署：发布前同步

用户明确要求打包并重新部署。已将2af92d262f19e63eac452b9f44c4bd66e9bfb131推送main，并手动派发Docs。首次CI41285727463在User-flow失败，与本机检查一致：旧测试只接受更新角标旧onClick文本；新布局前轮遗漏的测具指纹表及教程菜单名称也未同步。此前局部build/unit通过不能当发布静态门通过，现补记缺口。

本次将教程中明确UI导航文字同步到上传/上传记录/云端文件/云端配置，并补Typora快捷集成分类；不改变七平台字段、权限或公开URL指导。User-flow角标断言改为同时要求设置about分类与打开settings实际接线。依据docs/HANDOFF_TEST_SUBMISSION.md重登记两份已明确修改测具的行数/字节/SHA：fingerprint_rows只改CHANGELOG两行数值，保留其他19行和全部历史测量说明，未重签verify_shape/主题测量基线。提交后必须重跑HEAD blob和工作副本检查。

沿用1.4.10无tag候选流程；正式tag不可变及G3保真缺口不变。工作流成功、安装器下载、校验及部署结果以outputs/rebuild-2026-11-01最终报告为准，派发不当作完成。未安装SDK或向真实云端写入。

### 云端小窗命中区与焦点修正

2af92d2的UI run41285727462/job124786512540一手日志：pages36/0、confirm19/0、keyboard77/0；layout21项中14失败，全部指向640x480头部select只有42px且focus样式无变化。不是上传/云端业务失败。将select最小高度改44px，并为移动导航button/select定义2px强调色焦点轮廓；不改测具阈值或断言。ff3c581的教程和640条user-flow已本地通过；最终候选需新源码同SHA的CI与UI成功，未用旧77/0代替。

### 焦点差分测量顺序修正

db7e0f6的UI run41286063639/job124787490444中，44px触控命中检查已通过；layout剩7个FOCUS-RING告警的resting值已经是solid 2px强调色。逐行核对测具发现markFocusables在blur之前，移动导航留下的焦点被错误当作未聚焦基线。交换原有两行顺序，先blur再采resting；不改focusNow比较逻辑、12次真实Tab或无轮廓/祖先轮廓正反控制。此修正需要新源码同SHA复跑UI，不将旧读数作通过。

## 2026-11-01 — 候选打包与教程重新部署已完成

桌面产品源码a2647214d9da227eb10bbf9a75c9325ef1b00700已推送main。同SHA CI41286273336成功（Rust221/0/1真实R2忽略）、UI41286273345成功（pages36/confirm19/layout21无跳过/keyboard77全部通过）、七页41286273350成功。无tag候选Release Bundle41286594283/job124789040215成功，NSIS与MSI各自安装卸载通过；publish-release按手动候选流程跳过，没有发布正式自动更新。

教程ff3c581d8d306bd81a9f9baee6a21052178a38be的Docs41285877933/build124786958222/deploy124787112242成功，41项浏览器检查及全部路由通过；线上首页/Gitee另行HTTP200并含新菜单名称。后两笔只改桌面CSS/测具，网站内容未再变动。

实际下载至D:/image-hosting-builds/1.4.10-candidate-a2647214d9da，推荐assets/image-hosting-platform-v1.4.10-windows-x64-setup.exe。主ZIP59912026字节/SHA256 cb6fa64e57923bc425e5d75df7a143739402547e2163a94710ac653331cd56be与artifact13076052032 digest一致；exe16423207字节/SHA256 6bca8559c2be57ea3a813b1e9140d55d440ae259c7eb8e3b1f1a4fe4d342c56a。MSI、源码ZIP及锁归档也核验通过；源码4个文本CRLF规范化后匹配Git blob，3份锁一致。

交付报告、测试说明、candidate-verification.json及pipeline-evidence.json均在该目录；完整云端证据在工作会话outputs/rebuild-2026-11-01，云端UI归档digest已比对，640/1440实图已目视。首次CI/两轮UI失败及针对性修正见WORKLOG前文，没有改阈值/跳门/重签形状或主题基线。仅保留安装包/证据，无临时探针代码或.download残留。

本条为本机文档闭环，不改变已构建a264721源码；本次不再推送记录提交以触发重复CI。真实用户升级G3、凭据/图床、原生个人视频、用户DPI仍缺；安装器未在本机自动执行，未安装SDK/依赖或上传个人MP4。

## 2026-11-13 — SignPath eligibility inventory update

Source reviewed: `f2f84bc8011c72f5065be669b3ef90ae1c6b3e22` on `main`. Exact Cargo.lock package versions were queried through crates.io version metadata: 650 registry package entries across 582 crate names, every locked version had a license declaration; 13 workspace crates inherit the workspace MIT declaration. The expressions and per-entry counts are recorded in `docs/CODE_SIGNING_LICENSE_INVENTORY.md`.

The new material finding is `tiny-keccak 2.0.2` (`CC0-1.0`) reachable through OpenDAL's `services-oss`, which is explicitly enabled in `crates/storage-opendal/Cargo.toml`. The website lockfile separately contains two `mdn-data` CC0 declarations. `webpki-root-certs 1.0.9` declares `CDLA-Permissive-2.0`; `dunce 1.0.5` offers `CC0-1.0 OR MIT-0 OR Apache-2.0`. These metadata and dependency paths are not a source-text/legal review or proof of installer contents. Under the current SignPath terms, project-wide eligibility is not yet established. Application draft questions were updated; no application or third-party message was submitted.

Re-reviewed `.github/workflows/release.yml` signing order: sign app EXE, bundle signed executable into NSIS/MSI, submit installer signing requests, verify SignPath signer, then stage checksums and Ed25519 update manifest. The SignPath path remains unexecuted; MSI nested-file artifact configuration still needs a real build sample and review. Public README/home/download pages link the policy; public v1.4.16 Release body lacks a direct link, while future releases from the workflow include links.

Local documentation checks: `git diff --check` passed; `python scripts/check_docs_site.py` passed all 16 checks. No Rust build or tests were run. Current working changes are documentation/task/worklog only; after commit and push, CI status must be checked against the new exact SHA. User said they will provide the application contact and account/MFA/role confirmations; no details or secrets were received or stored.

### License scope refinement

Follow-up source inspection used the exact crates.io archives (Cargo.toml.orig) for `dlv-list 0.5.2`, `ordered-multimap 0.7.3`, and `rustls-platform-verifier 0.7.1`. `tiny-keccak` remains on the enabled OSS service's build-time proc-macro dependency path, but lockfile reachability alone does not prove it is linked into the shipped EXE; SignPath must clarify whether such build-only source dependencies are included in its all-components criterion. The exact rustls-platform-verifier manifest scopes `webpki-root-certs` to `wasm32` and dev-dependencies; its Windows flow uses Windows platform APIs, so do not label this package a Windows runtime component without stronger contrary evidence. `dunce` offers MIT-0 or Apache-2.0 alternatives alongside CC0. The inventory and application questions were corrected to state these distinctions; the package/SBOM contents of the actual installer remain unverified.

The already-published v1.4.16 Release page was opened in the IAB, but it presents a GitHub “Sign in” link and exposes no edit controls. CUA attempts to bind through the tab id timed out; binding the same existing URL then succeeded and confirmed the signed-out state. Per Computer Use restrictions, do not automate authentication dialogs. User has approved the specific public release-note change; completion still requires the user to sign in or provide an authenticated GitHub editing path, then add the direct policy link and verify the saved text.


## 2026-11-13 — SignPath dependency evidence tightened

Revalidated the license inventory against dependency-bearing revision `eabeb32cfb3bad3a7714e7901f4d2dec1e4d368a`; Cargo/npm manifests and lockfiles had not changed since `f2f84bc8011c72f5065be669b3ef90ae1c6b3e22`. Downloaded exact published crate archives for `reqsign-aliyun-oss 3.2.0`, `reqsign-aws-core 3.2.0`, `rust-ini 0.21.3`, `ordered-multimap 0.7.3`, and `dlv-list 0.5.2`. This confirmed that `dlv-list 0.5.2` declares `const-random` non-optional, so `tiny-keccak 2.0.2` is in the source/build dependency chain, rather than merely present in Cargo.lock via an optional feature. Its edge is a compile-time proc-macro dependency; no claim that it is linked into the shipped EXE. The website CC0 data paths were resolved as `astro -> svgo -> css-tree -> mdn-data@2.27.1` and `astro -> svgo -> csso -> css-tree -> mdn-data@2.0.28`. CI for `b7347f5` and docs-only `eabeb32` passed. No dependency was removed or product capability narrowed; eligibility scope still needs SignPath's decision or a compatible remediation.


### CC0 remediation compatibility check

Queried crates.io current package metadata and exact published manifests. `ordered-multimap` 0.7.3 remains the latest release and constrains `dlv-list` to 0.5; `dlv-list` 0.5.2 has unconditional `const-random`, while 0.6.0 moves it behind an optional feature. There is no compatible lockfile-only upgrade that removes `tiny-keccak` from the existing S3/OSS signer dependency chain. The audit now records a path that preserves providers: wait for/seek an upstream `ordered-multimap` release on `dlv-list` 0.6, or obtain SignPath's scope decision. No upstream issue was filed and no dependency/provider behavior changed.


### SignPath binary-patching audit

Release workflow review found that the signed-path command `tauri bundle --bundles nsis,msi` used Tauri's default bundle-type patching after SignPath had signed the app EXE. Official Tauri documentation states this rewrites the main executable and invalidates its existing code signature. The locked CLI is `@tauri-apps/cli 2.11.4`, and `--no-binary-patching` is available since Tauri CLI 2.10.0. The signed path now passes that flag; Mirror Cloud's custom updater targets the NSIS setup asset and does not rely on Tauri's per-bundle-type marker. Installer smoke coverage now checks the installed app EXE signer after both NSIS and MSI installations when SignPath is enabled, and the user-flow contract pins these invariants. This is a code-path correction, not yet a real SignPath run; the latest CI must pass and the SignPath project configuration must still be exercised.


### 插件化 P2：integrations-os 迁移（2026-11-23）

将 9 条系统集成命令（全局快捷键、Windows 右键菜单、Local API 状态/令牌、Typora 集成）迁入内置插件 `crates/plugins/integrations-os`。插件侧定义 `PluginId=integrations-os`、manifest（权限 `FsPaths`、贡献 `tray.integrations`）、注入式 `IntegrationsHost` trait（9 方法）、四个 camelCase 视图与 4 个纯函数，6 个单测覆盖命令预览与字段。内核 `commands/integrations.rs` 改为薄包装，统一经 `kernel.invoke("integrations-os", "integrations.<method>", payload)` 委托，`AppIntegrationsHost`（`AppHandle`+`AppState`）实现宿主 trait；因插件需要 `AppState`，注册在 `app.manage(state)` 之后，用 `tauri::async_runtime::block_on` 写 kernel。Local HTTP API、托盘、快捷键事件与 `get_system_diagnostics` 留在内核。本机 gnu 工具链 `cargo check --workspace --tests` exit 0、`cargo test -p plugin-integrations-os` 6 项通过；静态门（validate / contracts / plugin_contracts / kernel_deps / user_flow 等）全绿，`check_user_flow.py` 中随源码迁入插件的字面量断言改指向插件 crate，未放宽检查。

### 插件化 P2：image-transform 迁移（2026-11-23）

将数据面图片处理能力从独立 crate `crates/image-processing` 整体迁入内置插件 `crates/plugins/image-transform`（`plugin-image-transform`）。`process_image`/`encode_rgba_png` 与 `ImageProcessingError`/`OutputImageFormat`/`ImageTransformSpec`/`ProcessedImage` 原样随迁；插件清单与内核装配表 `crates/kernel/src/builtin.rs` 的 `image-transform` 条目同值（权限 `Capability::ReadAsset`、贡献 `ImageOp`/`image.resize`/"缩放"）。插件暴露 `image.transform`（payload `data`/`mimeType`/`extension`/`spec`，返回 `data`/`mimeType`/`extension`/`width`/`height`/`transformed`）与 `image.encode_png`（`rgba`/`width`/`height`）。内核消费方改为直接依赖插件 crate：`crates/workflow-engine/src/lib.rs` 的 `process_image` 导入，以及 `apps/desktop/src-tauri/src/commands.rs:1648`、`apps/desktop/src-tauri/src/commands/integrations.rs:506` 的 `encode_rgba_png`；`lib.rs` setup 注册 `ImageTransformPlugin::new()` override。契约修正：`ImageTransformSpec` 补 `#[serde(rename_all = "camelCase")]`（此前 JSON 的 `maxWidth`/`maxHeight` 被 serde 静默忽略、缩放不生效），`transform` 改显式构造 camelCase JSON 返回。原 `crates/image-processing` 经 `git rm -r` 删除。本机 gnu 工具链 `cargo check --workspace --tests` exit 0、`cargo test -p plugin-image-transform` 5 项通过；静态门全绿、`check_user_flow.py` 642/642。

### 插件化 P2：publish-strategy 的 repair_asset 迁移（2026-12-05）

P2 最后一块未迁移逻辑落地。插件侧新增 `TaskEventSink` trait（与 `crates/cloud-browser/src/lib.rs` 同签名），`PublishStrategyPlugin` 扩展为注入 `AssetRepository`/`TaskEngine`/`CredentialStore`/`Arc<ProviderRegistry>`/`Arc<dyn TaskEventSink>`（`new()` 七参），并提供 `repair_asset`（返回 `{ "taskId": ... }`，校验与建任务同步、后台修复经 `tokio::spawn` 派生）与 `run_repair_task`：从在线且哈希匹配的副本下载字节再重传至每个失败/降级副本，逐副本记录 `Online`/`Failed` 并附 `StorageErrorKind`，无健康副本时以「没有可下载且哈希校验通过的健康副本」中止，避免把错误内容扩散。内核 `repair_asset` 改薄包装委托 `publishStrategy.repair_asset`，删除内核 `run_repair_task`；桌面端 override 注入七参，`AppTaskEventSink` 同时实现两个插件的 `TaskEventSink`。`check_user_flow.py` 中两条断言（哈希校验、失败分类）检查源改指向插件 crate，未放宽检查；脚本指纹行同步更新。本机 `cargo check --workspace --tests` exit 0、`cargo test -p plugin-publish-strategy` 2 项通过；静态门全绿、`check_user_flow.py` 642/642。

### 插件化 P3：plugin_state / plugin_capabilities 与版本 2.0.0（2026-12-05）

按用户授权实施 P3 数据模型与产品版本升级；实施前已用 `scripts/backup_db.ps1` 备份 `publisher.sqlite3`（`.ai/backups/publisher-20261205-163757.sqlite3`，`.dump` 逻辑哈希与源一致、18 表逐表行数一致）。新增迁移 `0022_plugin_state.sql`（`plugin_state`，`(plugin_id,key)` 复合主键，承载 v2 manifest 快照与插件自有小状态）与 `0023_plugin_capabilities.sql`（`plugin_capabilities`，`(plugin_id,capability,name)` 复合主键，`granted` 默认 0 以保证升级不静默扩权），均附 down 迁移；**不改** `plugins`、`plugin_execution_logs` 及任何业务表。`validate.py` 在内存库按序重放 23 个迁移后 `integrity_check=ok`、`foreign_key_check` 无违规，独立复核两表列/主键/默认值与 `docs/PLUGIN_FIRST_ARCHITECTURE.md:282-297` 完全一致。产品版本五处声明（`Cargo.toml`、`apps/desktop/package.json`、`package-lock.json` 顶层与 root package、`tauri.conf.json`）同步至 2.0.0，并用 `cargo update --workspace --offline` 重生成 `Cargo.lock` 的 29 个成员版本；插件 manifest 契约版本 `2.0.0-dev.1` 属另一命名空间，按设计不动。`check_release_version.py` 29/29、`validate.py` version alignment 2.0.0，六道静态门全绿。

同期修复 `scripts/backup_db.ps1` 既有缺陷：存在 `sqlite3` 时走 `.backup`（逻辑级一致性重写、会改页布局），却用字节哈希断言源副本相等，必然失败；改为按备份方式分流校验——`.backup` 用 `.dump` 逻辑哈希比对加副本 `integrity_check`，文件复制保留原字节哈希，边车记录所用指纹。

已知但独立于本轮改动：远端 `native` 作业在第 10 步 `Verify native window restart and SQLite persistence`（`.github/scripts/native_tauri_acceptance.ps1`）失败；该失败在本次迁移之前的提交 `8cfa1ee` 上已同样为 failure，非本轮引入。

### 尝试修复 native 第 10 步：两次假设均被证伪（2026-12-08）

证据链（O）：`cca1605` 与 `6655d39` 的 `native` 分步时间均为 step8（Tauri 打包）✅、step9（窗口启动）✅ 1 秒、step10 ❌ 7 秒、step11 artifact 上传 ✅；`5318ed1` 中 step10 变为 9 秒仍 ❌。

- 假设一（`6655d39`）：第 9 步启动同一 exe 已创建 `%APPDATA%\dev.multicloud.publisher`，脚本第 13 行遇目录存在即 `throw`，致断言从未执行。改为先删目录再断言，保留兜底 throw。**结果：step10 仍 7 秒失败，假设证伪。**
- 假设二（`5318ed1`）：应用启用 `tauri-plugin-single-instance`（`src-tauri/Cargo.toml:62` 锁 `=2.3.7`，`lib.rs:68`），`Stop-Process -Force` 后实例锁未即时释放，第二实例被判定重复而立即退出。`Stop-Native` 改为等进程消失（≤10 s）再加 1.5 s 稳定期。**结果：step10 耗时变为 9 秒（+2 s 证明等待逻辑确实执行）但仍失败，假设证伪。**

阻塞点：Actions 日志接口与 artifact 下载均返回 403（需仓库管理员权限），`NATIVE_TAURI_FAILURE:` 原文无法直读；annotation 仅有 `Process completed with exit code 1.`。脚本内 `Report` 仅 8 处调用，日志仅 903 B，真因必在其中一行，**需有仓库读权限者下载 `mirror-cloud-main-native-sqlite-evidence` 后读取 `native-results.txt`**。在两处改动均无害（重置使断言语义正确、等待消除竞态）的前提下停止继续盲改，避免无证据的第三次修改。

### 把 native 失败原因变成可读证据（2026-12-08）

前两次修改失败的根本障碍是**失败原因不可观测**：脚本只在 `catch` 里把 `NATIVE_TAURI_FAILURE` 写进上传的 artifact，而 check run 上仅有 `Process completed with exit code 1.`，读真因需仓库读权限下载 artifact。改为用 GitHub workflow command `::error` 输出失败原因，使其成为公开可读的 check-run annotation；同时 `Start-Native` 的「进程就绪前退出」抛错补充轮次、进程退出码、退出时 DB 是否存在与 exe 名，用于区分「单实例拒绝退出」与「启动期崩溃」。判定逻辑未改，只增加可观测性；`PARSE_OK`，退出码提取经 `cmd /c exit 42` 实测得 `exitCode=42`。

### 用 annotation 拿到真实失败原因（2026-12-08）

可观测性改动生效后，`20dc860` 的 `native` 检查从 1 条 annotation 变为 2 条，新增一条公开可读的失败原因：

`NATIVE_TAURI_FAILURE: FIRST native process exited before readiness after 6 polls (exitCode=101, dbPresent=True, exe=image-hosting-platform-desktop.exe) (pids=5908)`

据此修正此前两个假设的偏差：失败发生在**第一次**启动（`FIRST`）而非第二实例，故单实例竞态不是主因；`exitCode=101` 是 Rust panic 的退出码；`dbPresent=True` 说明数据库已建，失败在更靠后的 setup 阶段；6 polls≈3 秒。

失败文本仍缺失的原因：release 构建下 `main.rs` 首行 `#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]` 使进程无控制台，panic 信息无处输出，只能看到退出码。`lib.rs` 的 `install_panic_log()` 因此在 `run()` 起始注册 panic hook，把 `PANIC` 与 `PANIC_LOCATION` 写入 `%TEMP%\mirror-cloud-native-acceptance\startup-panic.txt`（验收脚本本就收集该目录），并保留原 hook 以便 debug 仍输出 stderr，写盘失败不影响启动；脚本 catch 中若存在该文件则以 `::error` 输出 `NATIVE_STARTUP_PANIC`。本机 `cargo check -p image-hosting-platform-desktop` exit 0。

待验证的可疑点（未据此改动）：`lib.rs` 中 `commands::integrations::load_or_create_local_api_token(&credentials)` 经 Windows 凭据库读写，在一次性 runner 上且数据目录刚被清空时最易失败，失败会经 `?` 中断 setup 并最终以 `.run(...).expect(...)` panic（101）。待下一次 CI 的 panic 原文与位置确认。

### P3 UI 面改造评估（未开工，待决策）

「`AppShell` 导航由 registry 生成」的真实成本已测量：`PageKey` 是编译期字符串联合类型（`apps/desktop/src/types.ts:1`），被 5 个文件引用共 8 处——`useAppStore.ts:3,8,15`（store 的 `page`/`setPage`）、`AppShell.tsx:12,18,91`（导航项数组与移动端下拉）、`HelpCenterDialog.tsx:2,27,31`（`onNavigate` 与 `go`）、`UploadDialog.tsx:31,378`（`leaveDialog`）。导航项当前硬编码于 `AppShell.tsx:18-26` 共 7 项。要改为运行期 registry 驱动，需把 `PageKey` 放宽（`string` 或由 registry 派生），会削弱 `setPage`/`onNavigate` 的编译期约束，且前端目前没有获取插件页面清单的 IPC（`check_contracts.py` 口径为 100 条命令、99 条前端 invoke，无 nav 相关接口）。属于跨前后端结构性改造，工作量显著大于本轮其余改动之和，需先确认是否接受类型收紧的代价。

### native 第 10 步：交接现状（2026-12-08）

已确证的事实（O，均来自公开 check-run 数据）：

- 失败步骤固定为第 10 步 `Verify native window restart and SQLite persistence`；第 8 步 Tauri 打包与第 9 步窗口启动每次都通过。
- 公开 annotation 原文：`NATIVE_TAURI_FAILURE: FIRST native process exited before readiness after N polls (exitCode=101, dbPresent=True, exe=image-hosting-platform-desktop.exe)`。N 在 6~9 之间浮动，即启动后约 3~4.5 秒崩溃。
- `exitCode=101` 是 Rust panic 的标准退出码；`FIRST` 表示失败在第一次启动，与单实例竞态无关（该假设已证伪）；`dbPresent=True` 信息量有限——`connect_path` 本身就会创建库文件，它只能证明流程过了 `lib.rs` 的 `connect_path`。

已做但**尚未被 CI 证实**的两处改动：

1. `install_panic_log`（`lib.rs`）：release 构建因 `windows_subsystem = "windows"` 无控制台，panic 文本会丢失；该函数遍历 `RUNNER_TEMP`/`TEMP`/`TMP` 写出 `startup-panic.txt`，脚本侧在三处候选路径查找并以 `::error` 输出 `NATIVE_STARTUP_PANIC`。**第一版只写 `TEMP` 而脚本只读 `RUNNER_TEMP`，两者在 Actions 上不同（`RUNNER_TEMP=D:\a\_temp`，子进程 `TEMP` 为用户配置目录），导致文件未被找到、annotation 里没有 panic 段；该错配已修正。**
2. `load_or_create_local_api_token`（`commands/integrations.rs`）：曾推测凭据库写入失败是根因——**该推测错误**。改动本身（写失败时 `warn` 并降级为会话内令牌而非中断 setup）仍是合理的健壮性改进，予以保留，但它不是 native 第 10 步的解。

### native 第 10 步根因确证与修复（2026-12-08）

多根 panic 路径修正（`2273145`）生效后，`native` annotation 给出确凿位置（O，逐字）：

`PANIC: panicked at crates\plugins\reconcile\src\lib.rs:113:9: there is no reactor running, must be called from the context of a Tokio 1.x runtime`

`:113` 即 `reconcile/src/lib.rs` 的 `start_background` 中 `tokio::spawn(async move { self.run_loop().await })`。它在 `apps/desktop/src-tauri/src/lib.rs:316` 的 setup 回调里被直接调用——setup 运行在主线程、无 Tokio reactor，`tokio::spawn` 立即 panic，`run()` 返回 Err 后由 `.expect` 转成 exitCode=101，进程约 3~4.5 秒退出，与 FIRST/dbPresent=True/9 polls 全部吻合。该缺陷由 reconcile 插件迁移（`551be54`）时引入，与本轮 repair_asset 无关，再次印证 `8cfa1ee` 起即为红的判断。

修复（`b507744`）：`tauri::async_runtime::block_on(async move { reconcile.start_background(); })` 进入 Tauri 的 Tokio 上下文再调用，保留 `reconcile.start_background();` 字面量以匹配 `check_user_flow.py:684` 的断言（未放宽门）。

本地最小复现证明修复正确（O）：裸线程调用 `tokio::spawn` → `spawn_on_bare_thread_panicked=true` 且打印出与 CI 完全相同的 panic 文本；放入 `block_on(async { ... })` → `spawn_inside_block_on_panicked=false`。`cargo check` exit 0、`cargo fmt --check` exit 0、`check_user_flow` 642/642、其余门全绿。

**闭环确认（O）**：`b507744` 的 native 作业 13 个步骤全部 `success`——第 10 步 `Verify native window restart and SQLite persistence` 首次跑完（16 秒），第 12/13 步（NSIS/MSI 安装卸载、lockfile 校验）此前因第 10 步失败而被 `skipped`，本次首次执行并通过。当前 HEAD `79add91` 的 `desktop-check` 与 `strict-manifest-and-source-alignment` 均 `success`（`79add91` 仅改 `.ai/`，不在 native 的 `paths` 过滤内，故不重复触发 native）。至此 `native` 自 `8cfa1ee` 起既有的红灯已修复，「下阶段前 CI 全绿」达成。

方法论教训（供后续）：native 连续两轮盲改失败的根因是**失败原因不可观测**——release 构建 `windows_subsystem = "windows"` 吞掉 panic 文本，脚本又只把 `NATIVE_TAURI_FAILURE` 写进需鉴权的 artifact。真正的解法是先把原因变可见（`::error` workflow command → 公开 annotation），再据此定位，而不是继续基于代码路径推断试改。

### 1.4.16 → 2.0.0 前向迁移在真实备份上验证（2026-12-08）

用已提交的备份 `.ai/backups/publisher-20261205-163757.sqlite3` 的副本离线重放升级路径（O）：库内 `_sqlx_migrations` 已应用版本 1–21，与 1.4.16 真实库一致；按序补放 `0022_plugin_state.sql`、`0023_plugin_capabilities.sql` 后表数 18→20，**逐表行数零变化（总行数 762→762，含 `plugins` 4 行插件配置与九张业务表数据）**，`integrity_check=ok`。即架构文档 P4 验收项「升级保留九张业务表与插件配置」的数据层部分已实证；真实应用下次启动由 `sqlx::migrate!` 自动补放这两支，属前向迁移，无需回滚。临时副本已删除。

### P3 UI 面收口：阶段 A/B/C 完成（2026-12-13）

用户拍板（本轮）：①导航顺序/图标由 manifest 字段驱动；②孤儿 WorkflowsPage 删除并清理；③本轮 P3+P4 全做（A–G 阶段）。三次提交全部推送、每阶段门全绿：

- **A（`41ccd92`）插件 UI 模块机制**：`apps/desktop/src/pages/{PublishPage,GalleryPage,TasksPage}.tsx` 迁入 `apps/desktop/src/plugins/{publish-strategy,cloud-browser,task-console}/`，各配 `ui.ts` 命名导出 `pages`；`apps/desktop/src/plugin-ui/registry.ts` 构建期 `import.meta.glob('../plugins/*/ui.ts',{eager:true})` 收集插件页 + 内核页静态直挂（内核页优先）；删 `WorkflowsPage.tsx`(82 行)+`WorkflowSetupDialog.tsx`(150 行) 与 workflow 插件 `page.workflows` 贡献；门脚本路径锚点（含 `check_user_flow.py:1104-1129` `gallery_tasks_key_connected` 的 import literal 参数化为 `../../features/tasks/queryKeys`）、VISUAL_BASELINE 表（22→20 面）同步。**关键坑**：`registry.ts` JSDoc 里的 `plugins/*/ui.ts` 中 `*/` 提前终止块注释，第 2 个反引号变成未闭合模板字面量 → tsc `TS1160 Unterminated template literal`（字节级取证 0x60 at 843/859 line 15），改注释去掉 `*/` 即愈。
- **B（`bd73849`）设置弹窗拆壳**：`apps/desktop/src/components/StorageSetupDialog.tsx`（559 行）改为外壳（chrome/迁移横幅/mutation/确认流/Tab 陷阱/错误条/页脚），表单由 provider 插件面板经 registry 注入；新增契约 `apps/desktop/src/plugin-ui/types.ts` 的 `SetupForm`/`SetupPanelEntry`/`SetupPanelProps`/`SetupFailure` + `resolveSetupPanel`；内核面板 `apps/desktop/src/components/kernelSetupPanels.tsx`（r2 四步向导 + s3）、共享原语 `apps/desktop/src/components/SetupShared.tsx`（含 github/gitee 共用的 `RepositorySetupPanel`）、`apps/desktop/src/plugins/provider-opendal-extra/SetupPanels.tsx`（oss/cos/webdav）、三个 provider 插件 `ui.tsx`（glob 扩展为 `ui.ts`+`ui.tsx`）。门脚本 endpoint/文案断言改为检查并集（计数不变不放宽）；VISUAL_BASELINE 面 sources 扩展（云端配置 51→91/3/2，合计 1148→1188/144/46）。**自我纠错**：曾凭空发明 `useStateForRepo`/`useStateForToken`（不存在），立即用真实 `useState` 重写。
- **C（`3cdd1dd`）manifest 驱动导航**：`crates/kernel-api/src/lib.rs` 的 `Contribution` 加 `#[serde(default)] order: Option<i32>`、`icon: Option<String>`（与 `docs/schemas/plugin-manifest-v2.schema.json` 的 uiPage/trayItem 已定义字段对齐，Rust 侧此前缺失）；内核 `crates/kernel/src/builtin.rs` 加 `contribution_ordered` 辅助并为 page.publish(10/Upload)/page.gallery(40/Images)/page.tasks(50/ListTodo)/tray.integrations(90/Plug) 填值，其余 11 个直接构造点（含 kernel-api/plugin-host 单测）补齐默认字段；前端 `PageEntry` 加 order/icon，三个插件 `ui.ts` 填值，`apps/desktop/src/components/AppShell.tsx` 导航改由 `navItems()` 按 manifest order 排序 + icon 名映射 lucide 组件生成，publish 贡献标题统一为「上传」（h1 与 `ux_keyboard_smoke.mjs:194` 7 label 一致）。门脚本静态导航数组断言改读 registry/ui 的 title/id（`check_docs_site.py:122`、`check_user_flow.py:984`）、`check_plugin_contracts.py:70-72` 正则兼容 `contribution_ordered(` 使贡献数保持 13。
- 每阶段提交前门：`cargo check --workspace --tests`、`cargo fmt --all --check`、`validate.py`、`check_contracts.py`（99/100/100）、`check_plugin_contracts.py`（14/13/9）、`check_kernel_deps.py`、`check_release_version.py`（2.0.0/29-29）、`check_docs_site.py`（16）、`check_user_flow.py`（642/0 提交后）、`theme_face_inventory --verify`（mismatch=0）、`npx tsc -b --force`、`npm run build` 全绿；远端 HEAD=`3cdd1dddf9d21245d51cf854d9dc3c1646fb6af1`（网络第 5 次尝试成功）。

**进行中**：阶段 D（设置页拆骨架 + integration/security 迁 integrations-os + 补渲染 settings.ai/settings.theme）。已侦察：`apps/desktop/src/features/settings/sections.ts` 6 组（`output/integration/security/migration/background/about`），`apps/desktop/src/pages/SettingsPage.tsx` 用 `<div className="settings-group" hidden={selectedSection!=="x"}>` 六组同挂载仅 CSS hidden；integration `:949-1058`(110 行)、security `:1059-1101`(43 行)；`crates/kernel/src/builtin.rs:250-262` 已声明 `settings.ai`/`settings.theme` 贡献但前端从未渲染；`scripts/ux_keyboard_smoke.mjs:126/:335/:143` 要求 `nav[aria-label="设置分类"]` 的 `接口与安全`/`快捷集成` label 与 `重置 Token` 按钮可聚焦。
