<script lang="ts">
  import { formatTokens, parseTokens, saveSettings, settings } from './store.svelte'

  const MIN = 100_000
  const MAX = 10_000_000

  let text = $state(formatTokens(settings.value.warnTokens))
  let hint = $state('')
  let editing = false

  $effect(() => {
    const shown = formatTokens(settings.value.warnTokens)
    if (!editing) text = shown
  })

  async function commit() {
    editing = false
    if (text.trim() === formatTokens(settings.value.warnTokens)) {
      hint = ''
      return
    }
    const value = parseTokens(text)
    if (value === null || value < MIN || value > MAX) {
      hint = `Enter a size from ${formatTokens(MIN)} to ${formatTokens(MAX)}, like 1.5M`
      text = formatTokens(settings.value.warnTokens)
      return
    }
    hint = ''
    if (value !== settings.value.warnTokens) await saveSettings((s) => ({ ...s, warnTokens: value }))
    text = formatTokens(settings.value.warnTokens)
  }
</script>

<section>
  <h2>Conversations</h2>
  <p class="lead">Long conversations get worse answers. Fluw warns once when one passes this size</p>
  <div class="rows">
    <div class="row">
      <div class="txt">
        <b>Warn after</b>
        <span>{hint || `“This chat passed ${formatTokens(settings.value.warnTokens)} tokens. Start a new chat to keep answers sharp”`}</span>
      </div>
      <input
        class="num"
        class:bad={!!hint}
        aria-label="Warn after, in tokens"
        bind:value={text}
        onfocus={() => (editing = true)}
        onblur={commit}
        onkeydown={(e) => {
          if (e.key === 'Enter') e.currentTarget.blur()
          if (e.key === 'Escape') {
            e.stopPropagation()
            text = formatTokens(settings.value.warnTokens)
            e.currentTarget.blur()
          }
        }}
      />
    </div>
  </div>
</section>

<style>
  section { margin-bottom: 40px; }
  h2 { font-size: 15px; font-weight: 500; margin: 0 0 4px; }
  .lead { margin: 0 0 16px; color: var(--t2); }
  .rows { background: var(--raised); border-radius: var(--r-card); padding: 4px 0; }
  .row { display: flex; align-items: center; gap: 12px; min-height: 48px; padding: 8px 16px; }
  .txt { flex: 1; min-width: 0; }
  .txt b { font-weight: 500; display: block; }
  .txt span { color: var(--t3); font-size: 12px; }
  .num { height: 28px; width: 72px; border: 0; border-radius: var(--r-ctl); background: var(--well); color: var(--t1); font: 12px var(--font-code); font-variant-numeric: tabular-nums; text-align: right; padding: 0 10px; box-shadow: inset 0 0 0 1px var(--hair); outline: none; }
  .num:focus-visible { box-shadow: inset 0 0 0 1px var(--acc); }
  .num.bad { box-shadow: inset 0 0 0 1px var(--warn); }
</style>
