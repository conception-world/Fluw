<script lang="ts">
  import { Check } from '@lucide/svelte'
  import { onMount, tick } from 'svelte'
  import { tip } from '../ui/tip'
  import type { FreeModel } from './ipc'
  import { searchModels } from './models'
  import { parts } from '../palette/fuzzy'

  let {
    models,
    label,
    current = '',
    blocked = () => '',
    onpick,
    onclose,
  }: { models: FreeModel[]; label: string; current?: string; blocked?: (model: FreeModel) => string; onpick: (model: FreeModel) => void; onclose: () => void } = $props()

  let value = $state('')
  let index = $state(0)
  let input = $state<HTMLInputElement>()
  let ul = $state<HTMLUListElement>()
  const restore = document.activeElement as HTMLElement | null

  const rows = $derived(searchModels(value, models))

  function close() {
    onclose()
    restore?.focus()
  }

  function accept(model: FreeModel | undefined) {
    if (!model || blocked(model)) return
    close()
    onpick(model)
  }

  function onkeydown(e: KeyboardEvent) {
    e.stopPropagation()
    if (e.key === 'Escape') close()
    else if (e.key === 'ArrowDown') index = Math.max(Math.min(index + 1, rows.length - 1), 0)
    else if (e.key === 'ArrowUp') index = Math.max(index - 1, 0)
    else if (e.key === 'Enter') accept(rows[index]?.model)
    else return
    e.preventDefault()
  }

  $effect(() => {
    void value
    index = 0
  })

  $effect(() => {
    void index
    ul?.querySelector('.active')?.scrollIntoView({ block: 'nearest' })
  })

  onMount(() => void tick().then(() => input?.focus()))
</script>

<div class="scrim" role="presentation" onpointerdown={close}></div>
<div class="picker" role="dialog" aria-label={label}>
  <input bind:this={input} bind:value {onkeydown} placeholder="Search models" aria-label="Search models" aria-controls="model-list" spellcheck="false" autocomplete="off" />
  <ul id="model-list" role="listbox" bind:this={ul}>
    {#each rows as { model, indices }, i (model.id)}
      {@const reason = blocked(model)}
      <li role="option" aria-selected={i === index} aria-disabled={!!reason} class:active={i === index}>
        <button type="button" tabindex="-1" class:off={!!reason} use:tip={reason} onpointermove={() => (index = i)} onpointerdown={(e) => e.preventDefault()} onclick={() => accept(model)}>
          <span class="mark">{#if model.id === current}<Check size={16} strokeWidth={1.5} />{/if}</span>
          <span class="name">{#each parts(model.name, indices) as p}<span class:hit={p.on}>{p.text}</span>{/each}</span>
          <span class="svc">{model.platforms.join(' · ')}</span>
          {#if !model.available}<span class="nokey">No key</span>{/if}
        </button>
      </li>
    {:else}
      <li class="none">{models.length ? 'No matching models' : 'No models yet. Start the router in Settings → Free models'}</li>
    {/each}
  </ul>
</div>

<style>
  .scrim { position: fixed; inset: 0; z-index: 40; }
  .picker {
    position: fixed;
    z-index: 41;
    top: 48px;
    left: 50%;
    width: min(560px, calc(100vw - 32px));
    transform: translateX(-50%);
    padding: 4px;
    border-radius: var(--r-card);
    background: var(--raised);
    box-shadow: inset 0 0 0 1px var(--hair), 0 8px 24px rgb(0 0 0 / .4);
    animation: picker-in var(--menu) var(--ease);
  }
  @keyframes picker-in { from { opacity: 0; transform: translateX(-50%) translateY(-4px); } }
  input {
    width: 100%;
    height: 36px;
    padding: 0 12px;
    border: 0;
    border-radius: var(--r-ctl);
    background: var(--well);
    color: var(--t1);
    font: 14px/20px var(--font-ui);
    outline: none;
  }
  input:focus-visible { outline: 2px solid var(--acc-t); outline-offset: -2px; }
  ul { list-style: none; margin: 4px 0 0; padding: 0; max-height: 360px; overflow-y: auto; }
  li { border-radius: var(--r-ctl); }
  li.active { background: var(--fill); }
  button {
    width: 100%;
    height: 36px;
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 0 12px 0 8px;
    border-radius: var(--r-ctl);
    text-align: left;
    font: 14px/20px var(--font-ui);
  }
  button.off { cursor: default; }
  .mark { width: 16px; flex: none; display: grid; place-items: center; color: var(--t2); }
  .name { color: var(--t2); white-space: nowrap; }
  .off .name { color: var(--t3); }
  .name .hit { color: var(--t1); font-weight: 600; }
  .svc { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; color: var(--t3); font-size: 12px; }
  .nokey { flex: none; color: var(--t3); font-size: 12px; }
  .none { min-height: 36px; display: flex; align-items: center; padding: 0 12px; color: var(--t3); }
</style>
