import type { Canvas } from '../formats'
import { stable } from './model'

export type SyncState = { busy: boolean; pending: boolean; writing: boolean; saved: string }

export const canReload = (s: SyncState) => !s.busy && !s.pending && !s.writing

export function afterRead(s: SyncState, disk: Canvas): 'wait' | 'same' | 'replace' {
  if (!canReload(s)) return 'wait'
  return stable(disk) === s.saved ? 'same' : 'replace'
}
