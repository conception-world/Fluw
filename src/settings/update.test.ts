import { beforeEach, describe, expect, it, vi } from 'vitest'

vi.mock('../ui/confirm.svelte', () => ({ confirm: vi.fn() }))
vi.mock('../ui/toast.svelte', () => ({ toast: vi.fn() }))
vi.mock('../lib/ipc', () => ({ inTauri: true, sample: () => null }))
vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn() }))

import { invoke } from '@tauri-apps/api/core'
import { confirm } from '../ui/confirm.svelte'
import { toast } from '../ui/toast.svelte'
import { announceUpdate, busyText, installUpdate } from './update'

const calls = () => vi.mocked(invoke).mock.calls.map(([cmd, args]) => [cmd, args])

describe('updates', () => {
  beforeEach(() => vi.clearAllMocks())

  it('installs right away when no agent is working', async () => {
    vi.mocked(invoke).mockResolvedValueOnce(null)
    await installUpdate()
    expect(confirm).not.toHaveBeenCalled()
    expect(calls()).toEqual([['update_install', { confirmed: false }]])
  })

  it('asks first while agents work, and stops if the answer is no', async () => {
    vi.mocked(invoke).mockResolvedValueOnce(2)
    vi.mocked(confirm).mockResolvedValueOnce(false)
    await installUpdate()
    expect(vi.mocked(confirm).mock.calls[0][0].text).toBe('2 agents are still working. Updating now stops them')
    expect(calls()).toEqual([['update_install', { confirmed: false }]])

    vi.mocked(invoke).mockResolvedValueOnce(1)
    vi.mocked(confirm).mockResolvedValueOnce(true)
    await installUpdate()
    expect(calls().slice(1)).toEqual([['update_install', { confirmed: false }], ['update_install', { confirmed: true }]])
  })

  it('announces a new version once, never for a local build or a failed check', async () => {
    vi.mocked(invoke).mockResolvedValueOnce({ current: '0.3.0', version: '0.3.1', notes: '', local: false, announce: true })
    await announceUpdate()
    expect(toast).toHaveBeenCalledWith('Fluw 0.3.1 is available', 20000, expect.objectContaining({ label: 'Restart to update' }))
    expect(calls()).toEqual([['update_check', { manual: false }]])

    vi.mocked(invoke).mockResolvedValueOnce({ current: '0.3.0', version: '0.3.1', notes: '', local: false, announce: false })
    vi.mocked(invoke).mockRejectedValueOnce("Can't reach the update server")
    await announceUpdate()
    await announceUpdate()
    expect(toast).toHaveBeenCalledTimes(1)
  })

  it('names one agent in the singular', () => {
    expect(busyText(1)).toBe('An agent is still working. Updating now stops it')
  })
})
