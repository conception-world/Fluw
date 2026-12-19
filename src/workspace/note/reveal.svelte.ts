import { openFile } from '../../editor/editors.svelte'

export const noteReveal = $state({ path: '', line: 0, nonce: 0 })

export async function openNoteAt(path: string, line: number) {
  await openFile(path)
  noteReveal.path = path.toLowerCase()
  noteReveal.line = line
  noteReveal.nonce++
}
