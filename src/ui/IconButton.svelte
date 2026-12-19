<script lang="ts">
  import { tip } from './tip'
  import type { IconComponent } from './types'

  let {
    icon: Icon,
    label,
    keys,
    pressed,
    disabled = false,
    hint,
    size = 32,
    onclick,
  }: {
    icon: IconComponent
    label: string
    keys?: string
    pressed?: boolean
    disabled?: boolean
    hint?: string
    size?: 28 | 32
    onclick?: (e: MouseEvent) => void
  } = $props()
</script>

<button
  class="icon"
  style:--size="{size}px"
  aria-label={label}
  aria-pressed={pressed}
  use:tip={{ text: disabled && hint ? hint : label, keys }}
  {disabled}
  {onclick}
>
  <Icon size={16} strokeWidth={1.5} />
</button>

<style>
  .icon {
    flex: none;
    width: var(--size);
    height: var(--size);
    display: grid;
    place-items: center;
    border-radius: var(--r-ctl);
    color: var(--t3);
    transition: background-color var(--fast) var(--ease), color var(--fast) var(--ease);
  }
  .icon:disabled { opacity: .4; cursor: default; }
  .icon:hover:not(:disabled) { background: var(--raised); color: var(--t1); }
  .icon[aria-pressed='true'] { background: var(--raised); color: var(--t1); box-shadow: inset 0 1px 0 rgb(255 255 255 / .06); }
</style>
