<script lang="ts">
  import { Sparkles } from '@lucide/svelte'
  import Chip from '../ui/Chip.svelte'
  import Menu from '../ui/Menu.svelte'
  import { tip } from '../ui/tip'
  import { toast } from '../ui/toast.svelte'
  import type { MenuItem } from '../lib/menu'
  import { openFile } from '../editor/editors.svelte'
  import { AUTO_FILE, chipText, pickLabel, picks, type Agent } from '../agent/auto'
  import { applyPick, auto, chooseManual } from '../agent/auto.svelte'
  import { autoRulesCreate } from '../agent/ipc'
  import { modelLabel } from './text'
  import { chats } from './state.svelte'
  import type { ChatMeta } from './types'

  let { meta }: { meta: ChatMeta } = $props()

  let menu = $state<{ x: number; y: number; items: MenuItem[] } | null>(null)

  const options = $derived(picks(auto.draft, auto.rules, auto.installed))
  const shown = $derived(
    !auto.draft.trim() && meta.auto
      ? { operator: meta.operator, model: meta.model || null, effort: meta.effort || null, reason: meta.auto.reason }
      : options[0],
  )
  const label = $derived(
    chipText({ ...shown, operator: shown.operator as Agent, model: shown.operator === 'claude' && shown.model ? modelLabel(shown.model, chats.models) : shown.model }),
  )
  const same = (a: { operator: string; model: string | null; effort: string | null }) =>
    a.operator === shown.operator && a.model === shown.model && a.effort === shown.effort

  async function edit() {
    await autoRulesCreate()
    await openFile(AUTO_FILE)
  }

  function show(x: number, y: number) {
    menu = {
      x,
      y,
      items: [
        ...options.map((p) => ({ label: pickLabel(p), checked: same(p), run: () => void applyPick(meta.id, p).then(() => (auto.forced[meta.id] = p), (e) => toast(String(e))) })),
        { separator: true },
        { label: 'Choose manually', run: () => void chooseManual(meta.id).catch((e) => toast(String(e))) },
        { label: 'Edit rules', run: () => void edit().catch((e) => toast(String(e))) },
      ],
    }
  }

  function click(e: MouseEvent) {
    const r = (e.currentTarget as HTMLElement).getBoundingClientRect()
    show(r.left, r.top - 4)
  }

  function context(e: MouseEvent) {
    e.preventDefault()
    show(e.clientX, e.clientY)
  }
</script>

<span class="auto" oncontextmenu={context} use:tip={shown.reason} role="presentation">
  <Chip icon={Sparkles} menu onclick={click}>{label}</Chip>
</span>

{#if menu}
  <Menu items={menu.items} x={menu.x} y={menu.y} label="Auto" onclose={() => (menu = null)} />
{/if}

<style>
  .auto { display: inline-flex; min-width: 0; }
</style>
