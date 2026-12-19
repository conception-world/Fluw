<script lang="ts">
  import { onMount } from 'svelte'

  let { title, onsave, ondone }: { title: string; onsave: (title: string) => void; ondone: () => void } = $props()

  // svelte-ignore state_referenced_locally
  let value = $state(title)
  let input = $state<HTMLInputElement>()
  let finished = false

  onMount(() => input?.select())

  function finish(save: boolean) {
    if (finished) return
    finished = true
    const next = value.trim()
    if (save && next && next !== title) onsave(next)
    ondone()
  }
</script>

<input
  bind:this={input}
  bind:value
  aria-label="Chat title"
  onclick={(e) => e.stopPropagation()}
  onblur={() => finish(true)}
  onkeydown={(e) => {
    e.stopPropagation()
    if (e.key === 'Enter') finish(true)
    else if (e.key === 'Escape') finish(false)
  }}
/>

<style>
  input { min-width: 0; height: 24px; padding: 0 4px; margin: 0 -4px; border-radius: var(--r-key); background: var(--fill); color: var(--t1); font: inherit; outline: none; }
</style>
