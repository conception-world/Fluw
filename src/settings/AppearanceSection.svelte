<script lang="ts">
  import Pick from './Pick.svelte'
  import { CODE_SIZE } from './ipc'
  import { saveSettings, settings } from './store.svelte'

  const ZOOMS = [80, 90, 100, 110, 125, 150]
  const SIZES = Array.from({ length: CODE_SIZE.max - CODE_SIZE.min + 1 }, (_, i) => CODE_SIZE.min + i)

  const zoom = $derived(settings.value.appearance.zoom)
  const codeSize = $derived(settings.value.appearance.codeSize)

  const setZoom = (value: number) => void saveSettings((s) => ({ ...s, appearance: { ...s.appearance, zoom: value } }))
  const setCodeSize = (value: number) => void saveSettings((s) => ({ ...s, appearance: { ...s.appearance, codeSize: value } }))
</script>

<section>
  <h2>Appearance</h2>
  <p class="lead">Changes apply right away to every Fluw window</p>
  <div class="rows">
    <div class="row">
      <div class="txt"><b>Interface size</b><span>Text, buttons and panels. The default is 100%</span></div>
      <Pick label="Interface size" text="{zoom}%" items={ZOOMS.map((v) => ({ label: `${v}%`, checked: v === zoom, run: () => setZoom(v) }))} />
    </div>
    <div class="row">
      <div class="txt"><b>Code size</b><span>Editor and terminal. The default is 13 px</span></div>
      <Pick label="Code size" text="{codeSize} px" items={SIZES.map((v) => ({ label: `${v} px`, checked: v === codeSize, run: () => setCodeSize(v) }))} />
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
</style>
