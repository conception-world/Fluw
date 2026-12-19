import { invoke } from '@tauri-apps/api/core'
import { inTauri, project } from './ipc'

export const READ_ONLY = 'fluw:read-only'

const preview = !inTauri && typeof location !== 'undefined' && new URLSearchParams(location.search).get('readonly') === '1'

export const access = $state({ readOnly: preview })

export const isReadOnlyError = (e: unknown) => String(e).includes(READ_ONLY)

export async function writeFailure(e: unknown): Promise<string> {
  if (!isReadOnlyError(e)) return String(e)
  if (inTauri && project && (await invoke<boolean>('project_writable', { project }).catch(() => false))) return "Couldn't save. The file is locked or read-only"
  access.readOnly = true
  return "This folder is read-only. Edits can't be saved"
}

export async function checkWritable(): Promise<void> {
  if (!inTauri || !project) return
  access.readOnly = !(await invoke<boolean>('project_writable', { project }))
}
