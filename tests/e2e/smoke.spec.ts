import { expect, test } from '@playwright/test'
import { openApp } from './helpers/app'
import { installTauriMock, type MockHandlers } from './helpers/tauri-mock'

// The first test after the vite dev server starts may wait out a cold start.
test.beforeEach(() => {
  test.setTimeout(150_000)
})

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
    list_toolchains: {
      result: [
        {
          name: 'stable-x86_64-pc-windows-msvc',
          display_name: 'stable',
          channel: 'stable',
          is_default: true,
          is_active: true,
        },
      ],
    },
  }
}

test.describe('Smoke Tests', () => {
  test('app loads and shows dashboard', async ({ page }) => {
    await installTauriMock(page, baseHandlers())
    await openApp(page, '/')

    await expect(page).toHaveURL(/#\/$/)
    await expect(page.locator('.page-title')).toHaveText('Dashboard')
    // Sidebar brand — the old "Rust Manager" copy no longer exists
    await expect(page.locator('nav h1')).toHaveText('RustVerse')
    // Dashboard stats come from the mocked toolchain list
    await expect(page.getByText('stable-x86_64-pc-windows-msvc')).toBeVisible()
  })

  test('sidebar navigation is visible', async ({ page }) => {
    await installTauriMock(page, baseHandlers())
    await openApp(page, '/')

    const nav = page.locator('nav')
    await expect(nav).toBeVisible()
    await expect(nav.getByRole('link', { name: 'Toolchains', exact: true })).toBeVisible()
    await expect(nav.getByRole('link', { name: 'Components', exact: true })).toBeVisible()
    await expect(nav.getByRole('link', { name: 'Targets', exact: true })).toBeVisible()
    await expect(nav.getByRole('link', { name: 'Directory Overrides', exact: true })).toBeVisible()
    await expect(nav.getByRole('link', { name: 'Cargo Plugins', exact: true })).toBeVisible()
  })

  // Sidebar links are hash hrefs (vue-router hash mode), titles live in .page-title
  const PAGES: Array<[string, string]> = [
    ['toolchains', 'Toolchains'],
    ['plugins', 'Cargo Plugins'],
    ['components', 'Components'],
    ['targets', 'Targets'],
    ['overrides', 'Directory Overrides'],
  ]

  for (const [label, title] of PAGES) {
    test(`navigate to ${label} page`, async ({ page }) => {
      const path = `/${label}`
      await installTauriMock(page, baseHandlers())
      await openApp(page, path)

      // The sidebar entry carries the hash href
      await expect(page.locator(`nav a[href="#${path}"]`)).toHaveAttribute('href', `#${path}`)
      await expect(page).toHaveURL(new RegExp(`#${path}$`))
      await expect(page.locator('.page-title')).toHaveText(title)
    })
  }
})
