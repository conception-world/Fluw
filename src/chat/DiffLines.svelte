<script lang="ts">
  import { luau } from './text'
  import type { DiffLine } from './tools'
  import { lineNumbers } from '../review/review'

  let { lines, numbered = false, highlight = false, start }: { lines: DiffLine[]; numbered?: boolean; highlight?: boolean; start?: number } = $props()

  const nums = $derived(start === undefined ? null : lineNumbers(lines.map((l) => l.sign), start))
</script>

<div class="code">
  {#each lines as l, i (i)}
    <div class="ln" class:add={l.sign === '+'} class:del={l.sign === '-'}>
      <span class="n">{nums ? (nums[i] ?? '') : numbered ? i + 1 : ''}</span>
      <span class="s">{l.sign}</span>
      <span class="t">
        {#if highlight}
          {#each luau(l.text) as k, j (j)}<span class={k.cls}>{k.text}</span>{/each}
        {:else}{l.text}{/if}
      </span>
    </div>
  {/each}
</div>

<style>
  .code { tab-size: 4; padding: 4px 0 8px; font: 12.5px/20px var(--font-code); color: var(--t1); overflow-x: auto; user-select: text; display: grid; grid-template-columns: minmax(100%, max-content); }
  .ln { display: grid; grid-template-columns: 40px 16px 1fr; white-space: pre; }
  .ln.add { background: rgb(76 195 138 / .07); }
  .ln.del { background: rgb(229 72 77 / .07); }
  .n { text-align: right; padding-right: 8px; color: var(--t3); opacity: .6; }
  .s { color: var(--t3); }
  .add .s { color: var(--good); }
  .del .s { color: var(--bad); }
  .kw { color: var(--syn-kw); }
  .fn { color: var(--syn-fn); }
  .bi, .num { color: var(--syn-bi); }
  .str { color: var(--syn-str); }
  .cm { color: var(--syn-cm); }
</style>
