<script lang="ts">
  import { Check } from '@lucide/svelte'
  import Button from '../ui/Button.svelte'
  import DiffLines from './DiffLines.svelte'
  import { answers, describe, diff, relative } from './tools'
  import type { Question } from './tools'
  import { isLuau, markdown } from './text'
  import { chatReply } from './ipc'
  import { chats } from './state.svelte'
  import { clip } from './view'
  import { project } from '../lib/ipc'
  import { toast } from '../ui/toast.svelte'
  import type { Ask } from './types'

  const LIMIT = 12
  const MCP = /^mcp__(.+?)__(.+)$/

  let { ask, active }: { ask: Ask; active: boolean } = $props()

  let card = $state<HTMLDivElement>()

  let denying = $state(false)
  let why = $state('')
  let picked = $state<string[][]>([])
  let other = $state<string[]>([])
  let sending = $state(false)
  let touched = $state(-1)

  const str = (v: unknown) => (typeof v === 'string' ? v : '')
  const isQuestion = $derived(ask.tool === 'AskUserQuestion')
  const isPlan = $derived(ask.tool === 'ExitPlanMode')
  const questions = $derived(
    (Array.isArray(ask.input.questions) ? (ask.input.questions as Partial<Question>[]) : []).map(
      (q): Question => ({
        question: str(q.question),
        header: str(q.header),
        multiSelect: !!q.multiSelect,
        options: (Array.isArray(q.options) ? q.options : []).map((o) => ({ label: str(o.label), description: str(o.description) })),
      }),
    ),
  )
  const tool = $derived({ kind: 'tool' as const, id: ask.requestId, name: ask.tool, input: ask.input, images: [] })
  const path = $derived(str(ask.input.file_path))
  const file = $derived(relative(path, project ?? ''))
  const mcp = $derived(MCP.exec(ask.tool))
  const lines = $derived(diff(tool))
  const shown = $derived((lines ?? []).slice(0, LIMIT))
  const hidden = $derived((lines ?? []).length - shown.length)
  const title = $derived.by(() => {
    if (isQuestion) return 'Answer a question?'
    if (isPlan) return 'Approve this plan?'
    if (ask.tool === 'Bash') return 'Run a command?'
    if (ask.tool === 'Write') return `Create ${file}?`
    if (ask.tool === 'Edit' || ask.tool === 'MultiEdit') return `Edit ${file}?`
    if (ask.tool === 'ApplyPatch') return 'Apply these changes?'
    if (mcp) return `Use ${mcp[1]} · ${mcp[2]}?`
    return `Use ${ask.tool}?`
  })
  const target = $derived(isQuestion ? 'the questions' : isPlan ? 'the plan' : describe(tool).target || ask.tool)
  const result = $derived(answers(questions, picked, other))
  const unanswered = $derived(questions.findIndex((_, i) => !(picked[i]?.length || other[i]?.trim())))
  const targetQ = $derived(touched >= 0 && questions[touched]?.multiSelect ? touched : Math.max(0, unanswered))
  const verdict = $derived(ask.state === 'allowed' ? 'Allowed' : 'Denied')

  async function reply(allow: boolean, input?: object, message?: string) {
    const id = chats.current
    if (!id || sending) return
    sending = true
    try {
      await chatReply(id, ask.requestId, allow, input, message)
    } catch (e) {
      toast(String(e))
    } finally {
      sending = false
    }
  }

  const deny = () => void reply(false, undefined, why.trim() || (isPlan ? 'Keep planning' : undefined))
  const allow = () => void reply(true, ask.input)
  const submit = () => result && void reply(true, { ...ask.input, answers: result })
  const skip = () => void reply(false, undefined, 'The person chose not to answer')

  function pick(q: number, label: string) {
    touched = q
    const next = [...picked]
    const cur = next[q] ?? []
    if (questions[q].multiSelect) next[q] = cur.includes(label) ? cur.filter((l) => l !== label) : [...cur, label]
    else {
      next[q] = [label]
      other[q] = ''
    }
    picked = next
  }

  const has = (q: number, label: string) => (picked[q] ?? []).includes(label)

  function onKey(e: KeyboardEvent) {
    if (!active || ask.state !== 'open' || e.defaultPrevented || e.repeat || !card?.getClientRects().length) return
    if (e.ctrlKey || e.metaKey || e.altKey || document.querySelector('dialog[open], [role="menu"]')) return
    const el = e.target as HTMLElement | null
    const field = el?.closest<HTMLInputElement | HTMLTextAreaElement>('input, textarea, select, [contenteditable]')
    if (field && !(field.hasAttribute('data-composer') && !field.value)) return
    if (e.key === 'Enter' && el?.closest('button')) return
    if (denying) return
    if (isQuestion) {
      if (e.key === 'Enter' && result) submit()
      else if (e.key === 'Escape') skip()
      else if (/^[1-9]$/.test(e.key)) {
        const q = targetQ
        const opt = questions[q]?.options[Number(e.key) - 1]
        if (!opt) return
        pick(q, opt.label)
      } else return
    } else if (e.key === 'Enter') allow()
    else if (e.key === 'Escape') denying = true
    else return
    e.preventDefault()
  }

  function otherKey(e: KeyboardEvent) {
    if (e.key === 'Enter' && result) {
      e.preventDefault()
      submit()
    }
  }

  function whyKey(e: KeyboardEvent) {
    if (e.key === 'Enter') {
      e.preventDefault()
      deny()
    } else if (e.key === 'Escape') {
      e.preventDefault()
      denying = false
    }
  }

  function noLinks(e: MouseEvent) {
    if ((e.target as HTMLElement).closest('a')) e.preventDefault()
  }

  const focus = (el: HTMLElement) => el.focus()
</script>

<svelte:window onkeydown={onKey} />

{#if ask.state !== 'open'}
  <div class="step">
    {#if ask.state === 'expired'}The {ask.tool} request expired{:else}<Check size={14} strokeWidth={1.5} />{verdict} <span class="target">{target}</span>{/if}
  </div>
{:else}
  <div class="ask" bind:this={card}>
    <h3>{title}</h3>
    {#if isQuestion}
      {#each questions as q, qi (qi)}
        <div class="q">
          {#if q.header}<span class="head">{q.header}</span>{/if}
          <span class="question">{q.question}</span>
          <div class="opts">
            {#each q.options as o, oi (oi)}
              <button class="opt" class:on={has(qi, o.label)} onclick={() => pick(qi, o.label)}>
                <span class="mark" class:box={q.multiSelect} class:on={has(qi, o.label)}>
                  {#if has(qi, o.label)}<Check size={10} strokeWidth={2} />{/if}
                </span>
                <span class="label">{o.label}{#if o.description}<span class="desc">{o.description}</span>{/if}</span>
                {#if active && qi === targetQ && oi < 9}<kbd>{oi + 1}</kbd>{/if}
              </button>
            {/each}
            <input class="free" placeholder="Other" bind:value={other[qi]} onfocus={() => (touched = qi)} onkeydown={otherKey} />
          </div>
        </div>
      {/each}
      <div class="row">
        <Button variant="primary" keys="Enter" disabled={!result || sending} onclick={submit}>Answer</Button>
        <Button keys="Esc" disabled={sending} onclick={skip}>Skip</Button>
      </div>
    {:else}
      {#if isPlan}
        <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
        <div class="plan" onclick={noLinks}>{@html markdown(str(ask.input.plan))}</div>
      {:else if ask.tool === 'Bash'}
        <pre>{str(ask.input.command)}</pre>
      {:else if lines}
        <div class="diff">
          <DiffLines lines={shown} numbered={ask.tool === 'Write'} highlight={isLuau(path)} />
          {#if hidden > 0}<span class="more">{hidden} more {hidden === 1 ? 'line' : 'lines'}</span>{/if}
        </div>
      {:else}
        <pre>{clip(JSON.stringify(ask.input))}</pre>
      {/if}
      {#if denying}
        <input
          class="free"
          placeholder={isPlan ? 'What should change?' : 'Tell the agent why'}
          bind:value={why}
          onkeydown={whyKey}
          use:focus
        />
      {/if}
      <div class="row">
        {#if isPlan}
          <Button variant="primary" keys="Enter" disabled={sending} onclick={allow}>Approve plan</Button>
          <Button keys="Esc" disabled={sending} onclick={() => (denying ? deny() : (denying = true))}>Keep planning</Button>
        {:else}
          <Button variant="primary" keys="Enter" disabled={sending} onclick={allow}>Allow</Button>
          <Button keys="Esc" disabled={sending} onclick={() => (denying ? deny() : (denying = true))}>Deny</Button>
          {#if ask.tool === 'Bash' && str(ask.input.description)}
            <span class="grow"></span>
            <span class="why">{str(ask.input.description)}</span>
          {/if}
        {/if}
      </div>
    {/if}
  </div>
{/if}

<style>
  .ask { border-radius: var(--r-card); background: var(--raised); box-shadow: inset 0 0 0 1px var(--hair); padding: 16px; display: flex; flex-direction: column; gap: 12px; }
  h3 { margin: 0; font: 500 14px/20px var(--font-ui); overflow-wrap: anywhere; }
  pre { margin: 0; padding: 8px 12px; border-radius: var(--r-ctl); background: var(--well); font: 12.5px/20px var(--font-code); color: var(--t1); white-space: pre-wrap; overflow-wrap: anywhere; max-height: 240px; overflow: auto; user-select: text; }
  .diff { border-radius: var(--r-ctl); background: var(--well); overflow: hidden; }
  .more { display: block; padding: 0 12px 8px; font-size: 12px; color: var(--t3); }
  .row { display: flex; flex-wrap: wrap; gap: 8px; align-items: center; }
  .grow { flex: 1; }
  .why { font-size: 13px; color: var(--t3); min-width: 0; max-width: 100%; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .free { height: 32px; padding: 0 12px; border-radius: var(--r-ctl); border: 0; outline: none; background: var(--well); color: var(--t1); font-size: 13px; }
  .free::placeholder { color: var(--t3); }
  .free:focus-visible { box-shadow: inset 0 0 0 1px var(--acc-t); outline: none; }
  .q { display: flex; flex-direction: column; gap: 4px; }
  .head { font-size: 12px; line-height: 16px; color: var(--t3); }
  .question { font-size: 13px; line-height: 20px; color: var(--t1); }
  .opts { display: flex; flex-direction: column; gap: 2px; margin-top: 4px; }
  .opt { display: flex; align-items: flex-start; gap: 8px; padding: 6px 8px; border-radius: var(--r-ctl); text-align: left; font-size: 13px; line-height: 20px; transition: background-color var(--fast) var(--ease); }
  .opt:hover { background: var(--fill); }
  .opt .label { flex: 1; min-width: 0; display: flex; flex-direction: column; }
  .desc { font-size: 12px; line-height: 16px; color: var(--t3); }
  .opt kbd { margin-top: 2px; }
  .mark { flex: none; width: 16px; height: 16px; margin-top: 2px; border-radius: 50%; box-shadow: inset 0 0 0 1px var(--t3); display: grid; place-items: center; color: var(--on-acc); }
  .mark.box { border-radius: 4px; }
  .mark.on { background: var(--acc); box-shadow: none; }
  .plan { max-height: 360px; overflow: auto; padding: 12px; border-radius: var(--r-ctl); background: var(--well); user-select: text; overflow-wrap: anywhere; }
  .plan :global(> :first-child) { margin-top: 0; }
  .plan :global(h1), .plan :global(h2), .plan :global(h3) { margin: 0 0 8px; font: 500 14px/20px var(--font-ui); }
  .plan :global(p) { margin: 0 0 8px; }
  .plan :global(p:last-child) { margin: 0; }
  .plan :global(ul), .plan :global(ol) { margin: 0 0 8px; padding-left: 24px; }
  .plan :global(code) { font: 12.5px var(--font-code); padding: 1px 4px; border-radius: var(--r-key); background: var(--raised); color: var(--t1); }
  .plan :global(pre.code) { margin: 0 0 8px; padding: 8px 12px; border-radius: var(--r-ctl); background: var(--raised); overflow: auto; }
  .plan :global(pre.code code) { padding: 0; background: none; white-space: pre; }
  .plan :global(table) { display: block; max-width: 100%; overflow-x: auto; border-collapse: collapse; font-size: 13px; margin: 0 0 8px; }
  .plan :global(th), .plan :global(td) { padding: 6px 10px; text-align: left; vertical-align: top; overflow-wrap: normal; box-shadow: inset 0 -1px 0 var(--hair); }
  .plan :global(.copy) { display: none; }
  .step { display: flex; align-items: center; gap: 8px; height: 28px; font-size: 13px; color: var(--t3); }
  .target { font: 12.5px var(--font-code); min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
</style>
