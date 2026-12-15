import type { Page } from '@playwright/test'

/**
 * Mock response for a single Tauri command.
 * When `error` is set the command rejects with that message,
 * otherwise it resolves with `result` (or null when `result` is omitted).
 */
export interface MockCommand {
  result?: unknown
  error?: string
}

export type MockHandlers = Record<string, MockCommand>

export interface RecordedCall {
  cmd: string
  args: Record<string, unknown>
}

declare global {
  interface Window {
    /** Every invoke() performed by the injected mock, in call order. */
    __TAURI_MOCK_CALLS__?: RecordedCall[]
    __TAURI_INTERNALS__?: Record<string, unknown>
    __TAURI_EVENT_PLUGIN_INTERNALS__?: {
      unregisterListener: (event: string, eventId: number) => void
    }
  }
}

/**
 * Injects a `window.__TAURI_INTERNALS__` mock before any page script runs.
 *
 * - `invoke(cmd, args)` records the call, then resolves/rejects per `handlers`.
 * - Commands without a handler reject, mirroring a missing Tauri runtime, so
 *   production code follows its real error paths.
 * - `plugin:event|listen` is answered automatically (needed by
 *   `@tauri-apps/api/event` listen()) as are other `plugin:event|*` commands.
 * - `transformCallback` / `unregisterCallback` keep callback plumbing working.
 *
 * Must be called before `page.goto()`.
 */
export async function installTauriMock(page: Page, handlers: MockHandlers = {}): Promise<void> {
  await page.addInitScript(mock => {
    const calls: Array<{ cmd: string; args: Record<string, unknown> }> = []
    const callbacks = new Map<number, (...args: unknown[]) => unknown>()
    let nextCallbackId = 1
    let nextEventId = 1

    window.__TAURI_MOCK_CALLS__ = calls

    window.__TAURI_INTERNALS__ = {
      invoke: async (cmd: string, args: Record<string, unknown> = {}) => {
        calls.push({ cmd, args })
        const handler = mock[cmd]
        if (handler) {
          if (handler.error !== undefined) {
            throw new Error(handler.error)
          }
          return 'result' in handler ? handler.result : null
        }
        // Keep @tauri-apps/api/event listen()/unlisten() working.
        if (cmd === 'plugin:event|listen') {
          return nextEventId++
        }
        if (cmd.startsWith('plugin:event|')) {
          return null
        }
        // No handler registered: behave like the real runtime is absent.
        throw new Error(`tauri mock: no handler for command "${cmd}"`)
      },
      transformCallback: (cb: (...args: unknown[]) => unknown) => {
        const id = nextCallbackId++
        callbacks.set(id, cb)
        return id
      },
      unregisterCallback: (id: number) => {
        callbacks.delete(id)
      },
    }

    window.__TAURI_EVENT_PLUGIN_INTERNALS__ = {
      unregisterListener: () => {},
    }
  }, handlers)
}

/** Returns all recorded invoke() calls (optionally filtered by command name). */
export async function getTauriCalls(page: Page, cmd?: string): Promise<RecordedCall[]> {
  const calls = await page.evaluate(() => window.__TAURI_MOCK_CALLS__ ?? [])
  return cmd ? calls.filter(call => call.cmd === cmd) : calls
}

/** Waits until `cmd` has been invoked at least once and returns its latest call. */
export async function waitForTauriCall(page: Page, cmd: string): Promise<RecordedCall> {
  await page.waitForFunction(
    name => (window.__TAURI_MOCK_CALLS__ ?? []).some(call => call.cmd === name),
    cmd
  )
  const calls = await getTauriCalls(page, cmd)
  return calls[calls.length - 1]
}
