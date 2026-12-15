#!/usr/bin/env node

const fs = require('fs').promises
const path = require('path')
const { readCanonicalVersion } = require('./lib/release-info.cjs')

async function bumpVersion() {
  const version = process.argv[2]

  if (version) {
    // If a version argument is provided, update config.toml [app].version first
    const configTomlPath = path.join(process.cwd(), 'src-tauri', 'config.toml')
    let configContent = await fs.readFile(configTomlPath, 'utf8')

    // Replace version in [app] section
    configContent = configContent.replace(
      /^(version\s*=\s*)"[^"]*"/m,
      `$1"${version}"`
    )
    await fs.writeFile(configTomlPath, configContent)
    console.log(`Updated config.toml [app].version to ${version}`)
  }

  // Read the canonical version from config.toml
  const canonicalVersion = readCanonicalVersion()
  console.log(`Canonical version from config.toml: ${canonicalVersion}`)

  // Function to update file if it exists
  async function updateFile(filename, searchPattern, replacement) {
    try {
      const filePath = path.join(process.cwd(), filename)
      const fileContent = await fs.readFile(filePath, 'utf8')

      const updatedContent = fileContent.replace(searchPattern, replacement)

      await fs.writeFile(filePath, updatedContent)
      console.log(`Updated ${filename} version to ${canonicalVersion}`)
    } catch (error) {
      if (error.code === 'ENOENT') {
        console.log(`Warning: ${filename} not found`)
      } else {
        console.error(`Error updating ${filename}:`, error.message)
      }
    }
  }

  // Update package.json
  await updateFile(
    'package.json',
    /"version":\s*"[^"]*"/,
    `"version": "${canonicalVersion}"`
  )

  // Update src-tauri/tauri.conf.json
  await updateFile(
    'src-tauri/tauri.conf.json',
    /"version":\s*"[^"]*"/,
    `"version": "${canonicalVersion}"`
  )

  // Update src-tauri/Cargo.toml
  await updateFile(
    'src-tauri/Cargo.toml',
    /^version\s*=\s*"[^"]*"/m,
    `version = "${canonicalVersion}"`
  )

  console.log(`\nAll files synced to version ${canonicalVersion}`)
}

bumpVersion().catch(console.error)