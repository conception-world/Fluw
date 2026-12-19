import { choose } from '../ui/confirm.svelte'
import { toast } from '../ui/toast.svelte'
import { onRulesConflict, rulesMirror } from './ipc'

export function watchRulesConflict(): () => void {
  let stopped = false
  let unlisten: (() => void) | null = null
  void onRulesConflict(async () => {
    const answer = await choose({ title: 'AGENTS.md has its own rules', text: 'AGENTS.md has its own rules. Replace them with CLAUDE.md?', ok: 'Replace', alt: 'Keep AGENTS.md' })
    if (answer === 'cancel') return
    await rulesMirror(answer === 'ok').catch((e) => toast(String(e)))
  }).then((off) => (stopped ? off() : (unlisten = off)))
  return () => {
    stopped = true
    unlisten?.()
  }
}
