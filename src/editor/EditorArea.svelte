<script lang="ts">
  import EditorGroup from './EditorGroup.svelte'
  import Resizer from '../frame/Resizer.svelte'
  import { editors } from './editors.svelte'
  import { MIN_GROUP_PX, resize } from './groups'

  let width = $state(0)
</script>

<div class="area" bind:clientWidth={width}>
  {#each editors.groups as group, i (group.id)}
    <div class="slot" style:flex="{editors.widths[i] ?? 1} 1 0">
      <EditorGroup {group} />
      {#if i < editors.groups.length - 1 && width}
        <Resizer
          axis="x"
          label="Resize editor group"
          value={Math.round(editors.widths[i] * width)}
          min={Math.min(MIN_GROUP_PX, Math.round((editors.widths[i] + editors.widths[i + 1]) * width / 2))}
          max={Math.max(Math.round((editors.widths[i] + editors.widths[i + 1]) * width) - MIN_GROUP_PX, Math.round((editors.widths[i] + editors.widths[i + 1]) * width / 2))}
          fallback={Math.round(((editors.widths[i] + editors.widths[i + 1]) / 2) * width)}
          onchange={(w) => resize(editors, i, w / width, MIN_GROUP_PX / width)}
        />
      {/if}
    </div>
  {/each}
</div>

<style>
  .area { flex: 1; min-width: 0; min-height: 0; display: flex; gap: var(--gap); overflow-x: auto; overflow-y: hidden; }
  .slot { position: relative; min-width: min(220px, 100%); min-height: 0; display: flex; background: var(--surface); border-radius: var(--r-card); }
</style>
