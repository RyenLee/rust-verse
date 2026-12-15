import { expect, test } from '@playwright/test'
import { openApp } from './helpers/app'
import { installTauriMock, waitForTauriCall, type MockHandlers } from './helpers/tauri-mock'

const STABLE = 'stable-x86_64-pc-windows-msvc'
const NIGHTLY = 'nightly-x86_64-pc-windows-msvc'

// The first test after the vite dev server starts may wait out a cold start.
test.beforeEach(() => {
  test.setTimeout(150_000)
})

const TOOLCHAINS = [
  { name: STABLE, display_name: 'stable', channel: 'stable', is_default: true, is_active: true },
  { name: NIGHTLY, display_name: 'nightly', channel: 'nightly', is_default: false, is_active: false },
]

/** Handlers shared by every test: welcome-screen detection + toolchain list. */
function baseHandlers(): MockHandlers {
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
    list_toolchains: { result: TOOLCHAINS },
    set_default_toolchain: { result: null },
    uninstall_toolchain: { result: null },
    install_toolchain: { result: null },
  }
}

/** Nearest card (rounded-xl container) holding the toolchain with this name. */
function cardByName(page: import('@playwright/test').Page, name: string) {
  return page
    .locator('h3', { hasText: name })
    .locator('xpath=ancestor::div[contains(@class,"rounded-xl")][1]')
}

test.describe('Toolchain list', () => {
  test('renders toolchains with a default badge and per-card actions', async ({ page }) => {
    await installTauriMock(page, baseHandlers())
    await openApp(page, '/toolchains')

    await expect(page.locator('.page-title')).toHaveText('Toolchains')

    // The list is queried with the rustup binary path
    const listCall = await waitForTauriCall(page, 'list_toolchains')
    expect(listCall.args).toEqual({ rustupPath: 'rustup' })

    // One card per toolchain
    await expect(page.locator('h3')).toHaveCount(2)

    const stable = cardByName(page, STABLE)
    const nightly = cardByName(page, NIGHTLY)

    // Default toolchain carries the badge and hides the action buttons
    await expect(stable.locator('.badge-default')).toHaveText('default')
    await expect(stable.getByRole('button', { name: 'Set Default' })).toHaveCount(0)
    await expect(stable.getByRole('button', { name: 'Uninstall' })).toHaveCount(0)

    // Non-default toolchain offers set-default / uninstall
    await expect(nightly.getByRole('button', { name: 'Set Default' })).toBeVisible()
    await expect(nightly.getByRole('button', { name: 'Uninstall' })).toBeVisible()
  })

  test('shows the empty state when list_toolchains fails', async ({ page }) => {
    await installTauriMock(page, {
      ...baseHandlers(),
      list_toolchains: { error: 'rustup not found' },
    })
    await openApp(page, '/toolchains')

    await expect(page.locator('.page-title')).toHaveText('Toolchains')
    // Known UX debt (useToolchainOptions swallows the error): the page cannot
    // distinguish "no toolchains" from "query failed" and shows the empty state.
    // TODO(product): surface an error toast; when that lands this assertion
    // must switch to the error message (this test would then be a reverse gate).
    await expect(page.getByText('No toolchains installed.')).toBeVisible()
  })

  test('set default invokes set_default_toolchain with the selected name', async ({ page }) => {
    await installTauriMock(page, baseHandlers())
    await openApp(page, '/toolchains')

    await cardByName(page, NIGHTLY).getByRole('button', { name: 'Set Default' }).click()

    const call = await waitForTauriCall(page, 'set_default_toolchain')
    expect(call.args).toEqual({ rustupPath: 'rustup', name: NIGHTLY })
  })

  test('uninstall requires confirmation and invokes uninstall_toolchain', async ({ page }) => {
    await installTauriMock(page, baseHandlers())
    await openApp(page, '/toolchains')

    await cardByName(page, NIGHTLY).getByRole('button', { name: 'Uninstall' }).click()

    // Confirmation dialog mentions the toolchain
    const dialogTitle = page.getByRole('heading', { name: 'Confirm Uninstall' })
    await expect(dialogTitle).toBeVisible()
    await expect(page.getByText(`Remove toolchain ${NIGHTLY}?`)).toBeVisible()

    // Confirm via the dialog's own button (h2 -> card -> buttons)
    await dialogTitle.locator('xpath=..').getByRole('button', { name: 'Uninstall' }).click()

    const call = await waitForTauriCall(page, 'uninstall_toolchain')
    expect(call.args).toEqual({ rustupPath: 'rustup', name: NIGHTLY })

    await expect(page.getByText(`Toolchain ${NIGHTLY} has been uninstalled`)).toBeVisible()
  })

  test('install panel invokes install_toolchain with the selected channel', async ({ page }) => {
    await installTauriMock(page, baseHandlers())
    await openApp(page, '/toolchains')

    await page.getByRole('button', { name: 'Install', exact: true }).click()

    const panelTitle = page.getByRole('heading', { name: 'Install Toolchain' })
    await expect(panelTitle).toBeVisible()

    // Stable channel is pre-selected; confirm via the panel footer
    await panelTitle
      .locator('xpath=../..')
      .getByRole('button', { name: 'Install', exact: true })
      .click()

    const call = await waitForTauriCall(page, 'install_toolchain')
    expect(call.args).toEqual({ rustupPath: 'rustup', channel: 'stable', version: null, date: null })

    // Progress dialog reports success for the raw channel value
    await expect(page.getByText('stable installed successfully')).toBeVisible()
  })
})
