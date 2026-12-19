<script lang="ts">
  import { UserRound } from '@lucide/svelte'
  import type { SuggestItem } from './composer'

  let {
    items,
    active,
    kind,
    onpick,
    onhover,
  }: { items: SuggestItem[]; active: number; kind: '/' | '@'; onpick: (i: number) => void; onhover: (i: number) => void } = $props()

  let list = $state<HTMLDivElement>()
  let room = $state(272)

  $effect(() => {
    void items.length
    const top = list?.parentElement?.getBoundingClientRect().top
    if (top !== undefined) room = Math.max(96, Math.min(272, top - 14))
  })

  $effect(() => {
    list?.children[active]?.scrollIntoView({ block: 'nearest' })
  })
</script>

<div class="suggest" style:max-height="{room}px" role="listbox" aria-label={kind === '/' ? 'Commands' : 'Roles and files'} bind:this={list}>
  {#each items as item, i (item.name)}
    <button
      role="option"
      aria-selected={i === active}
      class:active={i === active}
      onmousedown={(e) => e.preventDefault()}
      onpointerenter={() => onhover(i)}
      onclick={() => onpick(i)}
    >
      {#if item.role}<UserRound size={16} strokeWidth={1.5} />{/if}
      <span class="name">{kind}{item.name}</span>
      {#if item.hint}<span class="hint">{item.hint}</span>{/if}
      {#if item.description}<span class="desc">{item.description}</span>{/if}
    </button>
  {/each}
</div>

<style>
  .suggest {
    position: absolute;
    left: 0;
    right: 0;
    bottom: calc(100% + 6px);
    overflow: auto;
    padding: 4px;
    border-radius: var(--r-card);
    background: var(--raised);
    box-shadow: inset 0 0 0 1px var(--hair), 0 8px 24px rgb(0 0 0 / .4);
    z-index: 40;
  }
  button {
    width: 100%;
    height: 32px;
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 0 12px;
    border-radius: var(--r-ctl);
    color: var(--t1);
    text-align: left;
  }
  button.active { background: var(--fill); }
  button :global(svg) { flex: none; color: var(--t3); }
  .name { font: 12.5px/20px var(--font-code); flex: none; }
  .hint { font: 12.5px/20px var(--font-code); color: var(--t3); flex: none; }
  .desc { color: var(--t3); min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
</style>
