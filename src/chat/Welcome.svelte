<script lang="ts">
  let { agent }: { agent: string } = $props()
</script>

<div class="welcome">
  <p class="first">Ask {agent} to build or fix something in your game</p>
  <p>It works on the files in this folder. With Roblox Studio open and a place linked from the Studio button at the top left, it also works in the place.</p>
  <p>You review each change it makes, and you can undo it.</p>
</div>

<style>
  .welcome { display: flex; flex-direction: column; gap: 4px; color: var(--t3); }
  p { margin: 0; max-width: 52ch; }
  .first { color: var(--t1); font-size: 15px; line-height: 22px; margin-bottom: 4px; }
</style>
