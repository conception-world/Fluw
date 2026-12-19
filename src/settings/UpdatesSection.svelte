<script lang="ts">
  import { onMount } from 'svelte'
  import { Download, ExternalLink, RefreshCw } from '@lucide/svelte'
  import Button from '../ui/Button.svelte'
  import { openUrl } from '../chat/ipc'
  import { toast } from '../ui/toast.svelte'
  import { RELEASES, installUpdate, updateCheck, type UpdateCheck } from './update'

  let check = $state<UpdateCheck | null>(null)
  let checking = $state(false)
  let failed = $state('')

  async function run(manual: boolean) {
    checking = true
    failed = ''
    try {
      check = await updateCheck(manual)
    } catch (e) {
      failed = String(e)
    } finally {
      checking = false
    }
  }

  const status = $derived(
    failed ||
      (!check
        ? 'Checking…'
        : check.local
          ? 'This copy was built on this computer. Only the released app updates itself'
          : check.version
            ? `Fluw ${check.version} is available`
            : "You're on the latest version"),
  )

  onMount(() => void run(false))
</script>

<section>
  <h2>Updates</h2>
  <p class="lead">Fluw looks for a new version each time it opens and asks before installing it</p>
  <div class="rows">
    <div class="row">
      <div class="txt">
        <b>Fluw {check?.current ?? ''}</b>
        <span class:warn={!!failed}>{status}</span>
      </div>
      {#if check?.local}
        <Button variant="ghost" icon={ExternalLink} onclick={() => void openUrl(RELEASES).catch((e) => toast(String(e)))}>Releases</Button>
      {:else if check?.version}
        <Button variant="primary" icon={Download} onclick={() => void installUpdate()}>Install and restart</Button>
      {:else}
        <Button variant="ghost" icon={RefreshCw} disabled={checking} onclick={() => void run(true)}>Check now</Button>
      {/if}
    </div>
    {#if check?.version && check.notes}
      <div class="row notes">{check.notes}</div>
    {/if}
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
  .txt span.warn { color: var(--warn); }
  .notes { color: var(--t2); white-space: pre-wrap; min-height: 0; padding-top: 0; }
</style>
