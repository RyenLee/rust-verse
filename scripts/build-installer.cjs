#!/usr/bin/env node

/**
 * Build the Tauri installer with the updater signing key injected from .env.
 *
 * Usage:
 *   node scripts/build-installer.cjs                 # Build installer (nsis + updater artifacts)
 *   node scripts/build-installer.cjs --no-bundle     # Build the executable only
 *   node scripts/build-installer.cjs --bundles nsis  # Forward any extra flags to `tauri build`
 *
 * Environment variables loaded from .env (existing process env wins):
 *   TAURI_SIGNING_PRIVATE_KEY
 *   TAURI_SIGNING_PRIVATE_KEY_PASSWORD
 *   TAURI_BUNDLER_TOOLS_GITHUB_MIRROR
 */

const { spawnSync } = require('child_process')
const fs = require('fs')
const path = require('path')

const PROJECT_ROOT = path.join(__dirname, '..')
const ENV_PATH = path.join(PROJECT_ROOT, '.env')

const REQUIRED_KEY = 'TAURI_SIGNING_PRIVATE_KEY'
const OPTIONAL_KEYS = [
  'TAURI_SIGNING_PRIVATE_KEY_PASSWORD',
  'TAURI_BUNDLER_TOOLS_GITHUB_MIRROR'
]

function parseEnvFile(content) {
  const result = {}
  for (const rawLine of content.split(/\r?\n/)) {
    const line = rawLine.trim()
    if (!line || line.startsWith('#')) continue

    const separator = line.indexOf('=')
    if (separator <= 0) continue

    const key = line.slice(0, separator).trim()
    let value = line.slice(separator + 1).trim()
    if (
      (value.startsWith('"') && value.endsWith('"')) ||
      (value.startsWith("'") && value.endsWith("'"))
    ) {
      value = value.slice(1, -1)
    }
    result[key] = value
  }
  return result
}

function loadEnv() {
  if (!fs.existsSync(ENV_PATH)) {
    console.error(`Missing ${path.relative(PROJECT_ROOT, ENV_PATH)}.`)
    console.error('Run `node scripts/generate-signer-key.cjs` first.')
    process.exit(1)
  }

  const env = parseEnvFile(fs.readFileSync(ENV_PATH, 'utf8'))

  if (!env[REQUIRED_KEY]) {
    console.error(`${REQUIRED_KEY} not found in .env.`)
    console.error('Run `node scripts/generate-signer-key.cjs` first.')
    process.exit(1)
  }

  for (const key of [REQUIRED_KEY, ...OPTIONAL_KEYS]) {
    if (env[key] && !process.env[key]) {
      process.env[key] = env[key]
    }
  }

  console.log(`Loaded ${REQUIRED_KEY} from .env`)
  if (process.env.TAURI_BUNDLER_TOOLS_GITHUB_MIRROR) {
    console.log(`Using bundler mirror: ${process.env.TAURI_BUNDLER_TOOLS_GITHUB_MIRROR}`)
  }
}

function runVersionSync() {
  // 从 config.toml [app].version 同步 package.json / tauri.conf.json / Cargo.toml，
  // 避免直接调用 `tauri build` 绕过 package.json 的 tauri 脚本导致安装包版本陈旧。
  const result = spawnSync(
    process.execPath,
    [path.join(PROJECT_ROOT, 'scripts', 'bump-version.cjs')],
    {
      cwd: PROJECT_ROOT,
      stdio: 'inherit'
    }
  )

  if (result.error) {
    console.error(`Failed to run bump-version: ${result.error.message}`)
    process.exit(1)
  }
  if (result.status !== 0) {
    console.error('Version sync failed (scripts/bump-version.cjs)')
    process.exit(result.status ?? 1)
  }
}

function runBuild(extraArgs) {
  const result = spawnSync('pnpm', ['exec', 'tauri', 'build', ...extraArgs], {
    cwd: PROJECT_ROOT,
    stdio: 'inherit',
    shell: process.platform === 'win32'
  })

  if (result.error) {
    console.error(`Failed to start tauri build: ${result.error.message}`)
    process.exit(1)
  }

  process.exit(result.status ?? 1)
}

loadEnv()
runVersionSync()
runBuild(process.argv.slice(2))
