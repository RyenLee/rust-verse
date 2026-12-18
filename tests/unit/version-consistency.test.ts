/// <reference types="vite/client" />
import { describe, expect, it } from 'vitest'
import configToml from '../../src-tauri/config.toml?raw'
import packageJsonRaw from '../../package.json?raw'
import tauriConfRaw from '../../src-tauri/tauri.conf.json?raw'
import cargoToml from '../../src-tauri/Cargo.toml?raw'

const SEMVER = /^\d+\.\d+\.\d+$/

function parseConfigTomlAppVersion(content: string): string | null {
  const lines = content.split('\n')
  let inAppSection = false
  for (const line of lines) {
    const trimmed = line.trim()
    if (trimmed.startsWith('[') && trimmed.endsWith(']')) {
      inAppSection = trimmed.slice(1, -1).split('.')[0] === 'app'
      continue
    }
    if (inAppSection) {
      if (trimmed.startsWith('[')) break
      const match = trimmed.match(/^version\s*=\s*"([^"]*)"/)
      if (match) return match[1]
    }
  }
  return null
}

describe('release version consistency', () => {
  it('keeps all build-time version sources in sync', () => {
    const configVersion = parseConfigTomlAppVersion(configToml)
    const packageVersion = (JSON.parse(packageJsonRaw) as { version: string }).version
    const tauriConfVersion = (JSON.parse(tauriConfRaw) as { version: string }).version
    const cargoVersion = cargoToml.match(/^version\s*=\s*"([^"]+)"/m)?.[1]

    expect(configVersion).toMatch(SEMVER)
    expect(packageVersion).toBe(configVersion)
    expect(tauriConfVersion).toBe(configVersion)
    expect(cargoVersion).toBe(configVersion)
  })
})
