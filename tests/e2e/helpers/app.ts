import type { Page } from '@playwright/test'

/**
 * Opens the app at the given hash route and gets it into the main layout.
 *
 * The app boots into splash → welcome → main. The welcome screen runs an
 * environment detection step (requires mocked `check_env` + `refresh_process_path`)
 * and always routes to the dashboard on "Enter", so the requested page is
 * then reached by clicking the sidebar link.
 *
 * The very first test after the vite dev server starts can hit cold-start
 * reloads (dependency optimization aborts navigations, stalled responses,
 * lazy route import failures), so this helper converges in a loop: re-issue
 * the navigation when the document commits but the app never mounts (but no
 * more often than every 30s, so an in-flight first load is not aborted),
 * walk through the welcome flow again after a reload, and verify the final
 * hash. Callers should raise the test timeout (e.g. `test.setTimeout(150_000)`).
 *
 * Must be called after installTauriMock().
 */
export async function openApp(page: Page, route: string): Promise<void> {
  const path = route.startsWith('/') ? route : `/${route}`
  const url = `/#${path}`
  const deadline = Date.now() + 120_000

  const nav = page.locator('nav').first()
  const detect = page.getByRole('button', { name: 'Detect Environment' })
  const enter = page.getByRole('button', { name: 'Enter', exact: true })

  let lastKick = Date.now()

  while (true) {
    // Cold-start reloads can abort the initial navigation entirely.
    if (!page.url().includes('#')) {
      // Wait only for the commit: the vite dev server may trigger full reloads
      // while optimizing dependencies, which aborts the load event. The init
      // script survives reloads and the loop below handles readiness.
      await page.goto(url, { waitUntil: 'commit', timeout: 15_000 }).catch(() => {})
      lastKick = Date.now()
    }

    let acted = false

    // Welcome screen: run detection, then enter the main layout.
    if (await detect.isVisible().catch(() => false)) {
      acted = true
      lastKick = Date.now()
      await detect.click({ timeout: 5_000 }).catch(() => {})
    } else if (await enter.isVisible().catch(() => false)) {
      acted = true
      lastKick = Date.now()
      await enter.click({ timeout: 5_000 }).catch(() => {})
    } else if (await nav.isVisible().catch(() => false)) {
      acted = true
      lastKick = Date.now()
      // Main layout: "Enter" always lands on the dashboard — use the sidebar.
      // A reload during the lazy route import aborts the navigation, so
      // verify the hash and retry.
      await page.click(`a[href="#${path}"]`, { timeout: 5_000 }).catch(() => {})
      const reached = await page
        .waitForFunction(expected => location.hash === expected, `#${path}`, { timeout: 3_000 })
        .then(() => true)
        .catch(() => false)
      if (reached) {
        return
      }
    }

    // The document committed but the app has not mounted for a while (cold
    // dev server can be slow or briefly wedged): re-issue the navigation
    // sparingly — aborting an in-flight first load every few seconds would
    // keep restarting the transform burst and prevent the app from booting.
    if (!acted && Date.now() - lastKick > 30_000) {
      await page.goto(url, { waitUntil: 'commit', timeout: 15_000 }).catch(() => {})
      lastKick = Date.now()
    }

    if (Date.now() > deadline) {
      throw new Error(`openApp: timed out reaching route "${path}" (url: ${page.url()})`)
    }
    await page.waitForTimeout(400)
  }
}
