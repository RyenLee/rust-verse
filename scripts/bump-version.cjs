#!/usr/bin/env node

const fs = require('fs').promises
const path = require('path')
const { findAppVersion, readCanonicalVersion, replaceAppVersion } = require('./lib/release-info.cjs')

async function bumpVersion() {
  const version = process.argv[2]

  if (version) {
    // If a version argument is provided, update config.toml [app].version first
    const configTomlPath = path.join(process.cwd(), 'src-tauri', 'config.toml')
    let configContent = await fs.readFile(configTomlPath, 'utf8')

    // Replace version in [app] section only (section-aware, avoids touching other tables)
    const updatedContent = replaceAppVersion(configContent, version)
    if (findAppVersion(updatedContent) !== version) {
      console.error('Error: Could not update app.version in src-tauri/config.toml')
      process.exit(1)
    }
    await fs.writeFile(configTomlPath, updatedContent)
    console.log(`Updated config.toml [app].version to ${version}`)
  }

  // Read the canonical version from config.toml
  const canonicalVersion = readCanonicalVersion()
  console.log(`Canonical version from config.toml: ${canonicalVersion}`)

  // Function to update file if it exists
  async function updateFile(filename, searchPattern, replacement, extractPattern) {
    const filePath = path.join(process.cwd(), filename)
    let fileContent
    try {
      fileContent = await fs.readFile(filePath, 'utf8')
    } catch (error) {
      if (error.code === 'ENOENT') {
        console.log(`Warning: ${filename} not found`)
        return
      }
      throw error
    }

    const updatedContent = fileContent.replace(searchPattern, replacement)
    const actualVersion = updatedContent.match(extractPattern)?.[1]
    if (actualVersion !== canonicalVersion) {
      throw new Error(
        `Failed to update ${filename}: expected ${canonicalVersion}, got ${actualVersion ?? 'none'}`
      )
    }

    await fs.writeFile(filePath, updatedContent)
    console.log(`Updated ${filename} version to ${canonicalVersion}`)
  }

  // Update package.json
  await updateFile(
    'package.json',
    /"version":\s*"[^"]*"/,
    `"version": "${canonicalVersion}"`,
    /"version":\s*"([^"]*)"/
  )

  // Update src-tauri/tauri.conf.json
  await updateFile(
    'src-tauri/tauri.conf.json',
    /"version":\s*"[^"]*"/,
    `"version": "${canonicalVersion}"`,
    /"version":\s*"([^"]*)"/
  )

  // Update src-tauri/Cargo.toml
  await updateFile(
    'src-tauri/Cargo.toml',
    /^version\s*=\s*"[^"]*"/m,
    `version = "${canonicalVersion}"`,
    /^version\s*=\s*"([^"]*)"/m
  )

  console.log(`\nAll files synced to version ${canonicalVersion}`)
}

bumpVersion().catch((error) => {
  console.error(error.message)
  process.exit(1)
})