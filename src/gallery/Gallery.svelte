<script lang="ts">
  import { FolderOpen, GitCompare, MessageSquare, Paperclip, Plus } from '@lucide/svelte'
  import Button from '../ui/Button.svelte'
  import Chip from '../ui/Chip.svelte'
  import IconButton from '../ui/IconButton.svelte'
  import Menu from '../ui/Menu.svelte'
  import { tip } from '../ui/tip'
  import { confirm } from '../ui/confirm.svelte'
  import { toast } from '../ui/toast.svelte'
  import type { MenuItem } from '../lib/menu'

  let menu = $state<{ x: number; y: number } | null>(null)
  const items: MenuItem[] = [
    { label: 'Open', keys: 'Enter', run: () => toast('Open') },
    { label: 'Rename', keys: 'F2', run: () => toast('Rename') },
    { label: 'Copy path', run: () => toast('Copy path') },
    { separator: true },
    { label: 'Move to trash', keys: 'Delete', run: () => toast('Move to trash') },
    { label: 'Disabled item', disabled: true, run: () => {} },
  ]

  async function ask() {
    const yes = await confirm({ title: 'Discard all changes?', text: 'The 3 changed files go back to the last commit.', ok: 'Discard' })
    toast(yes ? 'Discarded' : 'Kept')
  }
</script>

<main class="gallery">
  <h1>Pieces</h1>

  <section>
    <h2>Buttons</h2>
    <div class="row">
      <Button variant="primary" keys="Enter">Allow</Button>
      <Button variant="secondary" icon={GitCompare}>Review</Button>
      <Button variant="ghost">Cancel</Button>
      <Button variant="primary" icon={FolderOpen} keys="Mod+O">Open folder</Button>
      <Button variant="secondary" disabled>Disabled</Button>
    </div>
  </section>

  <section>
    <h2>Icon buttons</h2>
    <div class="row">
      <IconButton icon={MessageSquare} label="Chats" pressed />
      <IconButton icon={Plus} label="New chat" keys="Mod+N" />
      <IconButton icon={Paperclip} label="Attach" size={28} />
    </div>
  </section>

  <section>
    <h2>Chips and keycaps</h2>
    <div class="row">
      <Chip icon={Paperclip}>Dash.luau</Chip>
      <Chip menu>Opus 5.5 · High</Chip>
      <Chip menu>Edit automatically</Chip>
      <kbd>Ctrl P</kbd>
      <span class="mono count"><span class="add">+42</span> <span class="del">−3</span></span>
    </div>
  </section>

  <section>
    <h2>Overlays</h2>
    <div class="row">
      <span class="hover" use:tip={{ text: 'Toggle sidebar', keys: 'Mod+B' }}>Hover for a tooltip</span>
      <Button onclick={(e) => (menu = { x: e.clientX, y: e.clientY })}>Open menu</Button>
      <Button onclick={ask}>Ask to confirm</Button>
      <Button onclick={() => toast('Layout saved')}>Show toast</Button>
    </div>
  </section>
</main>

{#if menu}
  <Menu {items} x={menu.x} y={menu.y} label="Example" onclose={() => (menu = null)} />
{/if}

<style>
  .gallery { height: 100vh; overflow: auto; padding: 32px; display: flex; flex-direction: column; gap: 24px; }
  h1 { margin: 0; font: 500 20px/28px var(--font-ui); }
  section { background: var(--surface); border-radius: var(--r-card); padding: 16px 20px 20px; }
  h2 { margin: 0 0 12px; font: 12px/16px var(--font-ui); color: var(--t3); }
  .row { display: flex; flex-wrap: wrap; align-items: center; gap: 12px; }
  .hover { color: var(--t2); padding: 4px 0; }
  .count { font-size: 12px; }
  .add { color: var(--good); }
  .del { color: var(--bad); }
</style>
