<script lang="ts">
  import { ExternalLink } from '@lucide/svelte'
  import { onMount } from 'svelte'
  import Button from '../ui/Button.svelte'
  import Menu from '../ui/Menu.svelte'
  import { toast } from '../ui/toast.svelte'
  import type { MenuItem } from '../lib/menu'
  import { gitIdentityGet, gitIdentitySet, type GitIdentity } from './ipc'
  import { GH_TEXT, canSignIn, checkGh, getGh, gh, ghActions, signInGh } from './gh.svelte'

  const FIELDS = [
    { key: 'name', label: 'Name', help: 'Shown as the author of your commits', placeholder: 'Your name' },
    { key: 'email', label: 'Email', help: 'Use the address GitHub knows, or its noreply address', placeholder: 'you@example.com' },
  ] as const

  let saved = $state<GitIdentity | null>(null)
  let draft = $state<GitIdentity>({ name: '', email: '' })
  let error = $state('')
  let menu = $state<{ x: number; y: number; items: MenuItem[] } | null>(null)

  onMount(() => {
    gitIdentityGet()
      .then((id) => {
        saved = id
        draft = { ...id }
      })
      .catch((e) => (error = String(e)))
    void checkGh()
  })

  async function commit(key: keyof GitIdentity) {
    if (!saved || draft[key].trim() === saved[key]) return
    try {
      saved = await gitIdentitySet(draft.name, draft.email)
      draft = { ...saved }
    } catch (e) {
      toast(String(e))
      draft[key] = saved[key]
    }
  }
</script>

<section>
  <h2>Git</h2>
  <p class="lead">Your global identity in git config. It applies to every repository on this computer</p>
  <div class="rows">
    {#each FIELDS as f (f.key)}
      <div class="row">
        <div class="txt"><b>{f.label}</b><span>{error || f.help}</span></div>
        <input
          class="field"
          aria-label={f.label}
          placeholder={f.placeholder}
          spellcheck="false"
          disabled={!saved}
          bind:value={draft[f.key]}
          title={draft[f.key]}
          onblur={() => void commit(f.key)}
          onkeydown={(e) => {
            if (e.key === 'Enter') e.currentTarget.blur()
            if (e.key === 'Escape' && saved) {
              e.stopPropagation()
              draft[f.key] = saved[f.key]
              e.currentTarget.blur()
            }
          }}
        />
      </div>
    {/each}
    <div
      class="row"
      role="group"
      aria-label="GitHub CLI"
      oncontextmenu={(e) => {
        e.preventDefault()
        menu = { x: e.clientX, y: e.clientY, items: ghActions(gh.state) }
      }}
    >
      <div class="txt"><b>GitHub CLI</b><span>{gh.checking || !gh.state ? 'Checking…' : GH_TEXT[gh.state]}</span></div>
      <Button variant="ghost" disabled={gh.checking} onclick={() => void checkGh()}>Check again</Button>
      {#if gh.state === 'missing'}
        <Button icon={ExternalLink} onclick={getGh}>Get GitHub CLI</Button>
      {/if}
      {#if gh.state && canSignIn(gh.state)}
        <Button variant="primary" onclick={signInGh}>Sign in</Button>
      {/if}
    </div>
  </div>
</section>

{#if menu}
  <Menu items={menu.items} x={menu.x} y={menu.y} label="GitHub CLI" onclose={() => (menu = null)} />
{/if}

<style>
  section { margin-bottom: 40px; }
  h2 { font-size: 15px; font-weight: 500; margin: 0 0 4px; }
  .lead { margin: 0 0 16px; color: var(--t2); }
  .rows { background: var(--raised); border-radius: var(--r-card); padding: 4px 0; }
  .row { display: flex; flex-wrap: wrap; align-items: center; gap: 8px 12px; min-height: 48px; padding: 8px 16px; }
  .row + .row { box-shadow: inset 0 1px 0 var(--hair); }
  .txt { flex: 1 1 200px; min-width: 0; }
  .txt b { font-weight: 500; display: block; }
  .txt span { color: var(--t3); font-size: 12px; }
  .field { flex: 0 1 260px; min-width: 160px; height: 28px; padding: 0 10px; border: 0; border-radius: var(--r-ctl); background: var(--well); color: var(--t1); font: inherit; box-shadow: inset 0 0 0 1px var(--hair); outline: none; text-overflow: ellipsis; }
  .field:focus-visible { box-shadow: inset 0 0 0 1px var(--acc); }
  .field::placeholder { color: var(--t3); }
</style>
