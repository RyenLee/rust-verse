<div align="center">

# RustVerse

**Visual Rust Toolchain Manager** · Manage toolchains, components, targets, and Cargo plugins in one place

[![Version](https://img.shields.io/badge/version-1.5.1-blue.svg)](../CHANGES.md)
[![License](https://img.shields.io/badge/license-MIT-green.svg)](../LICENSE)
[![Platform](https://img.shields.io/badge/platform-Windows%20%7C%20macOS%20%7C%20Linux-lightgrey.svg)](#build--distribution)
[![Tauri](https://img.shields.io/badge/Tauri-2.13-24C8D8.svg)](https://tauri.app/)
[![Vue](https://img.shields.io/badge/Vue-3.5-42B883.svg)](https://vuejs.org/)
[![Rust](https://img.shields.io/badge/Rust-edition%202024-black.svg)](https://www.rust-lang.org/)

[Chinese Documentation](../README.md)

[Overview](#overview) · [Preview](#preview) · [Features](#features) · [Tech Stack](#tech-stack) · [Architecture](#architecture) · [Project Structure](#project-structure) · [Getting Started](#getting-started) · [Commands](#commands) · [Build & Distribution](#build--distribution) · [Testing & Quality](#testing--quality) · [Data & Logs](#data--logs)

</div>

---

## Overview

RustVerse is a cross-platform desktop application built with **Tauri 2 + Vue 3 + Rust**. It consolidates daily `rustup`, `cargo`, and `crm` operations into a single visual interface: installing and switching toolchains, managing components and cross-compilation targets, configuring mirror sources, persisting environment variables — with a built-in update center and notification system.

**Design principles**

- **Local-first** — Application state lives in a local redb database; data and log directories are configurable with no cloud dependency
- **Process isolation** — Real work is delegated to `rustup` / `cargo` / `crm` subprocesses instead of reimplementing upstream toolchain logic
- **Observable** — Long-running tasks stream progress and support zero-latency cancellation; failures surface as structured errors
- **Layered decoupling** — A four-layer DDD backend with port-based dependency inversion, enforced by a CI layering guard

---

## Preview

> 📸 Application screenshots are stored in the [`public/imgs/`](../public/imgs/) directory. To replace screenshots, simply overwrite the corresponding files — no changes to the document structure are required.

| Light Theme | Dark Theme |
|:---:|:---:|
| ![Light Theme](../public/imgs/en-w-d.png) | ![Dark Theme](../public/imgs/en-b-d.png) |

---

## Features

### Toolchain Lifecycle

| Capability | Description |
|:---|:---|
| Toolchain management | Install, uninstall, and switch **stable** / **beta** / **nightly**; set the default toolchain |
| Directory overrides | Pin a specific toolchain version to a given directory |
| Release history | Built-in release browser with channel and date-range filters plus pagination |
| Update center | Update detection driven by `rustup check`; update **rustup itself** or **all toolchains**, with streaming progress and cancellation |

### Components, Targets & Plugins

| Capability | Description |
|:---|:---|
| Component management | Add or remove standard components such as **rustfmt**, **clippy**, and **miri** per toolchain |
| Compilation targets | Search, filter, and add/remove cross-compilation targets in one click |
| Cargo plugins | List installed plugins, search crates.io, install / uninstall / update, and detect upgrades via semver comparison |

### Mirrors & Environment

| Capability | Description |
|:---|:---|
| Crates mirrors | Integrate `crm` to manage crates.io mirrors with latency benchmarking and automatic optimal switching |
| Rustup mirrors | Manage toolchain download mirrors with built-in popular Chinese sources and custom CRUD |
| Environment variables | View, set, and persist env vars; **CARGO_HOME** is written to the system PATH so terminals and the GUI stay consistent |
| Platform persistence | Windows user-level registry; Linux / macOS shell profiles tagged with `# RustVerse managed` |

### App & System Integration

- **In-app auto update** — `tauri-plugin-updater` with signature verification, download progress, and one-click install
- **Notification center** — Category / priority notifications with read-unread state and automatic cleanup of expired entries
- **Background tasks** — Mutually exclusive long-running tasks that keep running after minimizing to tray
- **System tray** — Configurable minimize-to-tray on close
- **Startup self-check** — Automatic rustup / cargo environment detection
- **i18n & themes** — Simplified Chinese / English, dark / light theme switching

---

## Tech Stack

| Layer | Technology |
|:---|:---|
| Desktop framework | Tauri 2.13 (tray-icon) |
| Frontend framework | Vue 3.5 + TypeScript 6.0 |
| Routing | Vue Router 5 |
| Build tool | Vite 8.4 |
| Styling | Tailwind CSS 4 |
| State management | Pinia 4 |
| Internationalization | Vue I18n 11 |
| Testing | Vitest 5 / Playwright 1.66 |
| Backend language | Rust (edition 2024) |
| Database | redb 5 (embedded key-value store) |
| Async runtime | Tokio 1.54 |
| HTTP / serialization | reqwest 0.13 / serde |

---

## Architecture

The backend follows a **Domain-Driven Design (DDD)** four-layer architecture with dependencies pointing strictly inward:

```mermaid
graph TD
    I[interfaces<br/>thin adapters] --> A[application<br/>use case orchestration]
    A --> D[domain<br/>entities / ports / repository traits]
    I --> Infra[infrastructure<br/>port & repository implementations]
    Infra -. implements ports .-> D
```

| Layer | Responsibility | Allowed dependencies |
|:---|:---|:---|
| `interfaces/` | Tauri command handlers: parameter mapping and port wiring only | application / infrastructure / domain |
| `application/` | Use case orchestration; `services/` split by bounded context | domain (ports only) |
| `domain/` | Entities, port traits, repository traits, error types; pure Rust | No framework dependencies |
| `infrastructure/` | redb persistence, command execution, HTTP, logging, notifications | domain (implements its traits) |

**Key mechanisms**

- **Ports** — `domain/ports.rs` defines `CommandRunner` / `QueryCachePort` / `Notifier` / `CancelHandle`, and `domain/logging.rs` defines `Logger`; implementations sit at the infrastructure edge and are injected by the command layer
- **Layering guard** — CI greps to enforce that `domain/` and `application/` never reference `infrastructure` or `tauri`
- **Structured errors** — `AppError` (Command / Timeout / BinaryNotFound / Parse / Config / Network) is serialized as `{ kind, message }` for the frontend
- **Concurrency safety** — Long tasks are serialized by `TaskState` and cancelled via event notification; poisoned locks recover with `unwrap_or_else(|e| e.into_inner())`
- **Scale** — 79 Tauri commands, 17 command modules, 11 use case services

---

## Project Structure

```text
rustverse/
├── src/                              # Frontend (Vue 3 + TypeScript)
│   ├── components/                   #   Reusable UI components (18)
│   ├── composables/                  #   Composable functions (18)
│   ├── views/                        #   Page components (16)
│   ├── locales/                      #   Locale bundles (zh-CN / en)
│   ├── router.ts                     #   Route config (13 routes)
│   ├── store.ts                      #   Pinia global store
│   └── main.ts                       #   App entry point
├── src-tauri/                        # Backend (Rust + Tauri 2)
│   ├── src/
│   │   ├── interfaces/               #   Interface layer: 17 command modules / 79 commands
│   │   ├── application/              #   Application layer: 11 services + persist/ platform storage
│   │   ├── domain/                   #   Domain layer: toolchain / mirror contexts, ports, repositories
│   │   ├── infrastructure/           #   Infrastructure: persistence(redb) / exec / config / http / logging
│   │   ├── startup.rs                #   Startup wiring (migrations / cleanup / tray)
│   │   ├── state.rs                  #   AppState
│   │   └── lib.rs · main.rs
│   └── tests/                        #   Rust integration tests (persistence)
├── tests/                            # Frontend tests
│   ├── unit/                         #   Unit tests (Vitest, 11 files)
│   ├── e2e/                          #   End-to-end tests (Playwright, 21 cases)
│   └── setup/                        #   Test setup & mocks
├── scripts/                          # Build & release scripts (version, icons, manifest, release)
├── docs/                             # Architecture, requirements, progress, localized docs
├── .github/workflows/                # CI: test / test-build / release
└── package.json
```

---

## Getting Started

### Prerequisites

| Dependency | Minimum version | Notes |
|:---|:---|:---|
| [Node.js](https://nodejs.org/) | ≥ 26 | Frontend runtime (see `.nvmrc`) |
| [pnpm](https://pnpm.io/) | ≥ 12 | Package manager (CI pins 12) |
| [Rust](https://rustup.rs/) | stable | Backend compilation |
| [rustup](https://rustup.rs/) | — | Runtime dependency (toolchain management) |
| [Tauri 2 prerequisites](https://tauri.app/start/prerequisites/) | — | Platform-specific build toolchains |

### Local Development

```sh
# Install dependencies
pnpm install

# Start the dev server (locale config and icon set are generated automatically; frontend port 1420)
pnpm tauri dev
```

---

## Commands

| Command | Description |
|:---|:---|
| `pnpm tauri dev` | Start dev server with hot reload |
| `pnpm tauri build` | Build desktop installer packages |
| `pnpm build:installer` | Build installers with the signing key injected from `.env` |
| `pnpm dev` | Start the frontend dev server only (Vite) |
| `pnpm build` | Type-check and build the frontend for production |
| `pnpm lint` | ESLint checks (including security rules) |
| `pnpm type-check` | TypeScript type checking |
| `pnpm test` | Frontend unit tests (Vitest) |
| `pnpm test:e2e` | End-to-end tests (Playwright) |
| `pnpm check` | Backend `cargo check` |
| `pnpm bump` | Synchronize version across all config files |
| `pnpm push-release` | Trigger the automated release flow |
| `pnpm generate-latest-json` | Generate the `latest.json` update manifest |

---

## Build & Distribution

```sh
pnpm tauri build
```

Artifacts are written to `src-tauri/target/release/bundle/`:

| Platform | Format |
|:---|:---|
| Windows | NSIS installer (`.exe`) with a Chinese/English language selector |
| macOS | `.dmg` / `.app` |
| Linux | `.deb` / `.AppImage` |

### Build Signing

Updater artifact signing is enabled by default (`bundle.createUpdaterArtifacts`). When no signing key is available locally:

```sh
# 1. Generate a signing key pair (verifies and re-syncs the public key if one exists)
node scripts/generate-signer-key.cjs

# 2. Build (the script loads TAURI_SIGNING_PRIVATE_KEY from .env automatically)
pnpm build:installer
```

`build:installer` is implemented by `scripts/build-installer.cjs`:

- Loads `TAURI_SIGNING_PRIVATE_KEY`, `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` and `TAURI_BUNDLER_TOOLS_GITHUB_MIRROR` from `.env` into the current process; variables already set in the environment win
- Fails fast with a hint to run `generate-signer-key.cjs` when the private key is missing
- Forwards any extra arguments to `tauri build`, e.g. `pnpm build:installer --no-bundle` or `pnpm build:installer --bundles nsis`
- Behind a slow/blocked GitHub connection, set the bundler mirror first:

  ```powershell
  $env:TAURI_BUNDLER_TOOLS_GITHUB_MIRROR = 'https://gh-proxy.com/https://github.com'
  pnpm build:installer
  ```

Alternatively, set `bundle.createUpdaterArtifacts` to `false` in `src-tauri/tauri.conf.json` and run `pnpm tauri build` to skip signing.

### Release Workflow

```sh
# Full release (version bump + build + signing)
node scripts/push-release.cjs [version]

# Dry run (no actual changes)
node scripts/push-release.cjs --dry-run

# Skip the version bump
node scripts/push-release.cjs --skip-bump
```

CI requires the GitHub Secret **`TAURI_SIGNING_PRIVATE_KEY`**. The `latest.json` manifest is published to GitHub Releases, and the client validates signatures through `tauri-plugin-updater` before installing.

---

## Testing & Quality

### Test Matrix

| Level | Tool | Coverage |
|:---|:---|:---|
| Frontend unit | Vitest | Views, state, composables (11 test files) |
| Backend unit | `cargo test` | Parsing, mirrors, notifications, settings, errors (126 tests) |
| Backend integration | `cargo test` | redb repository round-trips, notification pagination, reopen idempotency (9 tests) |
| End-to-end | Playwright | Toolchains, mirror switching, smoke flows (21 cases) |

```sh
# Frontend unit tests
pnpm test

# Backend unit + integration tests
cargo test --manifest-path src-tauri/Cargo.toml

# End-to-end tests
pnpm test:e2e
```

### Static Checks

```sh
pnpm lint          # ESLint (including eslint-plugin-security)
pnpm type-check    # TypeScript type checking
cargo fmt --manifest-path src-tauri/Cargo.toml --check
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings
```

### Continuous Integration

| Workflow | Contents |
|:---|:---|
| `test.yml` | Layering guard, ESLint, type check, Vitest; Rust side runs `cargo fmt` / `clippy -D warnings` / `cargo test` |
| `test-build.yml` | Full Tauri build verification (signing key injected) |
| `release.yml` | Release publishing and installer upload |

Dependency security: `pnpm-workspace.yaml` uses targeted `overrides` to resolve known advisories and enforces a minimum release age for dependencies.

---

## Data & Logs

The app uses a portable directory layout next to the executable:

```text
<exe_dir>/
├── data/          # rustverse_db.redb, locale config, installer cache
├── logs/          # Runtime logs
└── webview/       # WebView cache
```

Directories can be overridden in `config.toml` located beside the executable, with `$EXE_DIR` and `$HOME` variable expansion:

```toml
[paths]
data_dir = "$EXE_DIR/data"
log_dir  = "$EXE_DIR/logs"

[database]
db_type = "redb"
db_name = "rustverse_db"
```

---

## Changelog

See [CHANGES.md](../CHANGES.md), or visit [GitHub Releases](https://github.com/RyenLee/rust-verse/releases).

---

## Contributing

1. Fork the repository and create a feature branch from `main`
2. Before committing, pass `pnpm lint`, `pnpm type-check`, `pnpm test`, and `cargo clippy` locally
3. Keep new business logic in `application/services/`; command modules must stay thin adapters
4. Open a pull request describing the motivation and how the change was verified

---

## License

[MIT](../LICENSE)
