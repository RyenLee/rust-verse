'use strict'

/**
 * Shared release-tooling helpers for bump-version, push-release and
 * generate-latest-json. Extracted to remove the duplicated version and
 * changelog parsing that previously lived in each script.
 *
 * All paths resolve from process.cwd(), matching the original
 * per-script implementations (scripts are invoked from the project root
 * via package.json / CI).
 */

const fs = require('fs')
const path = require('path')

/**
 * Parse app.version from TOML content using section-aware scanning.
 * Returns null when the [app] section or its version key is missing.
 */
function findAppVersion(content) {
  const lines = content.split('\n')
  let inAppSection = false

  for (const line of lines) {
    const trimmed = line.trim()

    // Detect section start: [app], [app.key], [locale] ...
    if (trimmed.startsWith('[') && trimmed.endsWith(']')) {
      const section = trimmed.slice(1, -1).split('.')[0]
      inAppSection = section === 'app'
      continue
    }

    if (inAppSection) {
      // Exit on next top-level section
      if (trimmed.startsWith('[')) break

      const match = trimmed.match(/^version\s*=\s*"([^"]*)"/)
      if (match) return match[1]
    }
  }

  return null
}

/**
 * Replace app.version inside the [app] section, leaving other sections untouched.
 * Returns the original content when no app.version line exists.
 */
function replaceAppVersion(content, version) {
  const lines = content.split('\n')
  let inAppSection = false

  for (let i = 0; i < lines.length; i++) {
    const trimmed = lines[i].trim()

    if (trimmed.startsWith('[') && trimmed.endsWith(']')) {
      const section = trimmed.slice(1, -1).split('.')[0]
      inAppSection = section === 'app'
      continue
    }

    if (inAppSection) {
      if (trimmed.startsWith('[')) break
      if (/^version\s*=\s*"[^"]*"/.test(trimmed)) {
        lines[i] = lines[i].replace(/^(\s*version\s*=\s*)"[^"]*"/, `$1"${version}"`)
        return lines.join('\n')
      }
    }
  }

  return content
}

/**
 * Read the canonical version from src-tauri/config.toml [app].
 * This is the canonical version source; exits the process when it
 * cannot be determined (same contract as the original bump-version
 * implementation).
 */
function readCanonicalVersion() {
  const configTomlPath = path.join(process.cwd(), 'src-tauri', 'config.toml')
  let content
  try {
    content = fs.readFileSync(configTomlPath, 'utf8')
  } catch (error) {
    if (error.code === 'ENOENT') {
      console.error('Error: src-tauri/config.toml not found')
      process.exit(1)
    }
    throw error
  }

  const version = findAppVersion(content)
  if (!version) {
    console.error('Error: Could not find app.version in src-tauri/config.toml')
    process.exit(1)
  }

  return version
}

/**
 * Best-effort version read: config.toml [app].version first (canonical),
 * package.json as fallback.
 */
function readVersion() {
  try {
    const content = fs.readFileSync(
      path.join(process.cwd(), 'src-tauri', 'config.toml'),
      'utf8'
    )
    const version = findAppVersion(content)
    if (version) return version
  } catch {
    // fall through to package.json
  }

  const pkgPath = path.join(process.cwd(), 'package.json')
  const pkg = JSON.parse(fs.readFileSync(pkgPath, 'utf8'))
  return pkg.version
}

/**
 * Extract the release-notes block for `version` from CHANGES.md.
 * Matches the Keep a Changelog `## [<version>]` heading; returns a
 * generic fallback when the entry is missing or CHANGES.md is absent.
 */
function readReleaseNotes(version) {
  const changesPath = path.join(process.cwd(), 'CHANGES.md')
  try {
    const content = fs.readFileSync(changesPath, 'utf8')
    const lines = content.split('\n')
    const result = []
    let inVersion = false

    for (const line of lines) {
      if (line.match(/^## \[.*\]/)) {
        if (inVersion) break
        if (line.includes(`[${version}]`)) {
          inVersion = true
          continue
        }
      }
      if (inVersion) {
        result.push(line)
      }
    }

    const notes = result.join('\n').trim()
    return notes || `Release v${version}`
  } catch {
    return `Release v${version}`
  }
}

module.exports = {
  findAppVersion,
  replaceAppVersion,
  readCanonicalVersion,
  readVersion,
  readReleaseNotes
}
