import { invoke } from '@tauri-apps/api/core'
import { mount, type VueWrapper } from '@vue/test-utils'
import { nextTick } from 'vue'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import ToolchainListView from '@/views/ToolchainListView.vue'
import { useToolchainOptions } from '@/composables/useToolchainOptions'

// Mock vue-router
vi.mock('vue-router', () => ({
  useRoute: () => ({ query: {} }),
  useRouter: () => ({ push: vi.fn(), replace: vi.fn() }),
}))

describe('ToolchainListView', () => {
  // The view shares module-level state (refCount/loading) across instances;
  // always unmount so one failing case cannot leak state into the next.
  let wrapper: VueWrapper | null = null

  beforeEach(() => {
    // Module-level toolchains/loading persist across mounts: without a reset a
    // later case skips refresh() (length !== 0) and asserts stale data.
    const { toolchains, loading } = useToolchainOptions()
    toolchains.value = []
    loading.value = false
  })

  afterEach(() => {
    if (wrapper) {
      wrapper.unmount()
      wrapper = null
    }
  })

  it('shows loading state initially', async () => {
    vi.mocked(invoke).mockReturnValue(new Promise(() => { }))
    wrapper = mount(ToolchainListView)
    await nextTick()
    expect(wrapper.text()).toContain('Loading...')
  })

  it('shows empty message when no toolchains', async () => {
    vi.mocked(invoke).mockResolvedValue([])
    wrapper = mount(ToolchainListView)
    await vi.dynamicImportSettled()
    await new Promise((r) => setTimeout(r, 50))
    expect(wrapper.text()).toContain('No toolchains installed.')
  })

  it('shows Install button', async () => {
    vi.mocked(invoke).mockReturnValue(new Promise(() => { }))
    wrapper = mount(ToolchainListView)
    await nextTick()
    const installBtn = wrapper.findAll('button').find(b => b.text().trim() === 'Install')
    expect(installBtn).toBeTruthy()
  })

  it('renders toolchain list', async () => {
    vi.mocked(invoke).mockResolvedValue([
      { name: 'stable-x86_64-pc-windows-msvc', channel: 'stable', is_default: true, is_active: true },
      { name: 'beta-x86_64-pc-windows-msvc', channel: 'beta', is_default: false, is_active: false },
    ])
    wrapper = mount(ToolchainListView)
    await vi.dynamicImportSettled()
    await new Promise((r) => setTimeout(r, 50))
    expect(wrapper.text()).toContain('stable-x86_64-pc-windows-msvc')
    expect(wrapper.text()).toContain('beta-x86_64-pc-windows-msvc')
    expect(wrapper.text()).toContain('default')
  })

  it('opens install panel on button click', async () => {
    vi.mocked(invoke).mockResolvedValue([])
    wrapper = mount(ToolchainListView, {
      global: {
        stubs: {
          Teleport: {
            inheritAttrs: false,
            template: '<div><slot /></div>',
          },
        },
      },
    })
    await vi.dynamicImportSettled()
    await new Promise((r) => setTimeout(r, 50))
    const installBtn = wrapper.findAll('button').find(b => b.text().trim() === 'Install')
    expect(installBtn).toBeTruthy()
    await installBtn!.trigger('click')
    await nextTick()
    // Install panel is rendered via stubbed Teleport, check wrapper content
    expect(wrapper.text()).toContain('Channel')
  })

  it('shows uninstall button for non-default toolchains', async () => {
    vi.mocked(invoke).mockResolvedValue([
      { name: 'stable', channel: 'stable', is_default: true, is_active: true },
      { name: 'nightly', channel: 'nightly', is_default: false, is_active: false },
    ])
    wrapper = mount(ToolchainListView)
    await vi.dynamicImportSettled()
    await new Promise((r) => setTimeout(r, 50))
    expect(wrapper.text()).toContain('Uninstall')
    expect(wrapper.text()).toContain('Set Default')
  })
})
