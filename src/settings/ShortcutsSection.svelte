<script module lang="ts">
  import { bindable, bindShortcut, declareElsewhere, effectiveKeys, shortcutMap, type Bindable, type ShortcutMap } from '../lib/commands.svelte'
  import { RECENT_KEYS } from '../home/keys'
  import { confirm } from '../ui/confirm.svelte'
  import { saveSettings } from './store.svelte'

  declareElsewhere(RECENT_KEYS)

  export const offCount = (): number => bindable().filter((c) => !effectiveKeys(c, shortcutMap())).length

  const saveMap = (map: ShortcutMap) => saveSettings((s) => ({ ...s, shortcuts: map }))

  export async function turnAllOff() {
    if (!(await confirm({ title: 'Turn all shortcuts off?', text: 'No shortcut will do anything until you turn it back on. Copy, paste, cut, undo and select all keep working', ok: 'Turn all off' }))) return
    await saveMap(Object.fromEntries(bindable().map((c) => [c.id, null])))
  }

  export async function restoreDefaults() {
    if (!(await confirm({ title: 'Restore default shortcuts?', text: 'Every shortcut goes back to its original keys and turns on', ok: 'Restore defaults' }))) return
    await saveMap({})
  }

  export const bindOne = (map: ShortcutMap, command: Bindable, keys: string | null) => saveMap(bindShortcut(map, command, keys))
</script>

<script lang="ts">
  import { RotateCcw, TriangleAlert } from '@lucide/svelte'
  import { conflictWith } from '../lib/commands.svelte'
  import { isReserved, keyLabel, keyParts, keysFrom } from '../lib/keys'
  import type { MenuItem } from '../lib/menu'
  import Button from '../ui/Button.svelte'
  import IconButton from '../ui/IconButton.svelte'
  import Menu from '../ui/Menu.svelte'
  import Toggle from '../ui/Toggle.svelte'
  import { findWords } from './find'
  import { settings } from './store.svelte'

  const ONLY_MODIFIER = ['Control', 'Shift', 'Alt', 'Meta', 'AltGraph']
  const SECTION_WORDS = ['shortcuts', 'keyboard', 'keys', 'hotkeys', 'bindings']

  let recording = $state<string | null>(null)
  let refused = $state('')
  let pending = $state<{ command: Bindable; keys: string; other: Bindable } | null>(null)
  let menu = $state<{ x: number; y: number; label: string; items: MenuItem[] } | null>(null)

  const map = $derived(settings.value.shortcuts)
  const commands = $derived(bindable())
  const keysFor = (c: Bindable) => effectiveKeys(c, map)
  const changed = (c: Bindable) => Object.hasOwn(map, c.id)
  const rowText = (c: Bindable) => `${c.label} ${keyLabel(keysFor(c) ?? c.keys!)} ${keyLabel(keysFor(c) ?? c.keys!, true)}`.toLowerCase()
  const words = $derived(findWords(settings.query).filter((w) => !SECTION_WORDS.includes(w)))
  const rows = $derived(commands.filter((c) => words.every((w) => rowText(c).includes(w))))

  function record(command: Bindable) {
    if (pending?.command.id === command.id) pending = null
    refused = ''
    recording = command.id
  }

  function assign(command: Bindable, keys: string | null) {
    const other = keys ? conflictWith(command.id, keys, commands, map) : null
    if (keys && other) {
      pending = { command, keys, other }
      return
    }
    pending = null
    void bindOne(map, command, keys)
  }

  function replace() {
    if (!pending) return
    const { command, keys, other } = pending
    pending = null
    void bindOne(bindShortcut(map, other, null), command, keys)
  }

  $effect(() => {
    const id = recording
    if (!id) return
    const command = commands.find((c) => c.id === id)
    const onkey = (e: KeyboardEvent) => {
      e.preventDefault()
      e.stopPropagation()
      if (e.key === 'Escape') {
        recording = null
        return
      }
      if (ONLY_MODIFIER.includes(e.key)) return
      const keys = keysFrom(e)
      if (!keys) refused = 'Use Ctrl or Alt with the key'
      else if (isReserved(keys)) refused = `${keyLabel(keys)} is kept for copy, paste, cut, undo and select all`
      else {
        recording = null
        if (command) assign(command, keys)
      }
    }
    const away = (e: PointerEvent) => {
      if (!(e.target as Element).closest?.('.recbox')) recording = null
    }
    addEventListener('keydown', onkey, true)
    addEventListener('pointerdown', away, true)
    return () => {
      removeEventListener('keydown', onkey, true)
      removeEventListener('pointerdown', away, true)
    }
  })

  function context(e: MouseEvent, c: Bindable) {
    e.preventDefault()
    const on = !!keysFor(c)
    menu = {
      x: e.clientX,
      y: e.clientY,
      label: c.label,
      items: [
        { label: 'Change keys', run: () => record(c) },
        { label: on ? 'Turn off' : 'Turn on', run: () => assign(c, on ? null : c.keys!) },
        { label: 'Restore default', disabled: !changed(c), hint: 'Already the default', run: () => assign(c, c.keys!) },
      ],
    }
  }
</script>

<section>
  <div class="head">
    <div class="intro">
      <h2>Shortcuts</h2>
      <p>Click the keys to record new ones. A shortcut that's off does nothing when pressed.</p>
    </div>
    <div class="actions">
      <Button disabled={offCount() === commands.length} hint="Every shortcut is already off" onclick={() => void turnAllOff()}>Turn all off</Button>
      <Button icon={RotateCcw} disabled={!Object.keys(map).length} hint="Every shortcut is already the default" onclick={() => void restoreDefaults()}>Restore defaults</Button>
    </div>
  </div>
  <div class="keys" role="table" aria-label="Shortcuts">
    <div class="row th" role="row"><span role="columnheader">Command</span><span role="columnheader">Keys</span><span role="columnheader">On</span><span></span></div>
    {#each rows as c (c.id)}
      {@const keys = keysFor(c)}
      {@const shown = keys ?? c.keys!}
      {@const wait = pending?.command.id === c.id ? pending : null}
      {@const clash = !wait && keys ? conflictWith(c.id, keys, commands, map) : null}
      <div class="row" class:off={!keys} class:rec={recording === c.id} role="row" tabindex="-1" oncontextmenu={(e) => context(e, c)}>
        <span class="cmd" role="cell" title={c.label}>{c.label}</span>
        <span role="cell" class="cell">
          {#if recording === c.id}
            <span class="recbox" class:refused={!!refused}>{refused || 'Press the new keys'}<span class="caret"></span><kbd>Esc</kbd></span>
          {:else}
            <button class="kc" aria-label="{c.label}: {keyLabel(wait?.keys ?? shown)}. Click to record new keys" onclick={() => record(c)}>
              {#each keyParts(wait?.keys ?? shown) as part, i (i)}<kbd>{part}</kbd>{/each}
            </button>
            {#if wait}
              <span class="conflict"><TriangleAlert size={14} strokeWidth={1.5} />Also used by {wait.other.label}</span>
              <span class="choice"><Button variant="primary" onclick={replace}>Replace</Button><Button variant="ghost" onclick={() => (pending = null)}>Cancel</Button></span>
            {:else if clash}
              <span class="conflict"><TriangleAlert size={14} strokeWidth={1.5} />Also used by {clash.label}</span>
            {/if}
          {/if}
        </span>
        <span role="cell"><Toggle label="{c.label} shortcut" pressed={!!keys} onclick={() => assign(c, keys ? null : c.keys!)}>{keys ? 'On' : 'Off'}</Toggle></span>
        <span role="cell">{#if changed(c)}<IconButton icon={RotateCcw} label="Restore default ({keyLabel(c.keys!)})" size={28} onclick={() => assign(c, c.keys!)} />{/if}</span>
      </div>
    {/each}
    {#if !rows.length}<div class="none" role="row"><span role="cell">No shortcuts match “{settings.query.trim()}”</span></div>{/if}
  </div>
</section>

{#if menu}
  <Menu items={menu.items} x={menu.x} y={menu.y} label={menu.label} onclose={() => (menu = null)} />
{/if}

<style>
  section { margin-bottom: 40px; }
  .head { display: flex; align-items: flex-start; gap: 16px; margin-bottom: 16px; }
  .intro { flex: 1; min-width: 0; }
  h2 { font-size: 15px; font-weight: 500; margin: 0 0 4px; line-height: 22px; }
  p { margin: 0; color: var(--t2); }
  .actions { flex: none; display: flex; gap: 8px; padding-top: 2px; }
  .keys { background: var(--raised); border-radius: var(--r-card); padding: 4px 0; }
  .row { display: grid; grid-template-columns: minmax(0, 1fr) minmax(0, 1fr) 44px 28px; align-items: center; column-gap: 16px; min-height: 44px; padding: 6px 12px 6px 16px; outline: none; }
  .row + .row { box-shadow: inset 0 1px 0 var(--hair); }
  .th { min-height: 32px; font-size: 12px; color: var(--t3); }
  .cmd { color: var(--t1); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .off .cmd { color: var(--t2); }
  .cell { min-width: 0; display: flex; align-items: center; gap: 4px 8px; flex-wrap: wrap; }
  .kc { display: flex; align-items: center; gap: 4px; flex-wrap: wrap; min-height: 30px; margin-left: -4px; padding: 0 4px; border-radius: var(--r-ctl); transition: background-color var(--fast) var(--ease); }
  .kc:hover { background: var(--fill); }
  kbd { display: inline-grid; place-items: center; min-width: 22px; height: 22px; padding: 0 6px; background: var(--fill); color: var(--t1); box-shadow: inset 0 -1px 0 rgb(0 0 0 / .28); }
  .kc:hover kbd { background: var(--fill-hover); }
  .off kbd { background: none; color: var(--t3); box-shadow: inset 0 0 0 1px var(--hair); }
  .rec { background: color-mix(in srgb, var(--acc) 7%, transparent); }
  .recbox { flex: 1; min-width: 0; display: flex; align-items: center; gap: 8px; height: 30px; padding: 0 6px 0 10px; border-radius: var(--r-ctl); box-shadow: inset 0 0 0 1.5px var(--acc); background: var(--well); color: var(--acc-t); white-space: nowrap; overflow: hidden; }
  .recbox.refused { color: var(--warn); white-space: normal; height: auto; min-height: 30px; padding-block: 4px; }
  .caret { flex: none; width: 1px; height: 14px; background: var(--acc-t); }
  .recbox kbd { margin-left: auto; color: var(--t3); background: var(--fill); }
  .conflict { flex-basis: 100%; display: flex; align-items: center; gap: 6px; font-size: 12px; line-height: 16px; color: var(--warn); }
  .conflict :global(svg) { flex: none; }
  .choice { flex-basis: 100%; display: flex; gap: 8px; }
  .none { padding: 12px 16px; color: var(--t3); }
  .row :global(.toggle) { width: 32px; margin-right: 0; }
  @container (max-width: 600px) {
    .head { flex-wrap: wrap; }
    .row { column-gap: 8px; padding-left: 12px; grid-template-columns: minmax(0, 1fr) minmax(0, 1fr) 36px 28px; }
  }
</style>
