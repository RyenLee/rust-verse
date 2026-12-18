<div align="center">

# RustVerse

**Rust 工具链可视化管理器** · 一站式管理工具链、组件、编译目标与 Cargo 插件

[![Version](https://img.shields.io/badge/version-1.5.1-blue.svg)](CHANGES.md)
[![License](https://img.shields.io/badge/license-MIT-green.svg)](LICENSE)
[![Platform](https://img.shields.io/badge/platform-Windows%20%7C%20macOS%20%7C%20Linux-lightgrey.svg)](#构建与分发)
[![Tauri](https://img.shields.io/badge/Tauri-2.13-24C8D8.svg)](https://tauri.app/)
[![Vue](https://img.shields.io/badge/Vue-3.5-42B883.svg)](https://vuejs.org/)
[![Rust](https://img.shields.io/badge/Rust-edition%202024-black.svg)](https://www.rust-lang.org/)

[English Documentation](docs/README.en.md)

[简介](#简介) · [预览](#预览) · [功能特性](#功能特性) · [技术栈](#技术栈) · [架构设计](#架构设计) · [项目结构](#项目结构) · [快速开始](#快速开始) · [常用命令](#常用命令) · [构建与分发](#构建与分发) · [测试与质量保障](#测试与质量保障) · [数据与日志](#数据与日志)

</div>

---

## 简介

RustVerse 是一个基于 **Tauri 2 + Vue 3 + Rust** 的跨平台桌面应用，将 `rustup`、`cargo`、`crm` 的日常操作收敛到统一的可视化界面：安装与切换工具链、管理组件与交叉编译目标、配置镜像源、持久化环境变量，并内置更新中心与通知系统。

**设计取向**

- **本地优先** — 应用状态默认存放在本地 redb 数据库，数据与日志目录可自定义，无云端依赖
- **进程隔离** — 实际操作用 `rustup` / `cargo` / `crm` 子进程完成，不重复实现上游工具链逻辑
- **可观测** — 长任务支持流式进度与零延迟取消，异常统一为结构化错误返回前端
- **分层解耦** — 后端 DDD 四层架构 + 端口依赖倒置，由 CI 分层门禁强制约束

---

## 预览

> 📸 应用截图存放于 [`public/imgs/`](public/imgs/) 目录。如需替换截图，直接覆盖对应文件即可，无需修改文档结构。

| 浅色主题 | 深色主题 |
|:---:|:---:|
| ![浅色主题](public/imgs/zh-w-d.png) | ![深色主题](public/imgs/zh-b-d.png) |

---

## 功能特性

### 工具链全生命周期

| 能力 | 说明 |
|:---|:---|
| 工具链管理 | 安装、卸载、切换 **stable** / **beta** / **nightly**，设置默认工具链 |
| 目录覆盖 | 为指定目录设置独立的工具链版本（Directory Overrides） |
| 历史版本 | 内嵌发行版浏览器，支持按渠道、日期范围筛选与分页查询 |
| 更新中心 | `rustup check` 驱动的更新检测，可分别更新 **rustup 自身**或**全部工具链**，流式展示进度并支持取消 |

### 组件、目标与插件

| 能力 | 说明 |
|:---|:---|
| 组件管理 | 按工具链安装或移除 **rustfmt**、**clippy**、**miri** 等标准组件 |
| 编译目标 | 搜索、筛选并一键添加/移除交叉编译目标（targets） |
| Cargo 插件 | 列出已安装插件、搜索 crates.io、安装 / 卸载 / 更新，并基于 semver 检测可升级项 |

### 镜像与环境

| 能力 | 说明 |
|:---|:---|
| Crates 镜像 | 集成 `crm` 管理 crates.io 镜像源，支持延迟测速与自动最优切换 |
| Rustup 镜像 | 管理工具链下载镜像，内置国内主流源并支持自定义增删改 |
| 环境变量 | 查看、设置、持久化环境变量；**CARGO_HOME** 自动写入系统 PATH，保证终端与 GUI 环境一致 |
| 平台持久化 | Windows 写入用户级注册表，Linux / macOS 写入以 `# RustVerse managed` 标记的 shell profile |

### 应用与系统集成

- **应用自动更新** — 基于 `tauri-plugin-updater`，支持签名校验、下载进度与一键安装
- **通知中心** — 分类 / 优先级通知，支持已读未读标记与过期自动清理
- **后台任务** — 长任务互斥执行，可在最小化到托盘后继续运行
- **系统托盘** — 可配置关闭时最小化到托盘
- **启动自检** — 自动检测 rustup / cargo 环境状态
- **国际化与主题** — 简体中文 / English 双语言，深色 / 浅色主题切换

---

## 技术栈

| 层级 | 技术 |
|:---|:---|
| 桌面框架 | Tauri 2.13（tray-icon） |
| 前端框架 | Vue 3.5 + TypeScript 6.0 |
| 路由 | Vue Router 5 |
| 构建工具 | Vite 8.4 |
| 样式方案 | Tailwind CSS 4 |
| 状态管理 | Pinia 4 |
| 国际化 | Vue I18n 11 |
| 测试 | Vitest 5 / Playwright 1.66 |
| 后端语言 | Rust（edition 2024） |
| 数据库 | redb 5（嵌入式键值存储） |
| 异步运行时 | Tokio 1.54 |
| HTTP / 序列化 | reqwest 0.13 / serde |

---

## 架构设计

后端采用 **领域驱动设计（DDD）** 四层架构，依赖方向严格向内：

```mermaid
graph TD
    I[interfaces 接口层<br/>薄适配器] --> A[application 应用层<br/>用例编排]
    A --> D[domain 领域层<br/>实体 / 端口 / 仓储 trait]
    I --> Infra[infrastructure 基础设施层<br/>端口与仓储实现]
    Infra -. 实现端口 .-> D
```

| 层 | 职责 | 允许依赖 |
|:---|:---|:---|
| `interfaces/` | Tauri 命令处理器，仅做参数映射与端口接线 | application / infrastructure / domain |
| `application/` | 用例编排，`services/` 按限界上下文拆分 | domain（仅端口） |
| `domain/` | 实体、端口 trait、仓储 trait、错误类型，纯 Rust | 无框架依赖 |
| `infrastructure/` | redb 持久化、命令执行、HTTP、日志、通知等具体实现 | domain（实现其 trait） |

**关键机制**

- **端口模式** — `domain/ports.rs` 定义 `CommandRunner` / `QueryCachePort` / `Notifier` / `CancelHandle`，`domain/logging.rs` 定义 `Logger`；实现位于基础设施边缘，由命令层注入
- **分层门禁** — CI 的 *Layering guard* 以 grep 强制 `domain/`、`application/` 不得引用 `infrastructure` 或 `tauri`
- **结构化错误** — `AppError`（Command / Timeout / BinaryNotFound / Parse / Config / Network）序列化为 `{ kind, message }` 返回前端
- **并发安全** — 长任务由 `TaskState` 互斥 + 事件驱动取消；锁毒化统一采用 `unwrap_or_else(|e| e.into_inner())` 恢复
- **规模** — 79 个 Tauri 命令、17 个命令模块、11 个用例服务

---

## 项目结构

```text
rustverse/
├── src/                              # 前端 (Vue 3 + TypeScript)
│   ├── components/                   #   通用 UI 组件 (18)
│   ├── composables/                  #   组合式函数 (18)
│   ├── views/                        #   页面组件 (16)
│   ├── locales/                      #   语言包 (zh-CN / en)
│   ├── router.ts                     #   路由配置 (13 条)
│   ├── store.ts                      #   Pinia 全局状态
│   └── main.ts                       #   应用入口
├── src-tauri/                        # 后端 (Rust + Tauri 2)
│   ├── src/
│   │   ├── interfaces/               #   接口层：17 个命令模块 / 79 个命令
│   │   ├── application/              #   应用层：services/ 11 个用例服务 + persist/ 平台持久化
│   │   ├── domain/                   #   领域层：toolchain / mirror 上下文、端口、仓储、错误
│   │   ├── infrastructure/           #   基础设施层：persistence(redb) / exec / config / http / 日志
│   │   ├── startup.rs                #   启动装配（迁移 / 通知清理 / 托盘）
│   │   ├── state.rs                  #   AppState
│   │   └── lib.rs · main.rs
│   └── tests/                        #   Rust 集成测试（持久化）
├── tests/                            # 前端测试
│   ├── unit/                         #   单元测试 (Vitest, 11 个文件)
│   ├── e2e/                          #   端到端测试 (Playwright, 21 个用例)
│   └── setup/                        #   测试配置与 Mock
├── scripts/                          # 构建与发布脚本（版本同步 / 图标提取 / 更新清单 / 发布）
├── docs/                             # 架构、需求、进度与英文文档
├── .github/workflows/                # CI：test / test-build / release
└── package.json
```

---

## 快速开始

### 前置条件

| 依赖 | 最低版本 | 说明 |
|:---|:---|:---|
| [Node.js](https://nodejs.org/) | ≥ 26 | 前端运行时（见 `.nvmrc`） |
| [pnpm](https://pnpm.io/) | ≥ 12 | 包管理器（CI 固定使用 12） |
| [Rust](https://rustup.rs/) | stable | 后端编译 |
| [rustup](https://rustup.rs/) | — | 运行时依赖（用于工具链管理） |
| [Tauri 2 系统依赖](https://tauri.app/start/prerequisites/) | — | 各平台构建工具链 |

### 本地开发

```sh
# 安装依赖
pnpm install

# 启动开发服务器（自动生成语言配置与图标集，前端端口 1420）
pnpm tauri dev
```

---

## 常用命令

| 命令 | 说明 |
|:---|:---|
| `pnpm tauri dev` | 启动开发服务器（热更新） |
| `pnpm tauri build` | 构建桌面安装包 |
| `pnpm build:installer` | 构建安装包并自动注入 `.env` 中的签名私钥 |
| `pnpm dev` | 仅启动前端开发服务器（Vite） |
| `pnpm build` | 前端类型检查 + 生产构建 |
| `pnpm lint` | ESLint 检查（含安全规则） |
| `pnpm type-check` | TypeScript 类型检查 |
| `pnpm test` | 前端单元测试（Vitest） |
| `pnpm test:e2e` | 端到端测试（Playwright） |
| `pnpm check` | 后端 `cargo check` |
| `pnpm bump` | 同步版本号至所有配置文件 |
| `pnpm push-release` | 触发自动发布流程 |
| `pnpm generate-latest-json` | 生成更新清单 `latest.json` |

---

## 构建与分发

```sh
pnpm tauri build
```

产物位于 `src-tauri/target/release/bundle/`：

| 平台 | 格式 |
|:---|:---|
| Windows | NSIS 安装包（`.exe`），含中 / 英文语言选择器 |
| macOS | `.dmg` / `.app` |
| Linux | `.deb` / `.AppImage` |

### 构建签名

应用默认启用自动更新签名（`bundle.createUpdaterArtifacts`）。本地构建缺少密钥时：

```sh
# 1. 生成签名密钥对（已生成则自动校验并同步公钥）
node scripts/generate-signer-key.cjs

# 2. 构建（脚本自动读取 .env 中的 TAURI_SIGNING_PRIVATE_KEY，无需手动导出）
pnpm build:installer
```

`build:installer` 由 `scripts/build-installer.cjs` 实现，行为说明：

- 从 `.env` 读取 `TAURI_SIGNING_PRIVATE_KEY`、`TAURI_SIGNING_PRIVATE_KEY_PASSWORD`、`TAURI_BUNDLER_TOOLS_GITHUB_MIRROR` 注入当前进程；已存在的环境变量优先，不会被覆盖
- 缺少私钥时直接报错并提示先执行 `generate-signer-key.cjs`
- 其余参数原样透传给 `tauri build`，例如 `pnpm build:installer --no-bundle`、`pnpm build:installer --bundles nsis`
- 国内网络可先设置镜像再构建：

  ```powershell
  $env:TAURI_BUNDLER_TOOLS_GITHUB_MIRROR = 'https://gh-proxy.com/https://github.com'
  pnpm build:installer
  ```

也可临时将 `src-tauri/tauri.conf.json` 中 `bundle.createUpdaterArtifacts` 设为 `false` 并直接用 `pnpm tauri build` 跳过签名。

### 发布流程

```sh
# 完整发布（版本号升级 + 构建 + 签名）
node scripts/push-release.cjs [version]

# 预览模式（不执行实际变更）
node scripts/push-release.cjs --dry-run

# 跳过版本号升级
node scripts/push-release.cjs --skip-bump
```

CI 环境需配置 GitHub Secret **`TAURI_SIGNING_PRIVATE_KEY`**；更新清单由 `latest.json` 发布至 GitHub Releases，客户端经 `tauri-plugin-updater` 校验签名后安装。

---

## 测试与质量保障

### 测试矩阵

| 层级 | 工具 | 覆盖范围 |
|:---|:---|:---|
| 前端单元 | Vitest | 视图、状态、组合式函数（11 个测试文件） |
| 后端单元 | `cargo test` | 解析、镜像、通知、设置、错误（126 个测试） |
| 后端集成 | `cargo test` | redb 仓储读写、通知分页、重开幂等（9 个测试） |
| 端到端 | Playwright | 工具链、镜像切换、冒烟流程（21 个用例） |

```sh
# 前端单元测试
pnpm test

# 后端单元 + 集成测试
cargo test --manifest-path src-tauri/Cargo.toml

# 端到端测试
pnpm test:e2e
```

### 静态检查

```sh
pnpm lint          # ESLint（含 eslint-plugin-security）
pnpm type-check    # TypeScript 类型检查
cargo fmt --manifest-path src-tauri/Cargo.toml --check
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings
```

### 持续集成

| 工作流 | 内容 |
|:---|:---|
| `test.yml` | Layering guard、ESLint、类型检查、Vitest；Rust 侧 `cargo fmt` / `clippy -D warnings` / `cargo test` |
| `test-build.yml` | 完整 Tauri 构建验证（注入签名密钥） |
| `release.yml` | 版本发布与安装包上传 |

依赖安全：`pnpm-workspace.yaml` 通过定向 `overrides` 收敛已知安全公告，并设置依赖最小发布年龄。

---

## 数据与日志

应用采用便携式目录布局，默认位于可执行文件同级目录：

```text
<exe_dir>/
├── data/          # rustverse_db.redb、语言配置、安装缓存
├── logs/          # 运行日志
└── webview/       # WebView 缓存
```

可在可执行文件目录下的 `config.toml` 中覆盖，支持 `$EXE_DIR`、`$HOME` 变量替换：

```toml
[paths]
data_dir = "$EXE_DIR/data"
log_dir  = "$EXE_DIR/logs"

[database]
db_type = "redb"
db_name = "rustverse_db"
```

---

## 版本历史

详见 [CHANGES.md](./CHANGES.md)，或访问 [GitHub Releases](https://github.com/RyenLee/rust-verse/releases)。

---

## 贡献

1. Fork 仓库并从 `main` 切出功能分支
2. 提交前本地通过 `pnpm lint`、`pnpm type-check`、`pnpm test`、`cargo clippy`
3. 确保新增业务逻辑位于 `application/services/`，命令层保持薄转发
4. 提交 PR 并描述变更动机与验证方式

---

## 许可

[MIT](LICENSE)
