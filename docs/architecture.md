# RustVerse 技术架构文档

> **生成时间**: 2026-05-31\
> **最后更新**: 2026-12-14（架构重构后）\
> **版本**: v1.5.0\
> **目标读者**: 项目维护者、贡献者

***

## 目录

1. [项目概述](#1-项目概述)
2. [技术栈](#2-技术栈)
3. [架构概览](#3-架构概览)
4. [领域层 (domain/)](#4-领域层-domain)
5. [应用层 (application/)](#5-应用层-application)
6. [基础设施层 (infrastructure/)](#6-基础设施层-infrastructure)
7. [接口层 (interfaces/)](#7-接口层-interfaces)
8. [根模块](#8-根模块)
9. [核心流程](#9-核心流程)
10. [错误处理策略](#10-错误处理策略)
11. [状态管理](#11-状态管理)
12. [开发者指南](#12-开发者指南)

***

## 1. 项目概述

**RustVerse** 是一个基于 Tauri 2.0 的桌面应用程序，提供 Rust 工具链的可视化版本管理。它是 `rustup` 的图形化前端，支持工具链的安装、卸载、切换，以及组件管理、Target 管理、Cargo 插件管理、镜像源切换（crm）、环境变量配置和历史版本浏览等功能。

项目采用 **领域驱动设计（DDD）** 四层架构，依赖方向严格向内；跨层能力通过 **端口（Ports）** 抽象实现依赖倒置：`domain/` 定义 trait，`infrastructure/` 提供实现，命令层负责接线。顶层模块采用 Rust 2018+ 无 `mod.rs` 风格（`domain.rs` + `domain/`）；部分子模块（`persistence/`、`exec/`、`persist/`）以 `mod.rs` 聚合。

## 2. 技术栈

| 层级          | 技术 / crate                                                                            |
| ----------- | ------------------------------------------------------------------------------------- |
| 桌面框架        | **Tauri 2.13** (tray-icon)                                                            |
| 运行时         | **tokio** (rt-multi-thread, process, time, io-util, macros, net)                      |
| 持久化         | **redb 5** (嵌入式纯 Rust key-value 数据库)                                                |
| 序列化         | **serde + serde\_json**                                                               |
| 错误处理        | **thiserror 2.0**                                                                     |
| 命令行解析       | **regex, rs-histver**                                                                 |
| 跨平台二进制查找    | **which**                                                                             |
| 路径管理        | **dirs**                                                                              |
| HTTP 请求     | **reqwest 0.13** (stream feature)                                                     |
| 配置迁移        | **toml**                                                                              |
| 流处理         | **futures-util**                                                                      |
| Windows 注册表 | **winreg** (仅 Windows)                                                                |
| 更新/存储/对话框   | **tauri-plugin-updater, tauri-plugin-store, tauri-plugin-dialog, tauri-plugin-shell** |
| 前端防默认事件     | **tauri-plugin-prevent-default**                                                      |

## 3. 架构概览

项目采用 DDD 四层架构，依赖方向严格向内；`application/` 通过 `domain/ports.rs` 的 trait 使用基础设施能力（端口模式），不再直接引用 `infrastructure/`：

```
┌────────────────────────────────────────────────────────────────┐
│ lib.rs (装配根)  +  startup.rs (迁移/清理/setup 装配)             │
│                                                                │
│  ┌─────────────────────────────────┐                           │
│  │ interfaces/  (Tauri 命令层)       │  只做参数映射 + 端口接线      │
│  └───────────────┬─────────────────┘                           │
│                  │ 委托 (application::services)                 │
│  ┌───────────────▼─────────────────┐                           │
│  │ application/ (应用层)            │  services/ 11 个用例模块    │
│  │ task_state / locale / env_* ... │  实现 CancelHandle          │
│  └───────────────┬─────────────────┘                           │
│                  │ 仅依赖 domain/ (CI Layering guard 门禁)       │
│  ┌───────────────▼─────────────────┐   端口 trait  ┌──────────┐ │
│  │ domain/ (领域层)                │◄──────────────┤ infrastr-│ │
│  │ ports / logging / repository    │  实现 (反向依赖 │ ucture/  │ │
│  │ entity / parsing / error ...    │  被注入到端口)  │ exec,    │ │
│  └─────────────────────────────────┘               │ notifier,│ │
│                                                    │ logger,  │ │
│                                                    │ persistence│
│                                                    └──────────┘ │
└────────────────────────────────────────────────────────────────┘
```

**依赖规则**：

| 层                   | 能依赖                                              | 不能依赖                                  |
| ------------------- | ------------------------------------------------ | ------------------------------------- |
| **domain/**         | 无 (纯 Rust + serde)                               | Tauri, redb, tokio, infrastructure     |
| **application/**    | domain/（可直用 redb 类型读表，如 histver）               | `crate::infrastructure`、tauri（CI 门禁强制） |
| **infrastructure/** | domain/（实现 ports + repository trait）             | application/, interfaces/             |
| **interfaces/**     | application/ + infrastructure/ + domain/         | — (最外层)                               |

**端口模式（A1 依赖倒置）**：`application/` 与 `domain/` 只依赖 `domain/ports.rs`、`domain/logging.rs` 定义的 trait；具体实现位于基础设施边缘，由命令层接线注入（如 `&app` 即 `CommandRunner` + `Notifier`，`&state.task_state` 即 `CancelHandle`）。`.github/workflows/test.yml` 的 **Layering guard** 步骤用 grep 强制 `domain/`、`application/` 不得引用 `infrastructure`/`tauri`。

**目录结构**：

```
src-tauri/src/
├── main.rs                         # 入口点
├── lib.rs                          # 装配根：模块声明 + 日志端口注册 + DB 打开 + Tauri Builder
├── startup.rs                      # 启动辅助：DB 迁移 / 通知清理 / setup(窗口+托盘+后台任务)
├── state.rs                        # AppState（核心状态）
│
├── domain.rs                       # 领域层模块声明
├── domain/
│   ├── base.rs                     # 领域基础模块
│   │   └── time.rs                 # 时间工具 (chrono_now_ms)
│   ├── config_keys.rs              # 配置键名常量
│   ├── error.rs                    # AppError / AppResult
│   ├── logging.rs                  # 日志端口：LogLevel + Logger trait + 全局注册表
│   ├── notification.rs             # 通知领域类型
│   ├── ports.rs                    # 端口 trait：CommandRunner/QueryCachePort/Notifier/CancelHandle
│   ├── repository.rs               # 数据仓库 trait 定义
│   ├── settings.rs                 # 领域层设置模型 (UserSettings)
│   ├── mirror/                     # 镜像限界上下文（A4 按上下文重组）
│   │   ├── mod.rs                  # 聚合声明（2018 风格 mod.rs）
│   │   ├── mirror.rs               # 镜像名称/模式校验
│   │   └── rustup_mirror.rs        # rustup 镜像源内置数据 (get_builtin_sources)
│   └── toolchain/                  # 工具链限界上下文（A4 按上下文重组）
│       ├── mod.rs                  # 聚合声明（2018 风格 mod.rs）
│       ├── entity.rs               # 所有领域实体（含收编的 EnvVarEntryConfig / LocaleMeta）
│       ├── parsing.rs              # CLI 输出纯解析函数 + validate_rust_binary
│       └── constants.rs            # 共享常量（事件名/URL/表名/日志模块/托盘等）
│
├── application.rs                  # 应用层模块声明
├── application/
│   ├── services.rs                 # 用例服务模块声明（11 个，见 §5.1）
│   ├── services/                   # toolchain/update/mirror/plugin/component/target/
│   │                               # overrides/system/histver/settings/rustup_mirror
│   ├── task_state.rs               # TaskState（长任务互斥 + 取消，实现 CancelHandle）
│   ├── env_check.rs                # 环境检测（rustup/cargo 发现）
│   ├── env_var.rs                  # 环境变量元数据构建
│   ├── locale.rs                   # 语言包扫描 + TTL 缓存
│   └── persist/                    # 环境变量持久化
│       ├── mod.rs                  # 平台分发 + 公共 API
│       ├── windows.rs              # Win 注册表实现
│       └── unix.rs                 # Unix shell profile 实现
│
├── infrastructure.rs               # 基础设施层模块声明
├── infrastructure/
│   ├── persistence/                # redb 持久化子层（原 db.rs 拆分，见 §6.1）
│   │   ├── mod.rs                  # facade：open_or_create + 默认数据 seed + re-export
│   │   ├── tables.rs simple.rs env_vars.rs config.rs
│   │   ├── migration.rs store.rs notifications.rs
│   ├── db.rs                       # 6 行 re-export hub（`infrastructure::db::*` 路径不变）
│   ├── exec/                       # 命令执行器（见 §6.3）
│   │   ├── mod.rs                  # 公开 API + impl CommandRunner for AppHandle
│   │   ├── cmd.rs                  # 命令构建 / 二进制解析 / stdout 行读取
│   │   └── mirror_env.rs           # RUSTUP_* 镜像环境变量注入 + 缓存失效
│   ├── config.rs                   # 应用配置模型（从 DB 组装）
│   ├── config/
│   │   ├── defaults.rs             # 默认值定义
│   │   └── app_config.rs           # AppConfig 结构体
│   ├── config_cache.rs             # DB 配置 TTL 内存缓存 (AppConfigCache)
│   ├── query_cache.rs              # 查询缓存 (QueryCache，实现 QueryCachePort)
│   ├── app_paths.rs                # 应用路径集中管理 (AppPaths 全局单例)
│   ├── installer.rs                # Rustup 安装器（下载/缓存/执行）
│   ├── logger.rs                   # FileLogger（实现 domain::logging::Logger 端口）
│   ├── notifier.rs                 # 通知事件桥接（实现 Notifier for AppHandle）
│   ├── proxy.rs                    # 代理解析器（none/system/manual）
│   ├── http_client.rs / pool.rs    # HTTP 客户端 / 连接池
│   ├── json_store.rs               # JSON 后端（feature = "db-json"）
│   └── system.rs                   # 系统工具入口
│       └── env.rs                  # 环境变量解析 + PATH 管理
│
└── interfaces.rs                   # 接口层模块声明
    └── interfaces/commands/        # 17 个命令模块（见 §7）
```

## 4. 领域层 (domain/)

> **零外部框架依赖，纯业务逻辑。不引用 tauri / redb / infrastructure（CI 门禁）。**

按限界上下文重组（A4）：工具链与镜像相关文件移入子目录，横切件留在 `domain/` 根。模块布局：

| 模块路径                                     | 位置            | 说明                                   |
| ----------------------------------------- | ------------- | ------------------------------------ |
| `domain::toolchain::entity`               | `toolchain/entity.rs`   | 领域实体（§4.1）                          |
| `domain::toolchain::parsing`              | `toolchain/parsing.rs`  | 纯解析函数（§4.3）                         |
| `domain::toolchain::constants`            | `toolchain/constants.rs`| 共享常量（§4.8）                          |
| `domain::mirror::mirror`                  | `mirror/mirror.rs`      | 镜像名称/模式校验（§4.4）                     |
| `domain::mirror::rustup_mirror`           | `mirror/rustup_mirror.rs` | rustup 镜像源内置数据                    |
| `domain::error` / `ports` / `repository` / `logging` / `settings` / `notification` / `config_keys` / `base` | `domain/` 根   | 横切件，路径不变（§4.2 / §4.5–§4.8） |

### 4.1 `domain/toolchain/entity.rs` — 领域实体

所有核心数据结构，均实现 `serde::Serialize` 以便跨 IPC 传递。

| 实体                                          | 用途                                        |
| ------------------------------------------- | ----------------------------------------- |
| `ToolchainInfo`                             | 已安装工具链（名称、频道、是否默认/活跃）                 |
| `MirrorInfo`                                | 镜像源（名称、索引地址、类型、是否当前）                  |
| `MirrorLatency`                             | 镜像网络延迟测试结果                              |
| `CrmTestResult`                             | 镜像延迟测试汇总                                |
| `EnvVarEntry` / `EnvVarMeta` / `EnvVarInfo` | 环境变量（元数据 / 当前值）                         |
| `EnvVarEntryConfig`                         | 环境变量元数据条目（rec/def/description/notes，原 infrastructure 类型下沉） |
| `LocaleMeta`                                | 语言包元数据（名称/英文名，原 infrastructure 类型下沉）    |
| `ComponentInfo`                             | Rust 组件（安装状态）                            |
| `TargetInfo`                                | 编译目标（安装状态）                               |
| `OverrideInfo`                              | 目录级工具链覆盖                                 |
| `CargoPluginInfo` / `SearchResult`          | Cargo 插件 / 搜索结果                          |
| `HistRelease`                               | 历史 Rust 版本                               |
| `UpdateInfo`                                | 工具链更新信息                                   |
| `NetworkDiagResult`                         | 网络诊断结果                                    |
| `EnvCheck` / `VersionInfo`                  | 环境检测 / 版本信息                               |
| `EventsConfigValues` / `ParsingConfigValues` | 事件名 / 解析标记配置（命令接线参数）                    |

### 4.2 `domain/error.rs` — 错误类型

```rust
pub enum AppError {
    Command(String),       // 命令执行失败
    Timeout(u64),          // 命令超时
    BinaryNotFound(String),// 二进制未找到
    Parse(String),         // 解析错误
    Config(String),        // 配置错误
    Network(String),       // 网络错误
}

pub type AppResult<T> = Result<T, AppError>;
```

`AppError` 实现 `Serialize`，返回结构化的 `{ kind, message }` JSON 给前端。

### 4.3 `domain/toolchain/parsing.rs` — 纯解析函数

无副作用、无 I/O 的 CLI 输出解析函数：

| 函数                          | 输入                         | 输出                     |
| --------------------------- | -------------------------- | ---------------------- |
| `parse_toolchain_list()`    | `rustup toolchain list` 输出 | `Vec<ToolchainInfo>`   |
| `parse_component_list()`    | `rustup component list` 输出 | `Vec<ComponentInfo>`   |
| `parse_target_list()`       | `rustup target list` 输出    | `Vec<TargetInfo>`      |
| `parse_override_list()`     | `rustup override list` 输出  | `Vec<OverrideInfo>`    |
| `parse_cargo_plugin_list()` | `cargo install --list` 输出  | `Vec<CargoPluginInfo>` |
| `parse_search_results()`    | `cargo search` 输出          | `Vec<SearchResult>`    |
| `parse_mirror_list()`       | `crm list` 输出              | `Vec<MirrorInfo>`      |
| `parse_test_results()`      | `crm test` 输出              | `CrmTestResult`        |
| `parse_check_update()`      | `rustup check` 输出          | `Vec<UpdateInfo>`      |
| `parse_rustup_show_versions()` | `rustup show` 输出        | `HashMap<名称, 版本>`      |
| `parse_channel_from_name()` | 工具链名称                      | 频道字符串                  |
| `validate_rust_binary()`    | 二进制名/路径                   | `Result<(), String>`（校验包含 rustup/cargo 字样） |

### 4.4 `domain/mirror/mirror.rs` — 镜像校验

- `validate_mirror_name(name)` — 校验镜像名称（仅允许字母、数字、`-`、`_`）
- `validate_best_mode(mode)` — 校验最佳镜像选择模式

### 4.5 `domain/ports.rs` — 端口 trait（依赖倒置）

application 服务消费的跨层能力抽象，全部在基础设施边缘实现：

| 端口                    | 方法要点                                                     | 实现位置                                            |
| --------------------- | -------------------------------------------------------- | ----------------------------------------------- |
| `CommandRunner`       | `run` / `run_allow_codes` / `run_with_cwd` / `run_streaming` / `run_streaming_retry` / `invalidate_mirror_env_cache` | `impl CommandRunner for AppHandle`（`infrastructure/exec/mod.rs`） |
| `QueryCachePort`      | `get` / `set` / `invalidate_all`                         | `impl for QueryCache`（`infrastructure/query_cache.rs`） |
| `Notifier`            | `notify(category, priority, key, params, action_route)`   | `impl Notifier for AppHandle`（`infrastructure/notifier.rs`） |
| `CancelHandle`        | `is_cancelled()` / `cancelled()`（异步等待取消）                | `impl CancelHandle for TaskState`（`application/task_state.rs`） |

- 辅助类型：`BoxFuture`（boxed future，domain 不引入 tokio）、`StreamingRun`（流式执行请求：程序/参数/事件名/超时/取消句柄）。

### 4.6 `domain/logging.rs` — 日志端口

- `LogLevel` 枚举（Trace < Debug < Info < Warn < Error，含 `parse`/`as_str`）
- `Logger` trait（`log` + `debug/info/warn/error` 便捷方法），由 `infrastructure/logger.rs` 的 `FileLogger` 实现
- 全局日志注册表：`set_logger()`（组合根启动时注册一次）/ `logger()`（未注册时回退 `NoopLogger`）
- 最低级别过滤：`set_min_log_level()` / `get_min_log_level()`（默认读 `RUST_LOG`，回退 `Error`）/ `should_log()`

### 4.7 `domain/repository.rs` — 数据仓库 trait

定义了领域层的数据访问契约（依赖倒置原则）：

- `ConfigRepository` — 简单 key-value 配置
- `EnvVarRepository` — 环境变量元数据
- `PluginRepository` — Cargo 插件白名单
- `NotificationRepository` — 通知 CRUD + 清理
- `SettingsRepository` — 用户设置
- `DataStore` — 组合以上所有 trait 的统一访问接口

基础设施层（`infrastructure/persistence/store.rs` 的 `RedbDataStore`）实现这些 trait，经 `Arc<dyn DataStore>` 注入。

### 4.8 `domain/settings.rs` / `domain/notification.rs` / `domain/toolchain/constants.rs`

- `UserSettings` — 用户设置模型（minimize_to_tray / proxy / theme / notifications）
- `NotificationsConfig` — 通知分类开关 + 自动清理配置
- `Category` / `Priority` / `Notification` / `NotificationKey` — 通知领域类型
- `constants.rs`（`domain::toolchain::constants`） — 集中共享常量（频道、URL、事件名、日志模块、托盘菜单、表名等）
- `is_valid_locale_code()` 在 `application/locale.rs` 中

## 5. 应用层 (application/)

> **编排领域服务与端口，实现业务用例。仅依赖 domain/；不得引用 `crate::infrastructure` 或 `tauri`（CI Layering guard 强制）。**

### 5.1 `application/services/` — 用例服务（11 个模块）

编排领域逻辑，通过端口参数（`&dyn CommandRunner` / `&dyn QueryCachePort` / `&dyn Notifier` / `&TaskState`）使用基础设施能力，命令层负责接线：

| 模块                     | 职责                                       |
| ---------------------- | ---------------------------------------- |
| `toolchain.rs`         | 工具链列表（带缓存 + 版本号解析）/ 安装（流式）/ 卸载 / 设默认        |
| `update.rs`            | 更新检查、批量更新、rustup 自升级（带重试）、网络诊断               |
| `mirror.rs`            | crm 镜像源检测/安装/列表/切换/最佳选择/延迟测试                  |
| `plugin.rs`            | Cargo 插件列表/搜索/安装/卸载/更新/更新检查                   |
| `component.rs`         | rustup 组件列表/添加/移除                             |
| `target.rs`            | 编译 Target 列表/添加/移除                            |
| `overrides.rs`         | 目录级工具链 override 获取/设置/移除/列表                   |
| `system.rs`            | 卸载 rustup、失效查询缓存与镜像环境缓存                       |
| `histver.rs`           | 历史版本读取/分页/统计（直接读 redb 历史版本表）                  |
| `settings.rs`          | 用户设置校验保存 + 触发过期通知清理                          |
| `rustup_mirror.rs`     | rustup 镜像源内置/自定义列表的加载与保存、增改删                 |

### 5.2 `application/task_state.rs` — 长任务状态

`TaskState { running: Mutex<bool>, cancel_flag: Arc<AtomicBool>, cancel_notify: Arc<Notify> }`：

- 安装/更新任务互斥（`running` 标志，第二个任务直接报错）
- 实现 `CancelHandle` 端口：`is_cancelled()` 轮询标志位，`cancelled()` 异步等待 `Notify`（零延迟事件驱动取消，替代旧的 500ms 轮询）

### 5.3 `application/persist/` — 环境变量持久化

平台特定实现，`persist_env_var()` / `remove_persisted_env_var()` / `is_env_var_persisted()` 自动分发（`mod.rs` 分发 + `windows.rs` / `unix.rs`），操作成功后经 `Notifier` 端口发通知：

| 平台          | 持久化方式                                                |
| ----------- | ---------------------------------------------------- |
| Windows     | 写入用户级注册表 (`winreg`)，移除时清理 Rust 工具链残留路径               |
| Linux/macOS | 写入 `~/.profile`（Bash/Zsh），以 `# RustVerse managed` 标记 |

### 5.4 `application/env_var.rs` — 环境变量元数据

- `build_env_var_metas_from_db()` — 从 DB 读取并按固定分类顺序构建 `EnvVarMeta` 列表
- `handle_special_env_var_set()` / `handle_special_env_var_remove()` — 处理特定环境变量设置/移除（如 `RUST_LOG` 同步日志级别），带 `Notifier` 端口通知

### 5.5 `application/env_check.rs` — 环境检测

- `emit_log()` — 向前端推送环境检测日志（双向：前端事件 + 文件日志）
- `check_rustup()` — 搜索并验证 rustup/cargo 二进制

### 5.6 `application/locale.rs` — 语言包管理

- `get_locales_from_config_or_db()` — 从 DB 读取语言包配置，按 TTL 过期检测，扫描 `locales/` 目录
- 使用 `LocaleScanState` 的 `Mutex<ScanCache>` 实现 TTL 缓存，避免重复扫描文件系统

## 6. 基础设施层 (infrastructure/)

> **实现领域端口与仓库 trait，与系统、数据库、命令行交互。**

### 6.1 `infrastructure/persistence/` — redb 持久化子层（原 `db.rs` 拆分）

原约 1500 行的 `db.rs` 拆分为八个文件；`infrastructure/db.rs` 仅剩一个小型 re-export hub，`crate::infrastructure::db::*` 调用路径保持不变：

| 文件                | 职责                                          |
| ----------------- | ------------------------------------------- |
| `mod.rs`          | facade：`open_or_create` + 空库默认数据 seed + re-export 其余子模块 |
| `tables.rs`       | redb 表定义（`SIMPLE` / `PLUGINS` / `ENV_VARS` 等）        |
| `simple.rs`       | 简单 key-value CRUD + 官方插件白名单存储                    |
| `env_vars.rs`     | 环境变量元数据 CRUD（按分类读取）                            |
| `config.rs`       | settings JSON 存取 + 批量配置读取（`get_binaries_config` / `get_events_config` / `get_parsing_config`，入参为 `&dyn ConfigRepository`） |
| `migration.rs`    | 旧 `config.toml` → redb 迁移                       |
| `store.rs`        | `RedbDataStore`（实现 domain 全部 repository trait）      |
| `notifications.rs`| 通知表 CRUD（insert/list/mark_read/delete/clear 等）        |

表名与用途：

| 表名                | 用途                               |
| ----------------- | -------------------------------- |
| `config_simple`   | 简单 key-value（二进制路径、本地化、超时、事件、解析、用户设置 JSON） |
| `config_plugins`  | 官方 Cargo 插件白名单                   |
| `config_env_vars` | 环境变量元数据                          |
| `notifications`   | 通知数据（u64 ID → JSON）              |
| `notif_counter`   | 通知自增 ID 计数器                      |

### 6.2 `infrastructure/config.rs` — 配置模型

`AppConfig` 及子结构体，所有字段从 redb 组装，带 `Default` 回退：

- `AppMetadataConfig` — 应用元数据
- `BinariesConfig` — 二进制路径
- `PathsConfig` — 路径配置
- `LocaleConfig` — 语言包配置
- `TimeoutsConfig` — 超时配置
- `EventsConfig` — 事件名称配置
- `PluginsConfig` — 插件配置
- `ParsingConfig` — 解析标记配置
- `EnvVarsConfig` — 环境变量配置（条目类型 `EnvVarEntryConfig` 已下沉至 `domain/toolchain/entity.rs`）

`build_app_config_from_db()` 由 `get_config` 命令（`interfaces/commands/settings.rs`）调用，供前端获取完整配置。

### 6.3 `infrastructure/exec/` — 命令执行器

`mod.rs` 公开 API + `impl CommandRunner for AppHandle`；`cmd.rs` 负责命令构建/二进制解析/逐行读取；`mirror_env.rs` 负责镜像环境变量注入：

```rust
// 同步执行（捕获输出，带超时）
pub async fn run_command(bin: &str, args: &[&str], timeout_secs: u64) -> AppResult<String>;

// 允许特定退出码（如 rustup check 的 100）
pub async fn run_command_with_timeout_allow_codes(
    bin: &str, args: &[&str], timeout_secs: u64, allowed_codes: &[i32]
) -> AppResult<String>;

// 指定工作目录执行（rustup override set/unset 用）
pub async fn run_command_with_cwd(
    bin: &str, args: &[&str], cwd: &str, timeout_secs: u64
) -> AppResult<String>;

// 流式执行 + 取消（安装/更新用；取消信号为 &dyn CancelHandle）
pub async fn run_command_with_cancel(
    app: AppHandle, command: &str, args: &[&str],
    locale_key: &str, log_event: &str, finished_event: &str,
    timeout_secs: u64, cancel: &dyn CancelHandle,
) -> AppResult<()>;

// 流式执行 + 取消 + 指数退避重试（更新用）
pub async fn run_command_with_cancel_retry(
    app: AppHandle, command: &str, args: &[&str],
    locale_key: &str, log_event: &str, finished_event: &str,
    max_retries: u32, retry_delay_ms: u64, timeout_secs: u64,
    cancel: &dyn CancelHandle,
) -> AppResult<()>;
```

- 所有命令执行前强制设置 `LC_ALL=C` 确保输出格式一致，设置 `CARGO_HTTP_MULTIPLEXING=false` 避免连接复用问题
- `mirror_env.rs` 自动注入 `RUSTUP_DIST_SERVER` / `RUSTUP_UPDATE_ROOT` 镜像环境变量，`invalidate_mirror_env_cache()` 失效缓存
- 全量应用代理配置（通过 `proxy.rs` 获取当前代理设置）
- Windows 平台设置 `CREATE_NO_WINDOW` 避免弹出终端窗口
- 流式执行逐行读取 stdout/stderr，通过 `app.emit()` 实时推送进度，`tokio::select!` 同时等待取消信号与超时（取消时 kill 子进程）

### 6.4 `infrastructure/logger.rs` — 日志系统

- 全局单例 `FileLogger`（`OnceLock` + `Mutex`），实现 `domain::logging::Logger` 端口
- `lib.rs` 启动时调用 `domain::logging::set_logger()` 注册，此后 `domain`/`application` 通过 `logging::logger()` 记日志
- 支持 5 级日志：`Trace < Debug < Info < Warn < Error`，最低级别运行时可调
- 自动轮转：单文件上限 5MB，保留最近 5 个文件；日志目录 `[exe_dir]/logs/`
- 前端日志可通过 `frontend_log` 命令回写到后端文件

### 6.5 `infrastructure/proxy.rs` — 代理管理

- 三种模式：`none`（直连）、`system`（系统代理）、`manual`（手动配置）
- 全局 `ProxyConfig` 缓存，支持 `invalidate_cache()` 强制刷新
- `apply_proxy_env()` 将代理设置为命令的 HTTP\_PROXY/HTTPS\_PROXY 环境变量

### 6.6 `infrastructure/installer.rs` — 安装器管理

- 下载 Rustup 官方安装器（根据平台 + 架构选择 URL）
- 缓存到 `[exe_dir]/data/` 目录
- 下载进度通过 Tauri Event 推送到前端
- 支持最多 3 次重试

### 6.7 `infrastructure/system/env.rs` — 系统环境

- `resolve_rust_homes()` — 解析 CARGO\_HOME / RUSTUP\_HOME
- `find_binary()` — 在 PATH 中查找二进制
- `binary_exists()` — 检查二进制是否存在
- Windows 特定：`read_system_env_var()`, `read_user_env_var()` — 读取注册表
- （二进制名校验 `validate_rust_binary()` 位于 `domain/toolchain/parsing.rs`）

### 6.8 其他基础设施模块

- `app_paths.rs` — `AppPaths` 全局单例，集中管理 exe/data/log/webview/db 等路径（原 `application/rustup.rs` 的 `get_db_path`/`get_webview_data_dir` 职责迁此）
- `config_cache.rs` — `AppConfigCache`：events/parsing/locale/settings 等 DB 配置的 TTL（300s）内存缓存
- `query_cache.rs` — `QueryCache`：分片 TTL 查询缓存，实现 `QueryCachePort`，启动时由 `startup.rs` 拉起后台清理任务
- `notifier.rs` — 通知事件桥接（见 §8.4），实现 `Notifier for AppHandle`
- `http_client.rs` / `pool.rs` — HTTP 客户端与连接池
- `json_store.rs` — JSON 文件后端（`feature = "db-json"`）

## 7. 接口层 (interfaces/)

> **极薄 Tauri 命令适配器层，无业务逻辑。**

重构后命令层只做 **参数映射 + 端口接线**：

1. 反序列化输入参数
2. 从 `AppState` 取配置缓存与状态，接线端口：`&app` 同时作为 `CommandRunner` / `Notifier` 实现，`&*state.query_cache` 作为 `QueryCachePort`，`&state.task_state` 作为 `CancelHandle`
3. 委托 `application::services::*`（或 `application::locale` 等用例模块）
4. 错误原样以 `AppResult` 返回（`AppError` 自动序列化给前端）

### 7.1 命令列表

| 命令                         | 模块             | 功能                 |
| -------------------------- | -------------- | ------------------ |
| `check_env`                | `env_check`    | 检测 Rust 运行环境       |
| `get_versions`             | `env_check`    | 获取 Rustup/Cargo 版本 |
| `list_toolchains`          | `toolchain`    | 列出已安装工具链           |
| `install_toolchain`        | `toolchain`    | 安装工具链（流式输出）        |
| `uninstall_toolchain`      | `toolchain`    | 卸载工具链              |
| `set_default_toolchain`    | `toolchain`    | 设置默认工具链            |
| `get_override`             | `override_cmd` | 获取目录覆盖             |
| `set_override`             | `override_cmd` | 设置目录覆盖             |
| `remove_override`          | `override_cmd` | 移除目录覆盖             |
| `list_overrides`           | `override_cmd` | 列出所有覆盖             |
| `list_components`          | `component`    | 列出组件               |
| `add_component`            | `component`    | 添加组件               |
| `remove_component`         | `component`    | 移除组件               |
| `list_targets`             | `target`       | 列出 Target          |
| `add_target`               | `target`       | 添加 Target          |
| `remove_target`            | `target`       | 移除 Target          |
| `check_update`             | `update`       | 检查工具链更新            |
| `update_all`               | `update`       | 更新所有工具链            |
| `update_rustup`            | `update`       | 更新 Rustup 自身       |
| `diag_network`             | `update`       | 网络诊断               |
| `list_cargo_plugins`       | `plugin`       | 列出已安装插件            |
| `search_plugins`           | `plugin`       | 搜索 Cargo 插件        |
| `install_plugin`           | `plugin`       | 安装 Cargo 插件        |
| `uninstall_plugin`         | `plugin`       | 卸载 Cargo 插件        |
| `update_plugin`            | `plugin`       | 更新 Cargo 插件        |
| `check_plugin_updates`     | `plugin`       | 检查插件更新            |
| `list_env_vars`            | `env_var`      | 列出环境变量             |
| `get_env_var`              | `env_var`      | 获取环境变量             |
| `set_env_var`              | `env_var`      | 设置环境变量             |
| `remove_env_var`           | `env_var`      | 移除环境变量             |
| `update_env_var_meta`      | `env_var`      | 更新环境变量元数据          |
| `delete_env_var_meta`      | `env_var`      | 删除环境变量元数据          |
| `persist_env_var`          | `persist`      | 持久化环境变量            |
| `remove_persisted_env_var` | `persist`      | 移除持久化              |
| `is_env_var_persisted`     | `persist`      | 查询持久化状态            |
| `list_persisted_env_vars`  | `persist`      | 列出所有持久化变量          |
| `get_locale`               | `locale`       | 获取当前语言包            |
| `set_locale`               | `locale`       | 切换语言包              |
| `list_available_locales`   | `locale`       | 列出可用语言包            |
| `check_crm_installed`      | `mirror`       | 检测 crm 是否安装        |
| `install_crm`              | `mirror`       | 安装 crm             |
| `crm_list`                 | `mirror`       | 列出镜像源              |
| `crm_current`              | `mirror`       | 当前镜像源              |
| `crm_version`              | `mirror`       | crm 版本             |
| `crm_use`                  | `mirror`       | 切换镜像源              |
| `crm_best`                 | `mirror`       | 最佳镜像源              |
| `crm_default`              | `mirror`       | 恢复默认               |
| `crm_test`                 | `mirror`       | 测试镜像延迟             |
| `list_hist_releases`       | `histver`      | 列出历史版本             |
| `search_hist_releases`     | `histver`      | 搜索历史版本             |
| `count_hist_releases`      | `histver`      | 统计历史版本             |
| `download_manifests`       | `manifest`     | 下载 rust-lang 清单文件  |
| `sync_from_manifests`      | `manifest`     | 从清单同步历史版本（替代原 `sync_hist_releases`） |
| `list_rustup_mirror_sources` | `rustup_mirror` | 列出 rustup 镜像源     |
| `add_rustup_mirror_source` | `rustup_mirror` | 新增 rustup 镜像源      |
| `update_rustup_mirror_source` | `rustup_mirror` | 更新 rustup 镜像源    |
| `delete_rustup_mirror_source` | `rustup_mirror` | 删除 rustup 镜像源    |
| `install_rustup`           | `system`       | 安装 Rustup          |
| `uninstall_rustup`         | `system`       | 卸载 Rustup          |
| `refresh_process_path`     | `system`       | 刷新进程 PATH          |
| `get_log_dir`              | `system`       | 获取日志目录             |
| `frontend_log`             | `system`       | 前端日志回写             |
| `is_background_task_running` | `system`     | 查询后台任务运行状态        |
| `cancel_background_task`   | `system`       | 取消后台任务              |
| `invalidate_config_cache`  | `system`       | 失效配置缓存              |
| `reinit_terminal`          | `system`       | 终端环境重新初始化          |
| `restart_application`      | `system`       | 重启应用                |
| `get_config`               | `settings`     | 获取完整配置             |
| `get_settings`             | `settings`     | 获取用户设置             |
| `save_settings`            | `settings`     | 保存用户设置             |
| `notify_*` (8个)            | `notification` | 通知系统 CRUD          |
| `notification_delete_read_before` | `notification` | 手动清理过期已读通知     |

> 原 `validate_locale`、`get_log_level` / `set_log_level`、`cleanup_expired_notifications`、`sync_hist_releases` 命令已删除或更名，前端不再调用。

## 8. 根模块

### 8.1 `lib.rs` — 装配根

核心职责：

1. **模块声明**：`mod application` / `pub mod domain` / `pub mod infrastructure` / `mod interfaces` / `mod startup` / `mod state`
2. **日志端口注册**：`domain::logging::set_logger(logger::logger())`，将 `FileLogger` 注册为日志端口实现
3. **DB 迁移与打开**：`startup::migrate_db_to_data_dir()` → `open_or_create()`（失败回退内存库）→ `startup::try_migrate_from_toml()` → `ensure_version_in_db()`
4. **创建 `AppState` 和 `LocaleScanState`**，初始化代理解析器
5. **构建 Tauri Builder**：注册所有插件 + 命令（全部自 `interfaces/commands/` 导入，`lib.rs` 不再直接定义命令）+ `.manage()` 状态；`setup` 委托 `startup::setup()`

### 8.2 `startup.rs` — 启动辅助

- `migrate_db_to_data_dir()` — 将旧扁平位置的数据库迁移到 `data/` 目录
- `try_migrate_from_toml()` — 从旧 `config.toml` 迁移到 redb（实现在 `persistence/migration.rs`）
- `run_notification_cleanup()` — 按设置的 `auto_cleanup_minutes` 清理过期已读通知
- `setup()` — Tauri setup 装配：主窗口创建、系统托盘（显示/退出）、关闭最小化到托盘、通知清理后台线程（每 5 分钟）、query_cache 后台清理任务、histver 后台清单同步、rustup 镜像源首跑初始化

### 8.3 `state.rs` — 应用状态

```rust
pub struct AppState {
    pub db: Arc<Database>,
    pub rustup_path: Mutex<Option<PathBuf>>,
    pub cargo_path: Mutex<Option<PathBuf>>,
    pub store: Arc<dyn DataStore>,       // repository trait 统一数据访问
    pub config_cache: AppConfigCache,     // DB 配置 TTL 缓存
    pub locale: Mutex<String>,
    pub task_state: TaskState,            // 长任务互斥 + 取消（impl CancelHandle）
    pub query_cache: Arc<QueryCache>,     // 查询缓存（impl QueryCachePort）
    pub notif_cleanup_running: Arc<AtomicBool>, // 通知清理线程停止标志（Drop 时置 false）
}
```

- `AppState` 通过 `tauri::Builder::manage()` 注入，每个命令通过 `State<'_, AppState>` 获取。
- `DataStore` 是组合 trait，统一了 `ConfigRepository`、`EnvVarRepository`、`PluginRepository`、`NotificationRepository`、`SettingsRepository`，通过 `Arc<dyn DataStore>` 注入，支持多后端切换。
- `task_state: TaskState`（`application/task_state.rs`）确保安装/更新任务互斥并提供取消信号；旧的 `BackgroundTaskState` 已被其取代。
- `LocaleScanState` 独立管理（定义于 `application/locale.rs`，由 `interfaces/commands/locale.rs` re-export），通过 `.manage()` 注入，专门用于语言包扫描的 TTL 缓存。

### 8.4 通知系统

原根模块 `settings.rs` / `notification.rs` 已下沉，当前分布：

- **设置模型**: `UserSettings` 位于 `domain/settings.rs`；保存逻辑在 `application/services/settings.rs`。
- **持久层**: `infrastructure/persistence/notifications.rs` 操作 redb 的 `notifications` 表（自增 u64 ID）。
- **命令**: `interfaces/commands/notification.rs`（`notify_*` 8 个 + `notification_delete_read_before`）。
- **事件桥接**: `infrastructure/notifier.rs` 是实现通知发射的统一入口（`impl Notifier for AppHandle`），由业务模块经端口调用。
  - fire-and-forget 模式：写入失败不阻塞调用方业务逻辑。
  - 偏好感知：检查 `NotificationsConfig`（enabled / 分类开关 / DND）后决定是否推送实时事件。
  - i18n 分离：后端只存储 `notif_key` + `params_json`，前端通过 `vue-i18n` 解析。
  - 双通道：所有通知持久化（历史可查），仅用户允许时才推送 `notification:new` Tauri 事件（Toast/桌面通知）。
- **自动清理**: `startup.rs` 启动后台线程（启动即查一次，此后每 5 分钟）按 `auto_cleanup_minutes` 删除过期已读通知；`save_settings` 保存后也立即触发一次清理（`services/settings.rs`）。

## 9. 核心流程

### 9.1 工具链列表查询

```
前端调用 list_toolchains(rustup_path)
    │
    ▼
interfaces/commands/toolchain.rs —— 参数映射 + 端口接线
    ├── state.config_cache.get_parsing() 读解析配置（带 TTL 缓存）
    └── 委托 application::services::toolchain::list_toolchains(
            &app /* CommandRunner */, &*state.query_cache /* QueryCachePort */, ...)
            │
            ▼
application/services/toolchain.rs
    ├── domain/parsing::validate_rust_binary —— 校验二进制名
    ├── QueryCachePort::get —— 命中缓存直接返回
    ├── CommandRunner::run(rustup_path, ["toolchain","list"]) —— 端口 → exec 实现
    ├── domain/parsing::parse_toolchain_list —— 纯解析
    ├── rustup show 单次调用解析版本号（避免 N+1 进程）
    └── QueryCachePort::set —— 写入缓存
            │
            ▼
        返回 Vec<ToolchainInfo>
```

### 9.2 工具链安装（流式）

```
前端调用 install_toolchain(app, state, rustup_path, channel, version, date)
    │
    ▼
interfaces/commands/toolchain.rs —— 接线四个端口
    ├── &app              → CommandRunner + Notifier（AppHandle 实现）
    ├── &*state.query_cache → QueryCachePort
    ├── &state.task_state → CancelHandle（TaskState 实现）
    └── events / locale_key 自 config_cache 取出
            │
            ▼
application/services/toolchain.rs
    ├── 校验二进制 + 构建工具链名称
    ├── TaskState.running 加锁互斥（已有任务则报错）+ 重置 cancel_flag
    ├── CommandRunner::run_streaming(StreamingRun { ... cancel: task })
    │       └── infrastructure/exec：启动 rustup toolchain install <name>
    │           ├── 应用代理 + 镜像环境变量
    │           ├── stdout/stderr 逐行读取 → app.emit(log_event)
    │           └── tokio::select! 等待完成 / 取消（kill 子进程）/ 超时
    ├── 清除 running 标志 + QueryCachePort::invalidate_all()
    └── Notifier::notify —— 成功/失败通知（端口 → notifier 实现）
```

### 9.3 用户设置保存

```
前端调用 save_settings(state, settings)
    │
    ▼
interfaces/commands/settings.rs
    └── application::services::settings::save_settings(&*state.store, &settings)
        ├── UserSettings::validate() —— 校验所有字段
        ├── 序列化为 JSON → DataStore::set_settings() —— 写入 redb
        └── auto_cleanup_minutes > 0 时立即触发过期已读通知清理（fire-and-forget）
    ├── infrastructure::proxy::invalidate_cache() —— 刷新代理缓存
    ├── state.config_cache.invalidate() —— 失效配置缓存
    └── proxy::apply_to_current_process() —— 代理设置立即作用于当前进程
```

### 9.4 环境变量持久化（Windows）

```
前端调用 persist_env_var(app, name, value)
    │
    ▼
interfaces/commands/persist.rs —— 接线 &app 为 Notifier
    └── application::persist::persist_env_var(notifier, name, value)
        ├── 校验名称合法性
        ├── persist_env_var_windows()（application/persist/windows.rs）
        │   ├── winreg 写入 HKCU\Environment
        │   └── 广播 WM_SETTINGCHANGE 通知系统
        └── Notifier::notify(EnvVarPersisted) —— 持久化 + 推送通知
```

### 9.5 语言包查询（带 TTL 缓存）

```
前端调用 list_available_locales(app, scan_state, force_refresh)
    │
    ▼
interfaces/commands/locale.rs
    └── application::locale::get_locales_from_config_or_db(store, resource_dir, scan_state, force)
        ├── 检查 TTL 缓存；未过期则直接返回
        ├── 从 DB 读取 locale.codes 和 locale.meta
        ├── 扫描文件系统 locales/ 目录（DB 无数据时回退）
        ├── 乱码过滤（is_valid_locale_code）
        ├── 更新缓存
        └── 返回 LocaleInfo 列表
```

## 10. 错误处理策略

- **领域层**定义 `AppError` 枚举（6 种变体），使用 `thiserror` derive
- 所有 Tauri 命令返回 `Result<T, AppError>`
- `AppError` 手动实现 `Serialize`，向前端返回 `{ kind, message }` 结构
- Tauri 自动将 `Result::Err` 转换为前端可接收的错误对象
- 关键路径的错误通过日志端口 `domain::logging::logger().error(module, msg)` 记录到文件（`FileLogger` 实现）
- 数据库打开失败时回退到 redb 内存库（`lib.rs`），保证进程可启动
- **B1 约定**：生产路径禁止裸 `unwrap`/`expect`；锁毒化统一用 `unwrap_or_else(|e| e.into_inner())`；确无法失败的例外必须留 `// B1例外:` 注释说明原因

## 11. 状态管理

| 状态                     | 类型                      | 管理方式                          | 用途                           |
| ---------------------- | ----------------------- | ----------------------------- | ---------------------------- |
| `AppState`             | `tauri::State`          | `.manage(app_state)`          | 路径 + DataStore + 缓存 + TaskState |
| `LocaleScanState`      | `tauri::State`          | `.manage(locale_scan_state)`  | 语言包 TTL 缓存                   |
| `TaskState`            | `AppState.task_state`   | Mutex + AtomicBool + Notify  | 后台任务互斥 + 取消（`impl CancelHandle`） |
| `QueryCache`           | `Arc<QueryCache>`       | `AppState.query_cache`        | 查询结果 TTL 缓存（`impl QueryCachePort`） |
| `AppConfigCache`       | `AppState.config_cache` | RwLock + TTL 300s            | DB 配置（events/parsing/locale/settings）缓存 |
| `DataStore`            | `Arc<dyn DataStore>`    | `AppState.store`              | 统一数据访问（redb / JSON 等后端）       |
| `FileLogger`           | 全局单例                    | `OnceLock`                    | 日志记录（`impl Logger` 端口）       |
| `Logger` 注册表          | `&'static dyn Logger`   | `OnceLock`（`set_logger` 注册） | domain 日志端口                   |
| `LogLevel`             | 全局变量                    | `OnceLock<Mutex<LogLevel>>`  | 运行时最低日志级别                    |
| `ProxyConfig`          | 全局缓存                    | `OnceLock<Mutex>`             | 代理配置缓存                       |

## 12. 开发者指南

### 12.1 构建与质量检查

```powershell
# 开发模式
pnpm tauri dev

# 生产构建
pnpm tauri build

# 生产构建 + 自动注入 .env 中的更新签名私钥（推荐用于出安装包）
pnpm build:installer

# Rust 侧检查 / 格式 / lint / 测试（CI rust job 同款）
cd src-tauri
cargo check
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test

# 前端 lint / 类型检查 / 单元测试 / E2E（CI test job 同款）
pnpm lint
pnpm type-check
pnpm test
pnpm test:e2e
```

测试布局：`src-tauri/tests/persistence_integration.rs`（9 个持久化集成测试，`lib.rs` 已 `pub mod domain/infrastructure` 使其可测）、domain/application 内嵌单测、`tests/unit/`（vitest）、`tests/e2e/`（Playwright，`helpers/tauri-mock.ts` + `helpers/app.ts`，覆盖 toolchains/mirror/smoke）。

### 12.2 添加新命令

1. 在 `interfaces/commands/` 创建 `my_feature.rs`（或扩展现有模块）
2. 在 `interfaces/commands.rs` 中添加 `pub mod my_feature;`
3. 编写 `#[tauri::command]`，只做参数映射 + 端口接线 + 委托 `application::services::*`
4. 在 `lib.rs` 中导入并注册到 `generate_handler![]`

### 12.3 添加新 service / 端口

- **新用例编排** → `application/services/<feature>.rs`，签名接收端口参数（`&dyn CommandRunner`、`&dyn QueryCachePort`、`&dyn Notifier` 等），不直接调用 `infrastructure::`
- **新跨层能力** → 先在 `domain/ports.rs` 定义 trait（async 方法用 `BoxFuture`），再在 `infrastructure/`（或 `application/`，如 `CancelHandle`）实现，最后由命令层接线注入
- **纯解析/校验函数** → `domain/toolchain/parsing.rs` 或 `domain/mirror/mirror.rs`；**新实体** → `domain/toolchain/entity.rs`
- **数据库操作** → `infrastructure/persistence/` 扩展或新增子模块，并在 `persistence/mod.rs` re-export（`infrastructure/db.rs` hub 自动转发）
- **日志** → 通过 `domain::logging::logger()` 记录，不直接依赖 `infrastructure::logger`

### 12.4 依赖方向检查清单

- `domain/` 中不能出现 `use tauri::`, `use tokio::`, `use redb::`, `use crate::infrastructure::`
- `application/` 中不能出现 `use crate::infrastructure::`、`use tauri::`、`#[tauri::command]`（可直用 redb 类型读表）
- `infrastructure/` 中不能出现 `#[tauri::command]`
- `interfaces/commands/` 中的函数体应只有参数提取 + 端口接线 + 委托调用 + 错误处理
- **CI 门禁**：`.github/workflows/test.yml`（push main / pull_request / workflow_dispatch 触发）包含两个 job：
  - `test`：**Layering guard**（grep `domain/`、`application/` 中的 `crate::infrastructure` / `tauri` 引用，命中即失败）→ `pnpm lint` → `pnpm type-check` → `pnpm test`
  - `rust`：`cargo fmt --check` → `cargo clippy --all-targets -- -D warnings` → `cargo test`

### 12.5 代码规范

- Rust edition 2024
- 顶层模块采用 Rust 2018+ 无 `mod.rs` 风格（`domain.rs` + `domain/`）；`persistence/`、`exec/`、`persist/` 等子模块以 `mod.rs` 聚合
- `cargo clippy --all-targets -- -D warnings` 必须通过（warning 零容忍）
- 生产路径禁止裸 `unwrap`/`expect`；锁毒化用 `unwrap_or_else(|e| e.into_inner())`，例外留 `// B1例外:` 注释
- 所有公开类型实现 `Serialize` 以便 IPC 传输
- 命名遵循 Rust 惯例：函数 `snake_case`，类型 `PascalCase`
- `unsafe` 块必须附注释说明原因
