<script lang="ts">
  import { saveSettings, settings } from './store.svelte'
  import { NIGHT_FIELDS, type NightField } from './night'

  const texts = $state<Record<NightField['key'], string>>({ start: '', ceiling: '', hours: '' })
  const hints = $state<Record<NightField['key'], string>>({ start: '', ceiling: '', hours: '' })
  let editing = $state<NightField['key'] | null>(null)

  $effect(() => {
    const values = settings.value.night
    for (const f of NIGHT_FIELDS) if (editing !== f.key) texts[f.key] = f.show(values)
  })

  async function commit(f: NightField) {
    editing = null
    const current = settings.value.night
    const value = f.parse(texts[f.key])
    if (value === null) {
      hints[f.key] = f.hint
      texts[f.key] = f.show(current)
      return
    }
    hints[f.key] = ''
    const next = { ...current, [f.key]: value }
    if (f.show(next) !== f.show(current)) await saveSettings((s) => ({ ...s, night: next }))
    texts[f.key] = f.show(settings.value.night)
  }
</script>

<section>
  <h2>Night</h2>
  <p class="lead">When queued messages run. The queue itself is in the Tonight view of the sidebar. Fluw must stay open</p>
  <div class="rows">
    {#each NIGHT_FIELDS as f (f.key)}
      <div class="row">
        <div class="txt">
          <b>{f.label}</b>
          <span>{hints[f.key] || f.help}</span>
        </div>
        <input
          class="num"
          class:bad={!!hints[f.key]}
          aria-label={f.label}
          bind:value={texts[f.key]}
          onfocus={() => (editing = f.key)}
          onblur={() => void commit(f)}
          onkeydown={(e) => {
            if (e.key === 'Enter') e.currentTarget.blur()
            if (e.key === 'Escape') {
              e.stopPropagation()
              texts[f.key] = f.show(settings.value.night)
              e.currentTarget.blur()
            }
          }}
        />
      </div>
    {/each}
  </div>
</section>


<style>
  section { margin-bottom: 40px; }
  h2 { font-size: 15px; font-weight: 500; margin: 0 0 4px; }
  .lead { margin: 0 0 16px; color: var(--t2); }
  .rows { background: var(--raised); border-radius: var(--r-card); padding: 4px 0; margin-bottom: 12px; }
  .row { display: flex; align-items: center; gap: 12px; min-height: 48px; padding: 8px 16px; }
  .row + .row { box-shadow: inset 0 1px 0 var(--hair); }
  .txt { flex: 1; min-width: 0; }
  .txt b { font-weight: 500; display: block; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .txt span { color: var(--t3); font-size: 12px; }
  .num { height: 28px; width: 72px; border: 0; border-radius: var(--r-ctl); background: var(--well); color: var(--t1); font: 12px var(--font-code); font-variant-numeric: tabular-nums; text-align: right; padding: 0 10px; box-shadow: inset 0 0 0 1px var(--hair); outline: none; }
  .num:focus-visible { box-shadow: inset 0 0 0 1px var(--acc); }
  .num.bad { box-shadow: inset 0 0 0 1px var(--warn); }
</style>
