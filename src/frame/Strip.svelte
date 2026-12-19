<script lang="ts">
  import { tip } from '../ui/tip'
  import type { IconComponent } from '../ui/types'

  let { icon: Icon, label, title, live = false, onclick }: { icon: IconComponent; label: string; title: string; live?: boolean; onclick: () => void } = $props()
</script>

<button class="strip" aria-label={label} use:tip={label} {onclick}>
  <Icon size={16} strokeWidth={1.5} />
  {#if live}<span class="dot"></span>{/if}
  <span class="v">{title}</span>
</button>

<style>
  .strip { flex: none; width: 28px; display: flex; flex-direction: column; align-items: center; gap: 10px; padding: 10px 0; background: var(--surface); border-radius: var(--r-card); color: var(--t3); transition: background-color var(--fast) var(--ease), color var(--fast) var(--ease); }
  .strip:hover { background: var(--raised); color: var(--t1); }
  .dot { width: 6px; height: 6px; border-radius: 50%; background: var(--acc-t); animation: live 1.6s var(--ease) infinite alternate; }
  @keyframes live { from { opacity: 1; } to { opacity: .35; } }
  .v { writing-mode: vertical-rl; font: 12px/16px var(--font-ui); color: var(--t2); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; min-height: 0; }
</style>
