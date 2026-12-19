<script lang="ts">
  import Review from './Review.svelte'
  import { presentImage } from './ipc'
  import { chats } from './state.svelte'
  import type { Present } from './types'

  let { present }: { present: Present } = $props()

  let chosen = $state(0)
  let urls = $state<string[]>([])
  let size = $state('')

  const count = $derived(present.paths.length)
  const open = $derived(present.state === 'open')
  const marked = $derived(open ? chosen : present.paths.indexOf(present.answer?.picked ?? ''))
  const unused = $derived(count > 1 && marked >= 0 ? present.paths.map((_, i) => i + 1).filter((k) => k !== marked + 1).join(', ') : '')
  const meta = $derived([`${count} ${count === 1 ? 'option' : 'options'}`, size, present.note].filter(Boolean).join(' · '))
  const columns = $derived(Math.max(3, Math.min(count, 4)))

  $effect(() => {
    const id = chats.current
    const { requestId, paths } = present
    if (!id) return
    let gone = false
    void Promise.all(paths.map((p) => presentImage(id, requestId, p).catch(() => ''))).then((list) => {
      if (!gone) urls = list
    })
    return () => {
      gone = true
    }
  })

  function measure(e: Event, i: number) {
    if (i !== 0) return
    const img = e.currentTarget as HTMLImageElement
    size = img.naturalWidth === img.naturalHeight ? `${img.naturalWidth} px` : `${img.naturalWidth} × ${img.naturalHeight} px`
  }
</script>

<Review {present} picked={present.paths[Math.max(0, marked)]} label={String(marked + 1)} {unused} {meta}>
  <div class="grid" style:grid-template-columns="repeat({columns}, 1fr)">
    {#each present.paths as path, i (path + i)}
      <button class="tile" class:chosen={i === marked} disabled={!open} aria-pressed={i === marked} title={path} onclick={() => (chosen = i)} oncontextmenu={() => open && (chosen = i)}>
        {#if urls[i]}
          <img src={urls[i]} alt="Option {i + 1}" onload={(e) => measure(e, i)} />
        {:else if urls.length}
          <span class="broken">Couldn't open</span>
        {/if}
        <span class="k">{i + 1}</span>
      </button>
    {/each}
  </div>
</Review>

<style>
  .grid { display: grid; gap: 8px; }
  .tile { position: relative; aspect-ratio: 1; border-radius: var(--r-ctl); background: var(--well); display: grid; place-items: center; overflow: hidden; transition: box-shadow var(--fast) var(--ease); }
  .tile:not(:disabled):hover { box-shadow: 0 0 0 1px var(--fill-hover); }
  .tile.chosen, .tile.chosen:hover { box-shadow: 0 0 0 2px var(--acc); }
  .tile:disabled { cursor: default; opacity: 1; }
  img { width: 100%; height: 100%; object-fit: contain; }
  .broken { font-size: 12px; color: var(--t3); }
  .k { position: absolute; left: 6px; bottom: 6px; font: 11px var(--font-code); color: var(--t2); }
</style>
