<script lang="ts">
  import { Download, ExternalLink } from '@lucide/svelte'
  import Button from '../ui/Button.svelte'
  import AgentTask from '../accounts/AgentTask.svelte'
  import { accounts, afterTerminal, ofProvider, signIn } from '../accounts/accounts.svelte'
  import { agentTask, startInstall } from '../accounts/task.svelte'
  import { openUrl } from './ipc'
  import { toast } from '../ui/toast.svelte'
  import { currentMeta } from './state.svelte'
  import { agentGate, startGates, type Gate } from './gate'

  let { start = false }: { start?: boolean } = $props()

  const WHERE = 'chat'

  const gates = $derived.by<Gate[]>(() => {
    if (!accounts.loaded) return []
    if (start) return startGates(accounts.clis, accounts.list)
    const gate = agentGate(currentMeta(), accounts.clis, accounts.list)
    return gate ? [gate] : []
  })
  const busy = $derived(agentTask.current?.where === WHERE)

  function run(gate: Gate) {
    const action = gate.action
    if (!action) return
    if (action.kind === 'link') return void openUrl(action.url).catch((e) => toast(String(e)))
    if (action.kind === 'install') {
      const cli = accounts.clis.find((c) => c.provider === gate.provider)
      if (cli) startInstall(cli, WHERE, afterTerminal)
      return
    }
    const first = ofProvider(gate.provider)[0]
    if (first) void signIn(first.id, WHERE)
  }

  const label = (gate: Gate) => (gate.action?.kind === 'link' ? gate.action.label : gate.action?.kind === 'install' ? 'Install' : 'Sign in')
</script>

{#if gates.length || busy}
  <div class="card" role="group" aria-label="Agent setup">
    {#each gates as gate (gate.provider)}
      <div class="row">
        <div class="copy">
          <div class="title">{gate.title}</div>
          <div class="sub">{gate.text}</div>
        </div>
        {#if gate.action}
          <Button
            variant="primary"
            icon={gate.action.kind === 'link' ? ExternalLink : gate.action.kind === 'install' ? Download : undefined}
            disabled={busy}
            onclick={() => run(gate)}>{label(gate)}</Button
          >
        {/if}
      </div>
    {/each}
    <AgentTask where={WHERE} />
  </div>
{/if}

<style>
  .card { margin-bottom: 8px; padding: 12px; border-radius: var(--r-card); background: var(--raised); display: flex; flex-direction: column; gap: 12px; }
  .row { display: flex; align-items: center; gap: 8px; }
  .copy { flex: 1; min-width: 0; }
  .title { font-size: 13px; line-height: 20px; color: var(--t1); }
  .sub { font-size: 12px; line-height: 16px; color: var(--t3); }
</style>
