export type ToastAction = { label: string; run: () => void }
export type Toast = { id: number; text: string; action?: ToastAction }

export const toasts = $state<{ list: Toast[] }>({ list: [] })

let next = 1

export function dismiss(id: number) {
  toasts.list = toasts.list.filter((t) => t.id !== id)
}

// AVISO: keep the code in sync with READ_ONLY in src/lib/access.svelte.ts and src-tauri/src/files.rs
const READ_ONLY = 'fluw:read-only'

export function toast(raw: string, ms?: number, action?: ToastAction) {
  const text = raw.replace(READ_ONLY, "This folder is read-only. Edits can't be saved")
  const id = next++
  toasts.list = [...toasts.list, { id, text, action }]
  setTimeout(() => dismiss(id), ms ?? (action ? 8000 : 4000))
}
