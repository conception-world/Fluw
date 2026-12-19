<script lang="ts">
  import Button from '../ui/Button.svelte'
  import { toast } from '../ui/toast.svelte'
  import { createRepository, git } from '../chat/state.svelte'

  let busy = $state(false)

  async function create() {
    busy = true
    try {
      await createRepository()
      toast('Repository created')
    } catch (e) {
      toast(String(e))
    } finally {
      busy = false
    }
  }
</script>

<div class="card" role="group" aria-label="Git repository">
  <div class="copy">
    <div class="title">This project has no git repository</div>
    <div class="sub">Fluw uses it to save restore points before each message</div>
  </div>
  <Button variant="ghost" disabled={busy} onclick={() => (git.dismissed = true)}>Not now</Button>
  <Button variant="primary" disabled={busy} onclick={() => void create()}>Create repository</Button>
</div>

<style>
  .card { display: flex; align-items: center; gap: 8px; margin-bottom: 8px; padding: 12px; border-radius: var(--r-card); background: var(--raised); }
  .copy { flex: 1; min-width: 0; }
  .title { font-size: 13px; line-height: 20px; color: var(--t1); }
  .sub { font-size: 12px; line-height: 16px; color: var(--t3); }
</style>
