<script lang="ts">
  import { onMount } from 'svelte'
  import { Terminal } from '@xterm/xterm'
  import { FitAddon } from '@xterm/addon-fit'
  import '@xterm/xterm/css/xterm.css'
  import Button from '../ui/Button.svelte'
  import Menu from '../ui/Menu.svelte'
  import { ask } from '../chat/state.svelte'
  import { terminalBlock } from '../chat/ask'
  import { toast } from '../ui/toast.svelte'
  import { matches } from '../lib/keys'
  import { bound } from '../lib/commands.svelte'
  import type { MenuItem } from '../lib/menu'
  import { onTermData, onTermExit, termClose, termOpen, termResize, termWrite } from './ipc'
  import { restartTerminal, type TermTab } from './terminals.svelte'
  import { settings } from '../settings/store.svelte'
  import { openUrl } from '../chat/ipc'
  import { findLinks } from './links'

  let { tab, visible }: { tab: TermTab; visible: boolean } = $props()

  let host = $state<HTMLDivElement>()
  let term = $state.raw<Terminal>()
  let menu = $state<{ x: number; y: number; items: MenuItem[] } | null>(null)
  const fit = new FitAddon()

  const token = (name: string) => getComputedStyle(document.documentElement).getPropertyValue(name).trim()

  const refit = () => {
    if (host && host.offsetHeight > 0 && host.offsetWidth > 0) fit.fit()
  }

  function theme() {
    return {
      background: token('--surface'),
      foreground: token('--t1'),
      cursor: token('--acc-t'),
      cursorAccent: token('--surface'),
      selectionBackground: `${token('--acc')}66`,
      red: token('--bad'),
      brightRed: token('--bad-hover'),
      green: token('--good'),
      brightGreen: token('--good'),
      yellow: token('--warn'),
      brightYellow: token('--warn'),
      blue: token('--syn-bi'),
      brightBlue: token('--syn-bi'),
      magenta: token('--syn-fn'),
      brightMagenta: token('--syn-fn'),
    }
  }

  function openMenu(e: MouseEvent) {
    e.preventDefault()
    const t = term
    if (!t) return
    menu = {
      x: e.clientX,
      y: e.clientY,
      items: [
        { label: 'Copy', disabled: !t.hasSelection(), run: () => void navigator.clipboard.writeText(t.getSelection()).catch(() => toast("Couldn't copy")) },
        ...(t.hasSelection() ? [{ label: 'Ask the AI', run: () => void ask({ text: terminalBlock(t.getSelection()) }).catch((e) => toast(String(e))) }] : []),
        { label: 'Paste', run: () => void navigator.clipboard.readText().then((text) => t.paste(text)).catch(() => toast("Couldn't paste")) },
        { label: 'Clear', run: () => t.clear() },
      ],
    }
  }

  onMount(() => {
    let gone = false
    let t: Terminal | undefined
    let observer: ResizeObserver | undefined
    const fontReady = Promise.race([document.fonts.load("13px 'IBM Plex Mono'"), new Promise((r) => setTimeout(r, 3000))])
    void fontReady.catch(() => {}).then(() => {
      if (gone) return
      t = new Terminal({
        fontFamily: "'IBM Plex Mono', ui-monospace, monospace",
        fontSize: settings.value.appearance.codeSize,
        theme: theme(),
        cursorBlink: !matchMedia('(prefers-reduced-motion: reduce)').matches,
        scrollback: 5000,
        minimumContrastRatio: 4.5,
      })
      const instance = t
      instance.loadAddon(fit)
      instance.open(host!)
      instance.attachCustomKeyEventHandler((e) => {
        if (e.type !== 'keydown') return true
        const mod = e.ctrlKey || e.metaKey
        if (mod && !e.shiftKey && !e.altKey && e.key.toLowerCase() === 'c' && instance.hasSelection()) {
          void navigator.clipboard.writeText(instance.getSelection()).catch(() => toast("Couldn't copy"))
          return false
        }
        if (mod && !e.altKey && e.key.toLowerCase() === 'v') return false
        return !(mod && bound().some((s) => matches(e, s.keys)))
      })
      instance.registerLinkProvider({
        provideLinks(y, callback) {
          const buffer = instance.buffer.active
          let first = y - 1
          while (first > 0 && buffer.getLine(first)?.isWrapped) first--
          let last = y - 1
          while (buffer.getLine(last + 1)?.isWrapped) last++
          const rows: string[] = []
          for (let i = first; i <= last; i++) rows.push(buffer.getLine(i)?.translateToString(i === last) ?? '')
          const links = findLinks(rows, instance.cols, first + 1)
            .filter((link) => link.start.y <= y && link.end.y >= y)
            .map((link) => ({ range: { start: link.start, end: link.end }, text: link.url, activate: () => void openUrl(link.url).catch((e) => toast(String(e))) }))
          callback(links.length ? links : undefined)
        },
      })
      instance.onData((d) => {
        if (!tab.exited) termWrite(tab.ptyId, d).catch(() => {})
      })
      instance.onResize(({ cols, rows }) => {
        if (!tab.exited) termResize(tab.ptyId, cols, rows).catch(() => {})
      })
      observer = new ResizeObserver(refit)
      observer.observe(host!)
      term = instance
    }).catch((e) => {
      tab.exited = true
      toast(String(e))
    })
    return () => {
      gone = true
      observer?.disconnect()
      t?.dispose()
    }
  })

  let seen = $state(false)
  $effect(() => {
    if (visible) seen = true
  })

  $effect(() => {
    const ptyId = tab.ptyId
    const t = term
    if (!t || (!seen && !tab.startup)) return
    let dead = false
    t.reset()
    const subscriptions = [onTermData(ptyId, (d) => t.write(d)), onTermExit(ptyId, () => {
      tab.exited = true
      tab.onEnd?.()
    })]
    Promise.all(subscriptions)
      .then(() => {
        if (dead) return
        refit()
        return termOpen(ptyId, t.cols, t.rows).then(() => {
          if (dead) return void termClose(ptyId).catch(() => {})
          if (tab.startup && !tab.started) {
            tab.started = true
            void termWrite(ptyId, `${tab.startup}\r`).catch(() => {})
          }
        })
      })
      .catch((e) => {
        if (dead) return
        tab.exited = true
        toast(String(e))
      })
    return () => {
      dead = true
      subscriptions.forEach((s) => void s.then((off) => off()))
      termClose(ptyId).catch(() => {})
    }
  })

  $effect(() => {
    const size = settings.value.appearance.codeSize
    if (!term || term.options.fontSize === size) return
    term.options.fontSize = size
    refit()
  })

  $effect(() => {
    if (!visible || !term) return
    requestAnimationFrame(() => {
      refit()
      if (!tab.exited) term?.focus()
    })
  })
</script>

<div class="view" hidden={!visible}>
  <div class="host" bind:this={host} oncontextmenu={openMenu} role="presentation"></div>
  {#if tab.exited}
    <div class="exited" role="status">
      <span>Terminal exited</span>
      <Button variant="ghost" onclick={() => restartTerminal(tab.id)}>Restart</Button>
    </div>
  {/if}
</div>
{#if menu}
  <Menu items={menu.items} x={menu.x} y={menu.y} label="Terminal actions" onclose={() => { menu = null; term?.focus() }} />
{/if}

<style>
  .view { flex: 1; min-height: 0; display: flex; flex-direction: column; }
  .view[hidden] { display: none; }
  .host { flex: 1; min-height: 0; padding: 4px 0 0 8px; }
  .exited { height: 36px; flex: none; display: flex; align-items: center; gap: 8px; padding: 0 8px; color: var(--t3); }
</style>
