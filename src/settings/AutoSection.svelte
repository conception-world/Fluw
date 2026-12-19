<script lang="ts">
  import { ExternalLink } from '@lucide/svelte'
  import { onMount } from 'svelte'
  import Button from '../ui/Button.svelte'
  import { toast } from '../ui/toast.svelte'
  import { openFile } from '../editor/editors.svelte'
  import { AUTO_FILE, ruleLines } from '../agent/auto'
  import { auto, loadRules } from '../agent/auto.svelte'
  import { autoRulesCreate } from '../agent/ipc'

  const lines = $derived(ruleLines(auto.rules))

  onMount(() => void loadRules().catch((e) => toast(String(e))))

  async function open() {
    try {
      await autoRulesCreate()
      await openFile(AUTO_FILE)
    } catch (e) {
      toast(String(e))
    }
  }
</script>

<section>
  <div class="between">
    <h2>Auto</h2>
    <Button icon={ExternalLink} onclick={open}>Open {AUTO_FILE}</Button>
  </div>
  <p class="lead">
    When the operator is Auto, the first rule whose words appear in the prompt picks the agent. No match uses the last line{auto.custom ? '' : '. Using the built-in rules'}
  </p>
  <div class="rules">
    {#each lines as l (l.words)}
      <div><span class="k">{l.words}</span> <span class="c">→</span> <span class="a">{l.to}</span></div>
    {/each}
  </div>
  {#each auto.rules.problems as p (p)}
    <p class="problem">{p}</p>
  {/each}
</section>

<style>
  section { margin-bottom: 40px; }
  .between { display: flex; align-items: center; justify-content: space-between; margin-bottom: 8px; }
  h2 { font-size: 15px; font-weight: 500; margin: 0; }
  .lead { margin: 0 0 16px; color: var(--t2); }
  .rules { white-space: pre; overflow-x: auto; font: 12px/20px var(--font-code); background: var(--well); border-radius: var(--r-card); padding: 12px 16px; color: var(--t2); box-shadow: inset 0 0 0 1px var(--hair); }
  .k { color: var(--t1); }
  .a { color: var(--acc-t); }
  .c { color: var(--t3); }
  .problem { margin: 8px 0 0; font-size: 12px; color: var(--warn); }
</style>
