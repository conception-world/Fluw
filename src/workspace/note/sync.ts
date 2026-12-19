export type DiskEvent = 'ignore' | 'adopt' | 'reload' | 'conflict'

export function onDisk(s: { disk: string | null; saved: string; written: string | null; buffer: string; busy: boolean }): DiskEvent {
  if (s.disk === null || s.disk === s.saved || s.disk === s.written) return 'ignore'
  if (s.disk === s.buffer) return 'adopt'
  return s.busy ? 'conflict' : 'reload'
}

export function beforeWrite(s: { disk: string | null; saved: string; text: string; closing?: boolean }): 'write' | 'skip' | 'conflict' | 'gone' {
  if (s.disk === s.text) return 'skip'
  if (s.disk === null && s.closing) return 'gone'
  return s.disk !== null && s.disk !== s.saved ? 'conflict' : 'write'
}
