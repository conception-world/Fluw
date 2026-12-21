import { toast } from '../ui/toast.svelte'
import { confirm } from '../ui/confirm.svelte'
import { freeKeyAdd, freeKeyRemove, freeKeys, freeModels, freeProviders, freeRestart, freeStatus, freeWake, onFreeChanged, type FreeKey, type FreeModel, type FreeProvider, type FreeStatus } from './ipc'

export const free = $state<{ status: FreeStatus | null; keys: FreeKey[]; providers: FreeProvider[]; models: FreeModel[]; loaded: boolean }>({
  status: null,
  keys: [],
  providers: [],
  models: [],
  loaded: false,
})

export const loadModels = (): Promise<void> =>
  freeModels()
    .then((list) => {
      free.models = list
    })
    .catch(() => {})

export const serviceName = (platform: string) => free.providers.find((p) => p.platform === platform)?.name ?? platform

const fail = (e: unknown) => toast(String(e))

async function loadKeys() {
  try {
    const [keys, providers] = await Promise.all([freeKeys(), freeProviders()])
    free.keys = keys
    free.providers = providers
  } catch (e) {
    fail(e)
  }
}

function apply(status: FreeStatus) {
  const before = free.status
  free.status = status
  if (status.phase.kind !== 'running' && status.phase.kind !== 'stopped') {
    free.keys = []
    free.models = []
  }
  else if (before?.phase.kind !== 'running') void loadKeys().then(loadModels)
  else if (before.catalog !== status.catalog) void loadModels()
}

export function watchFree(): () => void {
  let stopped = false
  let unlisten: (() => void) | null = null
  const refresh = () =>
    void freeStatus()
      .then((status) => !stopped && apply(status))
      .catch(fail)
  void freeWake()
    .then(async (status) => {
      if (stopped) return
      free.status = status
      if (status.phase.kind === 'running') await loadKeys()
      free.loaded = true
    })
    .catch(fail)
  void onFreeChanged((status) => apply(status)).then((off) => (stopped ? off() : (unlisten = off)))
  const timer = setInterval(refresh, 15000)
  return () => {
    stopped = true
    clearInterval(timer)
    unlisten?.()
  }
}

export async function restart() {
  try {
    apply(await freeRestart())
  } catch (e) {
    fail(e)
  }
}

export async function addKey(platform: string, key: string, label: string): Promise<boolean> {
  try {
    free.keys = await freeKeyAdd(platform, key, label)
    void loadModels()
    return true
  } catch (e) {
    fail(e)
    return false
  }
}

export async function removeKey(key: FreeKey) {
  const ok = await confirm({ title: `Remove ${serviceName(key.platform)} key?`, text: `${key.masked} stops being used. You can add it again later`, ok: 'Remove' })
  if (!ok) return
  try {
    free.keys = await freeKeyRemove(key.id)
    void loadModels()
  } catch (e) {
    fail(e)
  }
}
