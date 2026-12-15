# RustVerse 改造建议任务清单

> 生成日期：2026-12-13　|　依据：`src-tauri` 后端、`src/` 前端与工程化配置的静态审查
>
> 执行顺序建议：**架构优化先行（P0）→ 健壮性/测试（P1）→ 工程化/CI（P2）→ 文档（P3）**

---

## P0 架构与分层

### A1. 修复分层依赖违规（依赖倒置） ✅ 已完成（2026-12-13）

- [x] `domain/repository.rs:9` 反向依赖 `infrastructure::config::EnvVarEntryConfig` —— 将该类型下沉为 domain 值对象，由 infrastructure 引用 domain
  - `EnvVarEntryConfig` / `LocaleMeta` 迁入 `domain/entity.rs`；`app_config.rs`、`defaults.rs`、`db.rs`、`json_store.rs`、`commands/env_var.rs` 同步改引
- [x] `application/env_check.rs:6-8`、`application/env_var.rs:8`、`application/locale.rs:15-16` 直接依赖 `infrastructure::logger` 与 `tauri::Manager/Emitter` —— logger 收敛为 domain 定义的 port（trait），Tauri 事件调用上移至 interfaces 层
  - 新建 `domain/logging.rs`（`LogLevel` + `Logger` trait + 全局注册表 + 级别状态），`FileLogger` 实现该 trait，`lib.rs` 启动时注册
  - `emit_log`/`check_rustup` 改为注入 `EmitFn`/`FindBinaryFn` 闭包；`find_locales_dir` 收 `Option<&Path>`；`get_locales_from_config_or_db` 收 `Option<&dyn ConfigRepository>`；locale 配置读写收 `&Path`
- [x] 验收：`domain/`、`application/` 的 `use` 语句零 `infrastructure`/`tauri` 依赖，并加 CI grep 门禁固化
  - 本地 grep 验证通过；门禁已加入 `.github/workflows/test.yml`；`cargo check` 通过，`cargo test` 83/83 通过

### A2. 业务编排从命令层下沉到应用层 ✅ 已完成（2026-12-13）

- [x] 现状：命令层自称 thin forwarding layer，但 `interfaces/commands/toolchain.rs:29-60` 实际包含缓存读写、多命令解析、通知等编排逻辑；`application/` 仅 4 个文件（env_check/env_var/locale/persist）
- [x] 按用例新建 `application/services/`（toolchain、update、mirror、plugin 等），commands 仅做参数映射
  - 新建 domain 端口 `domain/ports.rs`：`CommandRunner`/`QueryCachePort`/`Notifier`/`CancelHandle`（为 `AppHandle`、`QueryCache`、`TaskState` 提供实现，零适配器接线）
  - `TaskState` 移入 `application/task_state.rs`；`EventsConfigValues`/`ParsingConfigValues`/`validate_rust_binary` 下沉 domain
  - 新建 `application/services/`：toolchain、update、mirror、plugin、component、target、system、overrides、histver、settings、rustup_mirror 共 11 个服务模块，覆盖 17 个命令文件的编排抽取
- [x] 验收：单个 command 函数 ≤ 20 行，不再直接调用 `exec`/`query_cache`/`notifier`
  - 编排调用残留 0（仅 1 处文档注释提及）；分层门禁 CLEAN；`cargo test` 83/83 通过
  - 例外留档：`system.rs` 的 `install_rustup`/`reinit_terminal`/`restart_application` 是平台胶水（installer/proxy/Win32/进程），仍超 20 行且暂留命令层，后续以端口化方式处理；`update_env_var_meta` 23 行（9 参数签名占 12 行，业务体 11 行）；`do_sync_all_from_manifests` 为非命令辅助函数

### A3. 拆分上帝文件 ✅ 已完成（2026-12-13）

- [x] `infrastructure/db.rs`（约 1500 行）→ 按仓库接口拆为 `infrastructure/persistence/`（config/env/plugin/notification/settings 各自实现）
  - `tables.rs`(15) / `simple.rs`(91) / `env_vars.rs`(79) / `config.rs`(203) / `migration.rs`(236) / `store.rs`(83) / `notifications.rs`(~350) / `persistence.rs`(~380)；`db.rs` 保留为小型 re-export hub，全项目 `infrastructure::db::xxx` 调用点零改动
- [x] `lib.rs`（约 530 行）→ 启动装配抽离为 `startup.rs`（根模块，约 260 行）
  - `migrate_db_to_data_dir`/`try_migrate_from_toml`/`run_notification_cleanup` + setup 装配块（托盘、关闭隐藏、清理线程、镜像初始化）迁入；`lib.rs` 约 530 → 274 行
  - 放根模块而非 infrastructure 层，避免 infrastructure→interfaces 反向依赖
- [x] 评估 `infrastructure/exec.rs` 与 `application/persist.rs` 的拆分
  - `exec.rs` → `exec.rs` + `exec/`（`exec.rs` ~460 + `cmd.rs` 70 + `mirror_env.rs` ~50）：镜像环境缓存与命令构造解耦，pub 路径零改动
  - `persist.rs` → `persist.rs` + `persist/`（`persist.rs` 200 + `windows.rs` 186 + `unix.rs` 124）：按平台 cfg 天然边界拆分，`application::persist::xxx` 引用点零改动
- [x] 验收：`cargo test` 83/83 通过，分层门禁 CLEAN，`infrastructure/db/` 空遗留目录已确认无害

### A4.（可选）domain 按限界上下文重组 ✅ 已完成（2026-12-14）

- [x] 现状按技术分文件（`parsing.rs` 383 行、`constants.rs` 185 行、`entity.rs` 164 行），可重组为 `domain/toolchain/`、`domain/mirror/`、`domain/plugin/` 等子目录，为未来拆多 crate 做准备
- [x] 移动 5 文件（不拆散内容）：`entity/parsing/constants` → `domain/toolchain/`、`mirror/rustup_mirror` → `domain/mirror/`；横切件（error/repository/ports/logging/settings/notification/config_keys/base）留根不动；plugin 上下文 domain 无文件、跳过
- [x] 新建 2 个模块声明文件 `domain/toolchain.rs` / `domain/mirror.rs`（2018 风格，与 persistence/exec/persist 一致；当时以 `mod.rs` 承载，A5 已改为同级声明文件），83 处 use 路径更新（49 文件）；`domain::mirror::mirror` 同名嵌套按 clippy 要求加定向 `#[allow(clippy::module_inception)]`
- [x] 文档同步：architecture.md §3/§4 及 3 处残留旧路径、histver-architecture.md mermaid 路径
- [x] 验收：`cargo check/clippy -D warnings/fmt --check/test`（126+9）全绿；CI Layering guard 为目录级 grep、自动覆盖新子目录
- [x] **留档存疑点（拆 crate 时需再评估）**：`constants.rs` 含大量横切常量（url/table_name/proxy_env_var）、`entity.rs` 混多上下文实体（EnvVar/Locale/Notification）、`parsing.rs` 含 mirror 解析——聚类按映射执行，纯度留待真正拆分时处理

### A5. 全项目移除 `mod.rs` ✅ 已完成（2026-12-15）

- [x] 5 个 `mod.rs` 迁移为同级声明文件（内容不变、`use` 路径零改动）：`application/persist/` → `application/persist.rs`、`domain/mirror/` → `domain/mirror.rs`、`domain/toolchain/` → `domain/toolchain.rs`、`infrastructure/exec/` → `infrastructure/exec.rs`、`infrastructure/persistence/` → `infrastructure/persistence.rs`
- [x] 父级 `application.rs` / `domain.rs` / `infrastructure.rs` 的 `pub mod xxx;` 自动解析到同级 `xxx.rs`，全项目无 `#[path]` 属性需要调整
- [x] 验收：`cargo clippy --all-targets -- -D warnings`、`cargo fmt --check`、`cargo test`（126 单测 + 9 集成）全绿；`architecture.md` 目录树与文件职责表同步
- [x] 结论：统一 Rust 2018+ 布局（`foo.rs` + `foo/`），仓库内不再存在任何 `mod.rs`

---

## P1 错误处理与测试

### B1. 清理生产路径的 `unwrap`/`expect`/`panic!` ✅ 已完成（2026-12-13）

- [x] 重灾区：`infrastructure/db.rs` 27 处、`infrastructure/config_cache.rs` 22 处、`infrastructure/json_store.rs` 17 处（先排除 `#[cfg(test)]` 内的），改为 `?` + 既有 `AppError`（`{kind,message}` 序列化设计良好，保持不变）
  - **锁毒化 unwrap（约 68 处）**：`lock()/read()/write().unwrap()` → `unwrap_or_else(|e| e.into_inner())`（忽略毒化继续用数据，业界标准取舍）。覆盖 services/*、locale、system、mirror_env、pool、json_store、config_cache
  - **零散解包改降级**：config_cache 7 处 `as_ref().unwrap()` → `if let`/`map().unwrap_or(默认值)`（默认值与 warm 路径一致）；manifest 3 处 `expect` → `if let`；parsing `expect` → `match` 不可达降级；proxy 2 处 `OnceCell.set().expect` → `let _ =`；mirror_env `expect` → 空 Vec 降级
  - **B1例外（7 处已加 `// B1例外:` 注释留档）**：`lib.rs` 内存库 fallback 与 tauri run（启动致命）、`http_client` TLS OnceLock、`logger` 文件全失败、4 处固定结构体 `serde_json::to_vec().expect`（redb::Error 无法表达序列化错误）
  - 测试段（`#[cfg(test)]`）内 unwrap/panic 全部未动
- [x] 验收：`cargo test` 83/83 通过；生产路径锁类与解包类 unwrap 清零（例外均留档注释）

### C1. 补 Rust 集成测试 ✅ 已完成（2026-12-14）

- [x] 新建 `src-tauri/tests/persistence_integration.rs`，对 `RedbDataStore` 用临时 redb 文件（temp_dir+pid+原子计数，测试后清理）做集成测试；现状曾仅 17 个 `#[cfg(test)]` 模块且无集成测试
- [x] 9 个用例覆盖：新建库 seed 默认值、Config/Settings/EnvVar/Plugin 仓储回环与错误路径、通知 insert/分页/mark_read/删除全链、同文件重开数据保留 + seed 幂等、缺失 key 边界
- [x] `lib.rs` 模块改 `pub mod domain/infrastructure`（2 行），集成测试用标准 `use rustverse_lib::...` 引入（消除早期 `#[path]` 内联闭包 hack）
- [x] ~~顺带发现 2 个疑似生产 bug（未修，留档待决策）~~ **已修复（2026-12-14）**：①`notification_count` 改为扫表计数（反映删除/删光，原 O(1) 计数器不递减）；②`list_notifications_paginated` 改为标准 newest-first 分页（跳过 offset 条**存活**条目取 limit，修复 off-by-one 与删除留洞错位），集成测试断言同步改为正确行为
- [x] 验收：`cargo test` 全绿（lib 单测 126 + 集成 9，0 failed）

### C2. 补领域层单测 ✅ 已完成（2026-12-14）

- [x] `domain/parsing.rs` 等纯函数模块补 43 个单测：parsing 20（search 解析、日期识别、rustc 版本、rustup show 分区、工具链名/二进制白名单校验、crm 解析边界）、rustup_mirror 4、notification 10、settings 7、error 2
- [x] B1 遗留的 1 处降级路径（`None => continue`）覆盖结论：**不可达**（`last_mut()` 前必经 `Vec::push` 且无清空路径），测试内注释留档
- [x] 验收：`cargo test` 全绿（domain 52 passed）

### C3. 扩展 E2E ✅ 已完成（2026-12-13）

- [x] `tests/e2e/` 仅 1 个 `smoke.spec.ts`，为核心流程（工具链列表、镜像切换）补充场景
- [x] 新增 `tests/e2e/helpers/tauri-mock.ts`（`window.__TAURI_INTERNALS__.invoke` 按命令名分发 mock + 调用记录断言）、`helpers/app.ts`（splash→welcome→main 冷启动进入器）
- [x] 新增 `toolchains.spec.ts`（5 用例：列表渲染/default 徽章/错误空态/Set Default/Uninstall/安装面板 invoke 参数）
- [x] 新增 `mirror.spec.ts`（9 用例：crm 镜像列表/切换/失败/未安装引导/空态 + rustup 镜像源表格/切换双 env_var/失败/Restore Default）
- [x] 修复历史遗留：`smoke.spec.ts` 7 用例基线全挂（hash 路由 href、`.page-title` 非 h1、"Rust Manager"→"RustVerse"、缺欢迎页流程），重写后与现状对齐
- [x] 验收：`pnpm test:e2e` **21 用例 20 passed + 1 flaky（vite 冷启动重试通过）、0 failed**；`npm test`（vitest）不受影响

---

## P2 工程化与 CI

### D1. CI 触发改造 ✅ 已完成（2026-12-14）

- [x] `.github/workflows/test.yml` 与 `test-build.yml` 均从仅 `workflow_dispatch` 改为 `push(main) + pull_request + workflow_dispatch`

### D2. CI 补 Rust 质量门禁 ✅ 已完成（2026-12-14）

- [x] `test.yml` 新增 `rust` job：`cargo fmt --check`、`cargo clippy --all-targets -- -D warnings`、`cargo test`（此前 CI 完全不编译 Rust）
- [x] 本地基线先修绿：`cargo clippy --fix` 批量修机械类（collapsible_if/needless_borrow/redundant_closure/explicit_auto_deref 等），剩余手修（`&PathBuf`→`&Path` ×5、`LogLevel::from_str`→`parse`、manual_strip→`strip_prefix`、MirrorEnvCache type alias、死代码 `validate_locale` 删除、`AppError` 补 `PartialEq`、`too_many_arguments` ×3 按 A2 留档加 allow、删 unused 依赖 `chrono`/`normpath`）
- [x] 验收：`cargo fmt --check` 0、`cargo clippy --all-targets -- -D warnings` 0、`cargo test` 126+9 全绿

### D3. 前端 lint/type-check 进 CI ✅ 已完成（2026-12-14）

- [x] `test.yml` 新增 `Lint`（`pnpm lint`）与 `Type check`（`pnpm type-check`）步骤
- [x] 基线修复：装缺依赖 `@vitest/eslint-plugin`、`@vue/eslint-config-typescript`（v14 需 `.default`）；`id-length` 调 `min:1`（18 个单字母全被报、规则名存实亡）+ Toast 组件例外；23 个 unused 死代码清理；tsconfig 移除 TS6 弃用的 `baseUrl`；`tsconfig.vitest.json` include 补 `src/**/*`（解 TS6307×45）；5 处测试 mockImplementation 补 return 兜底；17 个既有类型错误全修（纯类型层面、零运行时差异）；package.json 新增 `"lint": "eslint src tests"` 脚本
- [x] 验收：`pnpm lint` 0 errors（57 warnings 留存：security object-injection 36、v-html 10 等，后续单独评估）、`pnpm type-check` exit 0、`pnpm test` 63/63

### D4. 前端类型治理 ✅ 已完成（2026-12-14，any 清理部分）

- [x] `src/` 共 38 处 `any` → **0**（12 文件）：catch 统一 `unknown` + 复用 `extractErrorMessage(e: unknown)`（useError.ts，与 Tauri `{kind,message}` 错误序列化对齐）；`useAppStore` 用 `Store` 具体类型；WelcomeView 的 `t`/`store` fallback 用精确函数/Pick 类型——**零 `D4例外`**
- [x] 3 处 `console.log` 调试残留删除（useAppUpdater）；13 处 `console.warn/error` 合理错误日志保留
- [x] 4 处非空断言 `!` 全部消除（局部收窄 / 模板 `&&` 短路）
- [x] 验收：`pnpm test` 63/63 全绿、`pnpm check`（实为 cargo check）通过、改动文件经临时探针 type-check 0 错误
- [x] ~~遗留基线问题（本任务范围外，待决策）~~ **全部解决（2026-12-14，随 D1~D3 推进）**：① tsconfig `baseUrl` 已移除（TS5101 消除）；② 17 个既有类型错误已修（app 项目清零）；③ ESLint 依赖已装、lint exit 0；④ `pnpm lint` 脚本已新增（`check` 保持 cargo check 语义）
- [x] **57 lint warnings 分级处置（2026-12-14）**：修复 9 项（attributes-order ×5 `--fix`、require-default-prop ×3 补默认值、AppUpdateView release notes `v-html`→纯文本插值——网络内容纵深防御）→ **48 warnings**；剩余 48 为已评估误报/已缓解风险（object-injection 36 全为内部常量 key、unsafe-regex 2 受控短输入、non-literal-regexp 1 测试代码、v-html 9 本地 locale），证据留档于 `eslint.config.cjs` 注释，保留非阻塞 warning

---

## P3 文档（最后推进）

### E1. 更新架构文档 ✅ 已完成（2026-12-14）

- [x] [architecture.md](architecture.md) 按改造后架构全面重写（约 790 行）：分层图/端口模式、domain ports+logging、application/services 11 模块表、persistence 八文件、startup.rs、命令层参数映射模式、核心流程调用链、开发者指南补 fmt/clippy/lint/type-check/e2e 门禁；顺带修正 6 处文档-代码不一致（表结构、locales 目录、validate_rust_binary 归属、清理周期等）
- [x] [CHANGES.md](../CHANGES.md) 新增 `[Unreleased]` 段（Keep a Changelog 格式）：Added（端口/services/集成测试/E2E/CI 门禁/lint）、Changed（拆分/B1/前端类型治理）、Fixed（通知计数与分页 2 bug）

---

## Code Review 修复（2026-12-15）

rustmark-code-review 三路审查（Rust 生产/测试配置/前端）发现 2 major + 10 minor + 11 info，已修复：

- [x] **CR-T001 (major)**：`test.yml` rust job 补装 `libwebkit2gtk-4.1-dev` 等系统依赖（缺失则 clippy 必然编译失败、CI 恒红）
- [x] **CR-R001 (major)**：`list_notifications_paginated` 的 `Vec::with_capacity(limit)` 改 `limit.min(10_000)`——调用方缺省 `u64::MAX` 原会 capacity overflow（panic=abort 即崩溃）
- [x] **CR-T002 (minor)**：`ToolchainListView.test.ts` 加 `beforeEach` 重置模块级 `toolchains/loading`——消除用例间状态泄漏导致的断言陈旧数据（假绿）
- [x] **CR-T005 (minor)**：Layering guard 区分 grep 退出码（0=违规、>1=门禁自身失败必须报错），消除配置漂移时静默通过
- [x] **CR-R002 (minor)**：`notification_count` 两处注释从"O(1) 计数器"更正为"全表扫描"
- [x] **CR-R003**：分页 `match table.get(id)` 三态传播 redb 读错误（原 `if let Ok(Some)` 静默吞错）
- [x] **CR-R005**：`NotificationRepository` 3 方法加默认实现（db-json feature 可编译；顺带补 `set_config_batch` 既有缺失），`cargo check --features db-json` 通过
- [x] **CR-R006**：`set_min_log_level` 改 `get_or_init` 单表达式，消除首并发 lost-update
- [x] **CR-R007**：proxy 两个 init 入口 `match set()`，`Err` 分支 logger 警告（可观测性）
- [x] **CR-R008**：`insert_notification` 返回写事务内 `assigned_id`，删除 commit 后重开读事务的竞态段
- [x] **CR-R009**：`mirror_env` 注册表 IO 移出 Mutex，锁外构建 + 双检一次性写入
- [x] **CR-T003**：E2E 空态用例加 TODO 标注已知 UX 债（错误被吞），注明未来改断言方向
- [x] **CR-T004**：文档行数漂移改约数（CHANGES/architecture/refactor-tasks 的 1482/536/232/411/774 等）
- [x] **CR-T006**：rust job 加 `Swatinem/rust-cache@v2`（workspaces: src-tauri）
- [x] **CR-T009**：集成测试 `TempDbFile` Drop guard（panic 栈展开也清理；声明序保证 Database 先 drop）
- [x] **CR-F001**：`type="success"` 调用点改 `type="updatable"`（复用既有 amber 样式与语义），StatusBadge 联合删 `'success'`——不再用 Record 索引掩盖穷尽性
- [x] **CR-R004**：application 层端口化——新增 `HistReleaseReader`（redb 读取原样搬入 infrastructure/persistence/histver.rs）、`HttpProbe`（reqwest 实现于 http_client.rs）、`CommandRunner::run_no_timeout` 扩展（UAC 提权无超时）；system/env_check 进程执行走端口，env_check 头注释修正为实际约束。自查：application 下 `redb|reqwest|tokio::process` 归零，分层门禁 CLEAN
- [x] **CR-F002**：调查闭环、无需修复——body 由 `generate-latest-json.cjs` 从 CHANGES.md `## [version]` 段提取（仓库受控）+ minisign 签名，XSS 前提仅剩私钥泄漏（纯文本已防御）；body 本为 markdown 非 HTML，纯文本插值与原 v-html 展示等价且对 `Vec<T>` 类内容更正确。注释补记来源链
- [x] 验收：`cargo test` 126+9、`fmt`/`clippy -D` 0、`cargo check --features db-json` 0、`pnpm test` 63/63、`type-check` 0、`lint` 0 errors

---

## 依赖关系与执行顺序

```text
A1 ──┐
A2 ──┼─ 三者互相独立，可并行；A1 完成后 A2 更顺
A3 ──┘
 ↓
B1 / C1 ── 依赖 A2/A3 落定后的稳定结构
 ↓
D1 ~ D3 ── 一次性进 CI
 ↓
A4 / E1 ── 收尾
```
