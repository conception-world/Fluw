<script lang="ts">
  import { Minus, Square, X } from '@lucide/svelte'
  import { getCurrentWindow } from '@tauri-apps/api/window'
  import { inTauri } from '../lib/ipc'

  const win = () => (inTauri ? getCurrentWindow() : null)
</script>

<div class="controls">
  <button aria-label="Minimize" onclick={() => win()?.minimize()}><Minus size={16} strokeWidth={1.5} /></button>
  <button aria-label="Maximize" onclick={() => win()?.toggleMaximize()}><Square size={12} strokeWidth={1.5} /></button>
  <button class="close" aria-label="Close" onclick={() => win()?.close()}><X size={16} strokeWidth={1.5} /></button>
</div>

<style>
  .controls { display: flex; height: 40px; margin-left: auto; }
  button {
    width: 46px;
    display: grid;
    place-items: center;
    color: var(--t2);
    transition: background-color var(--fast) var(--ease), color var(--fast) var(--ease);
  }
  button:hover { background: var(--surface); color: var(--t1); }
  .close:hover { background: #c42b1c; color: #fff; }
</style>
