<script lang="ts">
  import { onMount } from 'svelte'
  import { validName } from './tree.svelte'

  let { initial = '', depth, label, onsubmit, oncancel }: { initial?: string; depth: number; label: string; onsubmit: (name: string) => void; oncancel: () => void } = $props()

  // svelte-ignore state_referenced_locally
  let value = $state(initial)
  let input = $state<HTMLInputElement>()
  let finished = false
  const invalid = $derived(value !== '' && !validName(value))

  onMount(() => {
    if (!input) return
    input.focus()
    const dot = initial.lastIndexOf('.')
    input.setSelectionRange(0, dot > 0 ? dot : initial.length)
  })

  function finish(save: boolean) {
    if (finished) return
    finished = true
    if (save && validName(value) && value.trim() !== initial) onsubmit(value)
    else oncancel()
  }
</script>

<div class="field" style:padding-left="{8 + depth * 12 + 22}px">
  <input
    bind:this={input}
    bind:value
    aria-label={label}
    aria-invalid={invalid}
    spellcheck="false"
    onblur={() => finish(true)}
    onclick={(e) => e.stopPropagation()}
    onkeydown={(e) => {
      e.stopPropagation()
      if (e.key === 'Enter') {
        e.preventDefault()
        if (!invalid) finish(true)
      } else if (e.key === 'Escape') finish(false)
    }}
  />
</div>

<style>
  .field { height: 28px; display: flex; align-items: center; padding-right: 8px; }
  input { width: 100%; min-width: 0; height: 24px; padding: 0 6px; border-radius: var(--r-key); background: var(--fill); color: var(--t1); font: 13px/20px var(--font-ui); outline: none; }
  input[aria-invalid='true'] { box-shadow: inset 0 0 0 1px var(--bad); }
</style>
