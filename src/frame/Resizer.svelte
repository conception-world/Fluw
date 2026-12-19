<script lang="ts">
  let {
    axis,
    value,
    min,
    max,
    fallback,
    label,
    onchange,
  }: { axis: 'x' | 'y'; value: number; min: number; max: number; fallback: number; label: string; onchange: (v: number) => void } = $props()

  let start: { pos: number; value: number } | null = null

  const clamp = (v: number) => Math.round(Math.min(max, Math.max(min, v)))
  const at = (e: PointerEvent) => (axis === 'x' ? e.clientX : e.clientY)

  function down(e: PointerEvent) {
    ;(e.currentTarget as HTMLElement).setPointerCapture(e.pointerId)
    start = { pos: at(e), value }
  }

  function move(e: PointerEvent) {
    if (!start) return
    const delta = at(e) - start.pos
    onchange(clamp(start.value + (axis === 'x' ? delta : -delta)))
  }

  function key(e: KeyboardEvent) {
    const grow = axis === 'x' ? 'ArrowRight' : 'ArrowUp'
    const shrink = axis === 'x' ? 'ArrowLeft' : 'ArrowDown'
    if (e.key === grow) onchange(clamp(value + 16))
    else if (e.key === shrink) onchange(clamp(value - 16))
    else return
    e.preventDefault()
  }
</script>

<!-- svelte-ignore a11y_no_noninteractive_element_interactions, a11y_no_noninteractive_tabindex -->
<div
  class="resizer {axis}"
  role="separator"
  tabindex="0"
  aria-label={label}
  aria-orientation={axis === 'x' ? 'vertical' : 'horizontal'}
  aria-valuenow={value}
  aria-valuemin={min}
  aria-valuemax={max}
  onpointerdown={down}
  onpointermove={move}
  onpointerup={() => (start = null)}
  onpointercancel={() => (start = null)}
  ondblclick={() => onchange(clamp(fallback))}
  onkeydown={key}
></div>

<style>
  .resizer { position: absolute; z-index: 2; outline: none; }
  .x { top: 0; bottom: 0; right: calc(-1 * var(--gap)); width: var(--gap); cursor: col-resize; }
  .y { left: 0; right: 0; top: calc(-1 * var(--gap)); height: var(--gap); cursor: row-resize; }
  .resizer::after {
    content: '';
    position: absolute;
    inset: 0;
    margin: auto;
    border-radius: 1px;
    transition: background-color var(--fast) var(--ease);
  }
  .x::after { width: 2px; }
  .y::after { height: 2px; }
  .resizer:hover::after, .resizer:active::after, .resizer:focus-visible::after { background: rgb(143 176 255 / .5); }
</style>
