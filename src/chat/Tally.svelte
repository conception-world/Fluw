<script lang="ts">
  let { added, removed }: { added: number; removed: number } = $props()
</script>

<span class="count"><span class="a">+{added}</span> <span class="d" class:has={removed > 0}>−{removed}</span></span>

<style>
  .count { font: 12px/16px var(--font-code); white-space: nowrap; font-variant-numeric: tabular-nums; }
  .a { color: var(--good); }
  .d { color: var(--t3); }
  .d.has { color: var(--bad); }
</style>
