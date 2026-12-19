<script lang="ts">
  import { onMount } from 'svelte'
  import Toggle from '../ui/Toggle.svelte'
  import { toast } from '../ui/toast.svelte'
  import Pick from './Pick.svelte'
  import { shellsList, type Shell } from './ipc'
  import { saveSettings, settings } from './store.svelte'

  const TABS = [2, 4, 8]
  const FALLBACK = 'Windows PowerShell'

  let shells = $state<Shell[]>([])

  const editor = $derived(settings.value.editor)
  const chosen = $derived(shells.find((s) => s.path === editor.shell) ?? shells.find((s) => s.name === FALLBACK))

  onMount(() => void shellsList().then((list) => (shells = list)).catch((e) => toast(String(e))))

  const set = (change: Partial<typeof editor>) => void saveSettings((s) => ({ ...s, editor: { ...s.editor, ...change } }))
</script>

<section>
  <h2>Editor and terminal</h2>
  <p class="lead">Text size is in Appearance</p>
  <div class="rows">
    <div class="row">
      <div class="txt"><b>Tab size</b><span>How many spaces a tab takes in the editor</span></div>
      <Pick label="Tab size" text="{editor.tabSize} spaces" items={TABS.map((n) => ({ label: `${n} spaces`, checked: n === editor.tabSize, run: () => set({ tabSize: n }) }))} />
    </div>
    <div class="row">
      <div class="txt"><b>Word wrap</b><span>Long lines wrap at the edge of the editor instead of scrolling sideways</span></div>
      <Toggle label="Word wrap" pressed={editor.wordWrap} onclick={() => set({ wordWrap: !editor.wordWrap })}>{editor.wordWrap ? 'On' : 'Off'}</Toggle>
    </div>
    <div class="row">
      <div class="txt"><b>Shell</b><span title={chosen?.path}>{shells.length ? 'New terminals open with it' : 'Looking for shells…'}</span></div>
      <Pick label="Shell" text={chosen?.name ?? FALLBACK} items={shells.map((s) => ({ label: s.name, checked: s === chosen, run: () => set({ shell: s.path }) }))} />
    </div>
  </div>
</section>

<style>
  section { margin-bottom: 40px; }
  h2 { font-size: 15px; font-weight: 500; margin: 0 0 4px; }
  .lead { margin: 0 0 16px; color: var(--t2); }
  .rows { background: var(--raised); border-radius: var(--r-card); padding: 4px 0; }
  .row { display: flex; align-items: center; gap: 12px; min-height: 48px; padding: 8px 16px; }
  .row + .row { box-shadow: inset 0 1px 0 var(--hair); }
  .txt { flex: 1; min-width: 0; }
  .txt b { font-weight: 500; display: block; }
  .txt span { color: var(--t3); font-size: 12px; }
  .row :global(.toggle) { width: 32px; margin-right: 0; }
</style>
