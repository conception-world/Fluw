import { chats } from '../chat/state.svelte'
import { dirtyPaths, saveAll } from '../editor/editors.svelte'
import { fsReadText } from '../files/fs'
import { register } from '../lib/commands.svelte'
import { review } from '../review/review.svelte'
import { confirm } from '../ui/confirm.svelte'
import { usesYeet, yeetPlugin, yeetStart, yeetStatus } from '../yeet/ipc'
import { studioMark, studioMode, studioOthers, studioOutput, studioPlay, studioSources } from './ipc'
import type { SourceNode } from './output'
import { loadIndex } from './output.svelte'
import { errorsAfter, linesOf, same, scriptPaths, type PlayError } from './playtest'

export const WAIT = { yeet: 15_000, plugin: 30_000, settle: 5_000, arrive: 15_000, other: 2_000, poll: 1_000, play: 2_000, enter: 20_000 }

export const STEPS = {
  chats: 'Checking other chats',
  saving: 'Saving files',
  yeet: 'Starting Yeet',
  plugin: 'Waiting for the Studio plugin',
  stopping: 'Stopping the running test',
  players: 'Checking for other players',
  scripts: 'Sending scripts to Studio',
  starting: 'Starting the test',
  playing: 'Testing in Studio',
}

export const clock = {
  now: () => Date.now(),
  sleep: (ms: number) => new Promise<void>((done) => setTimeout(done, ms)),
}

export type PlayRun = {
  chat: string
  phase: 'running' | 'tested' | 'failed'
  step: string
  playing: boolean
  errors: PlayError[]
  error: string
}

const LOCKED = 'Another Yeet is holding this project folder. Take over Yeet or stop it in the other editor, then test again.'
const UP = new Set(['running', 'taken'])
const message = (e: unknown) => String(e).replace(/^Error: /, '')

class Cancelled extends Error {}

class Playtest {
  run = $state<PlayRun | null>(null)
  private token = 0
  private files: string[] = []
  private started = false
  private starting: Promise<unknown> | null = null

  private stay(token: number) {
    return () => {
      if (token !== this.token) throw new Cancelled()
    }
  }

  private set(token: number, patch: Partial<PlayRun>) {
    if (token === this.token && this.run) this.run = { ...this.run, ...patch }
  }

  private async until(check: () => Promise<boolean>, ms: number, stay: () => void, fallback?: () => string) {
    const deadline = clock.now() + ms
    let last = ''
    for (;;) {
      stay()
      if (await check().catch((e) => ((last = message(e)), false))) return
      if (clock.now() >= deadline) throw new Error(last || fallback?.() || 'Timed out.')
      await clock.sleep(WAIT.poll)
    }
  }

  private halt() {
    const pending = this.starting
    this.starting = null
    return (pending ?? Promise.resolve()).catch(() => {}).then(() => studioPlay(false))
  }

  cancel() {
    this.token++
    if (this.run?.phase === 'running' && (this.started || this.run.playing)) void this.halt().catch(() => {})
    this.started = false
    this.run = null
  }

  dismiss() {
    if (this.run?.phase === 'running') return
    this.token++
    this.run = null
  }

  retry() {
    return this.start(this.files)
  }

  async stop() {
    const run = this.run
    if (run?.phase !== 'running') return
    if (!run.playing && !this.started) {
      this.token++
      this.run = null
      return
    }
    const early = !run.playing
    if (early) this.token++
    await this.halt().then(
      () => {
        this.started = false
        if (early) this.run = null
      },
      (e) => {
        this.run = this.run && { ...this.run, phase: 'failed', error: message(e), playing: false }
        this.token++
      },
    )
  }

  async start(files: string[]) {
    const chat = chats.current
    if (!chat || this.run?.phase === 'running') return
    this.files = files
    const token = ++this.token
    const stay = this.stay(token)
    this.run = { chat, phase: 'running', step: STEPS.chats, playing: false, errors: [], error: '' }
    this.started = false
    this.starting = null
    try {
      const busy = chats.list.some((c) => c.id !== chat && (c.status === 'running' || c.status === 'waiting'))
      if (busy && !(await this.ask('Another chat is still working. Its unfinished changes will be in the test. Test anyway?', 'Test anyway'))) {
        return this.drop(token)
      }
      stay()
      if (dirtyPaths().length) {
        if (!(await this.ask('Save all and test?', 'Save and test'))) return this.drop(token)
        stay()
        this.set(token, { step: STEPS.saving })
        if (!(await saveAll())) throw new Error("Couldn't save every file.")
        stay()
      }
      const yeet = usesYeet(await yeetStatus())
      if (yeet) await this.yeetReady(token, stay)
      await this.studioReady(token, stay)
      this.set(token, { step: STEPS.players })
      if ((await studioOthers().catch(() => 0)) > 0 && !(await this.ask('Other players are in this place. Test anyway?', 'Test anyway'))) {
        return this.drop(token)
      }
      stay()
      if (yeet) {
        this.set(token, { step: STEPS.scripts })
        await this.synced(files, stay)
      }
      this.set(token, { step: STEPS.starting })
      const before = await studioOutput().catch(() => null)
      const mark = before?.kind === 'ready' ? linesOf(before.text).length : 0
      const nonce = `Fluw Test ${crypto.randomUUID()}`
      await studioMark(nonce)
      stay()
      this.started = true
      this.starting = studioPlay(true)
      await this.starting
      await this.until(async () => (await studioMode()) === 'play', WAIT.enter, stay, () => "Studio didn't start the test. Try again.")
      this.set(token, { step: STEPS.playing, playing: true })
      await this.watch(token, stay)
      await this.collect(token, nonce, mark)
    } catch (e) {
      if (token !== this.token || e instanceof Cancelled) return
      if (this.started) await studioPlay(false).catch(() => {})
      this.started = false
      this.set(token, { phase: 'failed', error: message(e), playing: false })
    }
  }

  private drop(token: number) {
    if (token === this.token) this.run = null
  }

  private ask(text: string, ok: string) {
    return confirm({ title: 'Test in Studio', text, ok })
  }

  private async yeetReady(token: number, stay: () => void) {
    let status = await yeetStatus()
    if (!UP.has(status.phase.kind)) {
      this.set(token, { step: STEPS.yeet })
      await yeetStart()
      await this.until(async () => UP.has((status = await yeetStatus()).phase.kind), WAIT.yeet, stay, () =>
        status.phase.kind === 'crashed' ? status.phase.message : status.phase.kind === 'locked' ? LOCKED : "Yeet didn't start.",
      )
    }
    this.set(token, { step: STEPS.plugin })
    await this.until(yeetPlugin, WAIT.plugin, stay, () => "The Studio plugin didn't connect. Open the place in Studio with the Yeet plugin on.")
  }

  private async studioReady(token: number, stay: () => void) {
    if ((await studioMode()) === 'edit') return
    this.set(token, { step: STEPS.stopping })
    await studioPlay(false)
    await this.until(async () => (await studioMode()) === 'edit', WAIT.settle, stay, () => 'Studio is still testing. Stop it and try again.')
  }

  private async synced(files: string[], stay: () => void) {
    const deadline = clock.now() + WAIT.arrive
    for (;;) {
      stay()
      const tree = await fsReadText('sourcemap.json').then((t) => JSON.parse(t) as SourceNode).catch(() => null)
      const paths = tree ? scriptPaths(tree) : new Map<string, string[]>()
      const scripts = files.filter((f) => paths.has(f))
      const studio = await studioSources(scripts.map((f) => paths.get(f)!))
      const disk = await Promise.all(scripts.map((f) => fsReadText(f).catch(() => null)))
      const bad = scripts.find((_, i) => !same(studio[i] ?? null, disk[i]))
      if (!bad) {
        if (scripts.length < files.length) await clock.sleep(WAIT.other)
        return
      }
      if (clock.now() >= deadline) throw new Error(`Studio didn't get ${bad}. Check Yeet.`)
      await clock.sleep(WAIT.poll)
    }
  }

  private async watch(token: number, stay: () => void) {
    let edits = 0
    let fails = 0
    while (edits < 2) {
      await clock.sleep(WAIT.play)
      stay()
      try {
        edits = (await studioMode()) === 'edit' ? edits + 1 : 0
        fails = 0
      } catch (e) {
        edits = 0
        if (++fails === 3) throw e
      }
    }
    this.set(token, { playing: false })
  }

  private async collect(token: number, nonce: string, mark: number) {
    const out = await studioOutput().catch(() => null)
    if (out?.kind !== 'ready') throw new Error("Couldn't read the Studio Output.")
    const errors = errorsAfter(out.text, nonce, await loadIndex(), mark)
    this.started = false
    this.set(token, { phase: 'tested', errors, step: '' })
  }
}

export const playtest = new Playtest()

export const testFiles = (): string[] => (review.changes?.files ?? []).map((f) => f.path)

export const canTest = (): boolean => review.open && !review.busy && playtest.run?.phase !== 'running'

export function watchPlaytest(): () => void {
  const stopEffect = $effect.root(() => {
    $effect(() => {
      if (playtest.run?.phase === 'running' && playtest.run.chat !== chats.current) playtest.cancel()
    })
  })
  const unregister = register({
    id: 'studio.test',
    label: 'Test in Studio',
    keys: 'Mod+Shift+T',
    when: canTest,
    run: () => void playtest.start(testFiles()),
  })
  return () => {
    stopEffect()
    unregister()
    playtest.cancel()
  }
}
