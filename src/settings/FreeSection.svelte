<script lang="ts">
  import { ChevronDown, ExternalLink, Plus, TriangleAlert } from '@lucide/svelte'
  import { onMount, tick } from 'svelte'
  import { openUrl } from '../chat/ipc'
  import { addKey, free, loadModels, removeKey, restart, serviceName, watchFree } from '../free/free.svelte'
  import type { FreeKey, FreeModel } from '../free/ipc'
  import ModelPicker from '../free/ModelPicker.svelte'
  import { addFavorite, favoriteModels, missingHint, removeFavorite } from '../free/models'
  import type { MenuItem } from '../lib/menu'
  import Button from '../ui/Button.svelte'
  import Menu from '../ui/Menu.svelte'
  import Toggle from '../ui/Toggle.svelte'
  import { toast } from '../ui/toast.svelte'
  import { tip } from '../ui/tip'
  import { saveSettings, settings } from './store.svelte'

  let dialog = $state<HTMLDialogElement>()
  let platform = $state('')
  let values = $state<string[]>([])
  let busy = $state(false)
  let menu = $state<{ x: number; y: number; label: string; items: MenuItem[] } | null>(null)
  let picking = $state(false)

  const favorites = $derived(favoriteModels(settings.value.freeFavorites, free.models))
  const chosen = $derived(free.providers.find((p) => p.platform === platform))
  const fields = $derived(chosen?.fields.length ? chosen.fields : ['API key'])
  const parts = $derived(fields.map((_, i) => (values[i] ?? '').trim()))
  const ready = $derived(!!platform && parts.every(Boolean))

  const phase = $derived(free.status?.phase)
  const running = $derived(phase?.kind === 'running')

  onMount(() => {
    void loadModels()
    return watchFree()
  })

  const router = $derived.by(() => {
    const p = phase
    if (!p) return 'checking'
    if (p.kind === 'running') return `running · ${p.requestsToday.toLocaleString('en-US')} requests in the last 24h · ${p.fallbacksToday} fallbacks`
    if (p.kind === 'crashed') return `stopped · ${p.message}`
    if (p.kind === 'noNode') return 'needs Node.js'
    if (p.kind === 'missing') return 'not built'
    return p.kind
  })

  async function openAdd() {
    platform = free.providers[0]?.platform ?? ''
    values = []
    dialog?.showModal()
    await tick()
    dialog?.querySelector<HTMLInputElement>('input')?.focus()
  }

  async function submit() {
    if (busy || !ready) return
    busy = true
    const ok = await addKey(platform, parts.join(':'), '')
    busy = false
    if (!ok) return
    values = []
    dialog?.close()
  }

  function context(e: MouseEvent, key: FreeKey) {
    e.preventDefault()
    menu = { x: e.clientX, y: e.clientY, label: 'Key actions', items: [{ label: 'Remove', run: () => void removeKey(key) }] }
  }

  function favoriteContext(e: MouseEvent, model: FreeModel) {
    e.preventDefault()
    menu = {
      x: e.clientX,
      y: e.clientY,
      label: 'Favorite actions',
      items: [{ label: 'Remove from favorites', run: () => void saveSettings((s) => ({ ...s, freeFavorites: removeFavorite(s.freeFavorites, model.id) })) }],
    }
  }

  const link = (url: string) => void openUrl(url).catch((e) => toast(String(e)))
</script>

<section>
  <h2>Free models</h2>
  <p class="lead">Runs on free tiers through the built-in FreeLLMAPI router. Add a key for each service you want in the pool</p>

  {#if phase?.kind === 'noNode'}
    <div class="notice warn">
      <TriangleAlert size={16} strokeWidth={1.5} />
      <span>Node.js isn't installed. The router needs it to run</span>
      <span class="right"><Button variant="ghost" icon={ExternalLink} onclick={() => link('https://nodejs.org/en/download')}>Install Node.js</Button></span>
    </div>
  {:else if phase?.kind === 'missing'}
    <div class="notice warn">
      <TriangleAlert size={16} strokeWidth={1.5} />
      <span>The router isn't built yet. Run <code>npm run freellm</code> in the Fluw folder, then restart it</span>
    </div>
  {/if}

  <div class="rows keys">
    {#each free.keys as key (key.id)}
      <div class="row" role="group" aria-label="{serviceName(key.platform)} key" oncontextmenu={(e) => context(e, key)}>
        <span class="svc">{serviceName(key.platform)}</span>
        <span class="key">{key.masked}</span>
        <span class="use" title={key.used}>{key.used}</span>
        <Button variant="ghost" onclick={() => void removeKey(key)}>Remove</Button>
      </div>
    {/each}
    <div class="row">
      <span class="svc quiet">Add a service</span>
      <span class="key"></span>
      <Button variant="primary" icon={Plus} disabled={!running} hint="The router isn't running" onclick={openAdd}>Add key</Button>
    </div>
  </div>

  <div class="rows">
    <div class="row">
      <div class="txt"><b>Favorite models</b><span>Listed in the model menu of Free chats. Right-click one to remove it</span></div>
      <Button variant="ghost" icon={Plus} onclick={() => (picking = true)}>Add model</Button>
    </div>
    {#each favorites as model (model.id)}
      <div class="row fav" role="group" tabindex="-1" aria-label={model.name} oncontextmenu={(e) => favoriteContext(e, model)}>
        <span class="fname" class:off={!model.available} title={model.name}>{model.name}</span>
        <span class="fsvc" title={model.platforms.join(' · ')}>{model.platforms.join(' · ')}</span>
        {#if !model.available}<span class="nokey" use:tip={missingHint(model)}>No key</span>{/if}
      </div>
    {:else}
      <div class="row fav"><span class="empty">No favorites. Free chats still have Auto and All models</span></div>
    {/each}
  </div>

  <div class="rows">
    <div class="row">
      <div class="txt"><b>Fluw's own tasks</b><span>Chat titles, commit messages, summaries and error explanations</span></div>
      <Toggle label="Fluw's own tasks" pressed={settings.value.freeFluwTasks} onclick={() => void saveSettings((s) => ({ ...s, freeFluwTasks: !s.freeFluwTasks }))}>{settings.value.freeFluwTasks ? 'On' : 'Off'}</Toggle>
    </div>
    <div class="row">
      <div class="txt"><b>Router</b><span class="mono">{router}</span></div>
      <Button variant="ghost" onclick={() => void restart()}>Restart</Button>
    </div>
  </div>
</section>

{#if menu}
  <Menu items={menu.items} x={menu.x} y={menu.y} label={menu.label} onclose={() => (menu = null)} />
{/if}

{#if picking}
  <ModelPicker
    models={free.models}
    label="Add a favorite model"
    blocked={(m) => (settings.value.freeFavorites.includes(m.id) ? 'Already a favorite' : '')}
    onpick={(m) => void saveSettings((s) => ({ ...s, freeFavorites: addFavorite(s.freeFavorites, m.id) }))}
    onclose={() => (picking = false)}
  />
{/if}

<dialog
  bind:this={dialog}
  aria-labelledby="free-add-title"
  onkeydown={(e) => {
    if (e.key === 'Enter' && !(e.target instanceof HTMLButtonElement)) {
      e.preventDefault()
      void submit()
    }
  }}
>
  <h2 id="free-add-title">Add a free key</h2>
  <label>
    <span>Service</span>
    <span class="sel">
      <select bind:value={platform} onchange={() => (values = [])}>
        {#each free.providers as p (p.platform)}<option value={p.platform}>{p.name}</option>{/each}
      </select>
      <ChevronDown size={14} strokeWidth={1.5} />
    </span>
  </label>
  {#if chosen}
    <div class="about">
      <span>{chosen.free}</span>
      <Button variant="ghost" icon={ExternalLink} onclick={() => link(chosen.url)}>Get a key</Button>
    </div>
  {/if}
  {#each fields as field, i (field)}
    <label>
      <span>{field}</span>
      <input type={/key|token/i.test(field) ? 'password' : 'text'} autocomplete="off" spellcheck="false" bind:value={values[i]} />
    </label>
  {/each}
  <div class="actions">
    <Button variant="ghost" keys="Esc" onclick={() => dialog?.close()}>Cancel</Button>
    <Button variant="primary" keys="Enter" disabled={busy || !ready} onclick={submit}>Add key</Button>
  </div>
</dialog>

<style>
  section { margin-bottom: 40px; }
  h2 { font-size: 15px; font-weight: 500; margin: 0 0 4px; }
  .lead { margin: 0 0 16px; color: var(--t2); }
  .rows { background: var(--raised); border-radius: var(--r-card); padding: 4px 0; margin-bottom: 12px; }
  .row { display: flex; align-items: center; gap: 12px; min-height: 48px; padding: 8px 16px; }
  .txt { flex: 1; min-width: 0; }
  .txt b { font-weight: 500; display: block; }
  .txt span { color: var(--t3); font-size: 12px; }
  .mono { font-family: var(--font-code); font-variant-numeric: tabular-nums; }
  .keys .row { min-height: 44px; }
  .svc { flex: 0 1 160px; min-width: 0; font-weight: 500; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .svc.quiet { color: var(--t3); font-weight: 400; }
  .key { flex: 1 1 80px; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font: 12px var(--font-code); color: var(--t3); }
  .use { flex: 0 1 240px; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; text-align: right; font: 12px var(--font-code); color: var(--t3); }
  .fav { min-height: 36px; padding: 0 16px; }
  .fname { flex: 0 1 240px; min-width: 0; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .fname.off { color: var(--t3); }
  .fsvc { flex: 1; min-width: 0; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; color: var(--t3); font-size: 12px; }
  .nokey { color: var(--t3); font-size: 12px; }
  .empty { color: var(--t3); }
  .notice { display: flex; align-items: center; gap: 10px; padding: 6px 8px 6px 16px; min-height: 44px; border-radius: var(--r-card); background: var(--raised); margin-bottom: 12px; color: var(--t2); }
  .notice :global(svg) { color: var(--acc-t); flex: none; }
  .notice.warn :global(svg) { color: var(--warn); }
  .notice code { font: 12px var(--font-code); color: var(--t1); }
  .right { margin-left: auto; }
  dialog { width: min(420px, 92vw); padding: 20px; border: 0; border-radius: var(--r-box); background: var(--raised); color: var(--t1); box-shadow: inset 0 0 0 1px var(--hair), 0 16px 48px rgb(0 0 0 / .5); }
  dialog::backdrop { background: rgb(0 0 0 / .5); }
  dialog h2 { margin-bottom: 16px; }
  label { display: block; margin-bottom: 12px; }
  label > span:first-child { display: block; color: var(--t2); font-size: 12px; margin-bottom: 4px; }
  select, input { width: 100%; height: 32px; border: 0; border-radius: var(--r-ctl); background: var(--well); color: var(--t1); font: 13px var(--font-ui); padding: 0 10px; box-shadow: inset 0 0 0 1px var(--hair); outline: none; }
  input { font-family: var(--font-code); font-size: 12px; }
  select:focus-visible, input:focus-visible { box-shadow: inset 0 0 0 1px var(--acc); }
  .sel { position: relative; display: block; }
  select { appearance: none; padding-right: 28px; }
  .sel :global(svg) { position: absolute; right: 10px; top: 9px; color: var(--t3); pointer-events: none; }
  .about { display: flex; align-items: center; gap: 8px; margin: -4px 0 12px; color: var(--t3); font-size: 12px; }
  .about span { flex: 1; min-width: 0; }
  .actions { display: flex; justify-content: flex-end; gap: 8px; margin-top: 20px; }
</style>
