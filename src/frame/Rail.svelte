<script lang="ts">
  import { Settings } from '@lucide/svelte'
  import IconButton from '../ui/IconButton.svelte'
  import type { View } from '../lib/layout'
  import { VIEWS } from './views'

  let { active, settingsOpen = false, onpick, onsettings }: { active: View | null; settingsOpen?: boolean; onpick: (id: View) => void; onsettings: () => void } = $props()
</script>

<nav class="rail" aria-label="Views">
  {#each VIEWS as view (view.id)}
    <IconButton icon={view.icon} label={view.label} pressed={!settingsOpen && active === view.id} onclick={() => onpick(view.id)} />
  {/each}
  <span class="grow"></span>
  <IconButton icon={Settings} label="Settings" keys="Mod+," pressed={settingsOpen} onclick={onsettings} />
</nav>

<style>
  .rail {
    background: var(--surface);
    border-radius: var(--r-card);
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 4px;
    padding: 6px 0;
  }
  .grow { flex: 1; }
</style>
