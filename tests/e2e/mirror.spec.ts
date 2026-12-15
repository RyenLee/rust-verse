import { expect, test } from '@playwright/test'
import { openApp } from './helpers/app'
import { getTauriCalls, installTauriMock, waitForTauriCall, type MockHandlers } from './helpers/tauri-mock'

// The first test after the vite dev server starts may wait out a cold start.
test.beforeEach(() => {
  test.setTimeout(150_000)
})

/** Handlers shared by every test: welcome-screen detection. */
function welcomeHandlers(): MockHandlers {
  return {
    refresh_process_path: { result: 'PATH refreshed' },
    check_env: {
      result: {
        rustup_installed: true,
        cargo_installed: true,
        rustup_error: null,
        cargo_error: null,
        cargo_home: 'C:\\Users\\user\\.cargo',
        rustup_home: 'C:\\Users\\user\\.rustup',
      },
    },
  }
}

/** Nearest rounded-xl container of the list item whose title contains `name`. */
function mirrorRow(page: import('@playwright/test').Page, name: string) {
  return page
    .locator('.item-title', { hasText: name })
    .locator('xpath=ancestor::div[contains(@class,"rounded-xl")][1]')
}

/** Value span of the section card that follows the given section title. */
function sectionValue(page: import('@playwright/test').Page, title: string) {
  return page
    .locator('h2.section-title', { hasText: title })
    .locator('xpath=following-sibling::div[1]//span')
    .first()
}

test.describe('Mirror management (crm)', () => {
  const MIRRORS = [
    {
      name: 'ustc',
      index: 'https://mirrors.ustc.edu.cn/crates.io-index/',
      mirror_type: 'sparse',
      is_current: false,
    },
    {
      name: 'tuna',
      index: 'https://mirrors.tuna.tsinghua.edu.cn/git/crates.io-index.git',
      mirror_type: 'sparse',
      is_current: false,
    },
    {
      name: 'rsproxy',
      index: 'https://rsproxy.cn/index/',
      mirror_type: 'git',
      is_current: false,
    },
  ]

  function baseHandlers(): MockHandlers {
    return {
      ...welcomeHandlers(),
      check_crm_installed: { result: true },
      crm_list: { result: MIRRORS },
      crm_current: { result: 'ustc' },
      crm_version: { result: '0.3.0' },
      crm_use: { result: null },
      reinit_terminal: {
        result: {
          success: true,
          tasks_killed: false,
          proxy_applied: '',
          env_refreshed: '',
          message: '',
        },
      },
    }
  }

  test('renders the mirror list and the current mirror', async ({ page }) => {
    await installTauriMock(page, baseHandlers())
    await openApp(page, '/mirrors')

    await expect(page.locator('.page-title')).toHaveText('Mirror Management')

    const listCall = await waitForTauriCall(page, 'crm_list')
    expect(listCall.args).toEqual({})

    // One row per mirror, current mirror shown in the status card
    await expect(page.locator('.item-title')).toHaveCount(3)
    await expect(sectionValue(page, 'Current Mirror')).toHaveText('ustc')

    // Type badges: two sparse mirrors, one git mirror
    await expect(page.getByText('sparse', { exact: true })).toHaveCount(2)
    await expect(page.getByText('git', { exact: true })).toHaveCount(1)

    // Only non-current mirrors offer the switch action
    await expect(page.locator('button[title="Switch"]')).toHaveCount(2)
    await expect(mirrorRow(page, 'ustc').locator('button[title="Switch"]')).toHaveCount(0)
  })

  test('switching a mirror invokes crm_use and updates the UI', async ({ page }) => {
    await installTauriMock(page, baseHandlers())
    await openApp(page, '/mirrors')

    await mirrorRow(page, 'tuna').locator('button[title="Switch"]').click()

    const call = await waitForTauriCall(page, 'crm_use')
    expect(call.args).toEqual({ name: 'tuna' })

    // Success toast and updated state
    await expect(page.getByText('Switched to tuna mirror')).toBeVisible()
    await expect(sectionValue(page, 'Current Mirror')).toHaveText('tuna')

    // The switched mirror becomes current, the previous one can be switched again
    await expect(mirrorRow(page, 'tuna')).toContainText('tuna ✅')
    await expect(mirrorRow(page, 'tuna').locator('button[title="Switch"]')).toHaveCount(0)
    await expect(mirrorRow(page, 'ustc').locator('button[title="Switch"]')).toBeVisible()
  })

  test('a failed switch shows an error toast and keeps the current mirror', async ({ page }) => {
    await installTauriMock(page, {
      ...baseHandlers(),
      crm_use: { error: 'connection refused' },
    })
    await openApp(page, '/mirrors')

    await mirrorRow(page, 'tuna').locator('button[title="Switch"]').click()

    const call = await waitForTauriCall(page, 'crm_use')
    expect(call.args).toEqual({ name: 'tuna' })

    await expect(page.getByText('Switch failed: connection refused')).toBeVisible()

    // State is untouched: same current mirror, switch action still available
    await expect(sectionValue(page, 'Current Mirror')).toHaveText('ustc')
    await expect(mirrorRow(page, 'tuna').locator('button[title="Switch"]')).toBeVisible()
  })

  test('shows the install guide when crm is not installed', async ({ page }) => {
    await installTauriMock(page, {
      ...welcomeHandlers(),
      check_crm_installed: { error: 'crm not installed' },
    })
    await openApp(page, '/mirrors')

    await expect(page.getByRole('button', { name: 'Enable Mirror Management' })).toBeVisible()
    await expect(page.locator('.item-title')).toHaveCount(0)
  })

  test('shows an empty state when no mirrors are reported', async ({ page }) => {
    await installTauriMock(page, {
      ...baseHandlers(),
      crm_list: { result: [] },
      crm_current: { result: '' },
    })
    await openApp(page, '/mirrors')

    await expect(page.getByText('No mirrors available')).toBeVisible()
    await expect(sectionValue(page, 'Current Mirror')).toHaveText('Official Default')
  })
})

test.describe('Rustup mirror sources', () => {
  const RSPROXY = {
    id: 'rsproxy',
    name: 'rsproxy',
    dist_server: 'https://rsproxy.cn',
    update_root: 'https://rsproxy.cn/rustup',
    is_builtin: true,
  }
  const CUSTOM = {
    id: 'custom-1',
    name: 'custom-mirror',
    dist_server: 'https://mirror.example.com',
    update_root: 'https://mirror.example.com/rustup',
    is_builtin: false,
  }

  function baseHandlers(): MockHandlers {
    return {
      ...welcomeHandlers(),
      list_rustup_mirror_sources: { result: [RSPROXY, CUSTOM] },
      // Not configured yet: both env vars come back empty
      get_env_var: { result: { name: 'RUSTUP_DIST_SERVER', value: '', is_set: false } },
      set_env_var: { result: null },
      remove_env_var: { result: null },
      reinit_terminal: {
        result: {
          success: true,
          tasks_killed: false,
          proxy_applied: '',
          env_refreshed: '',
          message: '',
        },
      },
    }
  }

  function sourceRow(page: import('@playwright/test').Page, displayName: string) {
    return page.locator('tbody tr').filter({ hasText: displayName })
  }

  test('renders the source table with built-in and custom badges', async ({ page }) => {
    await installTauriMock(page, baseHandlers())
    await openApp(page, '/rustup-mirror')

    await expect(page.locator('.page-title')).toHaveText('Mirror Acceleration')

    const listCall = await waitForTauriCall(page, 'list_rustup_mirror_sources')
    expect(listCall.args).toEqual({})

    await expect(page.locator('tbody tr')).toHaveCount(2)
    await expect(page.getByText('ByteDance (RsProxy)', { exact: true })).toBeVisible()
    await expect(page.getByText('Built-in', { exact: true })).toBeVisible()
    await expect(page.getByText('Custom', { exact: true })).toBeVisible()

    // Nothing configured yet — both sections show the not-set placeholder
    await expect(page.getByText('Not set (using official source)')).toHaveCount(2)
  })

  test('switching a source writes both rustup mirror env vars', async ({ page }) => {
    await installTauriMock(page, baseHandlers())
    await openApp(page, '/rustup-mirror')

    await sourceRow(page, 'ByteDance (RsProxy)').locator('button[title="Switch"]').click()

    // Both env vars are persisted with the source's URLs
    await page.waitForFunction(
      () =>
        (window.__TAURI_MOCK_CALLS__ ?? []).filter(call => call.cmd === 'set_env_var').length >= 2
    )
    const envCalls = await getTauriCalls(page, 'set_env_var')
    expect(envCalls.map(call => call.args)).toEqual([
      { name: 'RUSTUP_DIST_SERVER', value: 'https://rsproxy.cn' },
      { name: 'RUSTUP_UPDATE_ROOT', value: 'https://rsproxy.cn/rustup' },
    ])

    // Success toast, current values updated, row becomes the active one
    await expect(page.getByText('Switched to ByteDance (RsProxy) mirror')).toBeVisible()
    await expect(sectionValue(page, 'Current RUSTUP_DIST_SERVER')).toHaveText('https://rsproxy.cn')
    await expect(sectionValue(page, 'Current RUSTUP_UPDATE_ROOT')).toHaveText(
      'https://rsproxy.cn/rustup'
    )
    await expect(sourceRow(page, 'ByteDance (RsProxy)').locator('button[title="Switch"]')).toHaveCount(0)
    await expect(sourceRow(page, 'custom-mirror').locator('button[title="Switch"]')).toBeVisible()
  })

  test('a failed switch shows an error toast and keeps the configuration', async ({ page }) => {
    await installTauriMock(page, {
      ...baseHandlers(),
      set_env_var: { error: 'permission denied' },
    })
    await openApp(page, '/rustup-mirror')

    await sourceRow(page, 'ByteDance (RsProxy)').locator('button[title="Switch"]').click()

    await expect(page.getByText('Switch failed: permission denied')).toBeVisible()

    // Configuration untouched, switch action still available
    await expect(page.getByText('Not set (using official source)')).toHaveCount(2)
    await expect(
      sourceRow(page, 'ByteDance (RsProxy)').locator('button[title="Switch"]')
    ).toBeVisible()
  })

  test('restore default removes both rustup mirror env vars', async ({ page }) => {
    await installTauriMock(page, baseHandlers())
    await openApp(page, '/rustup-mirror')

    await page.getByRole('button', { name: 'Restore Default' }).click()

    await page.waitForFunction(
      () =>
        (window.__TAURI_MOCK_CALLS__ ?? []).filter(call => call.cmd === 'remove_env_var').length >= 2
    )
    const removeCalls = await getTauriCalls(page, 'remove_env_var')
    expect(removeCalls.map(call => call.args)).toEqual([
      { name: 'RUSTUP_DIST_SERVER' },
      { name: 'RUSTUP_UPDATE_ROOT' },
    ])

    await expect(page.getByText('Restored to official default source')).toBeVisible()
  })
})
