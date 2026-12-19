import { confirm } from '../ui/confirm.svelte'
import { toast } from '../ui/toast.svelte'
import { firstLine } from './model'

export function fail(e: unknown) {
  const full = String(e).trim()
  const action = full.includes('\n') ? { label: 'Details', run: () => void confirm({ title: 'Details', text: full, ok: 'Close', info: true }) } : undefined
  toast(firstLine(e), 8000, action)
}
