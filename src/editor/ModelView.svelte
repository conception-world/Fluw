<script lang="ts">
  import { onMount } from 'svelte'
  import { fsReadBytes } from '../files/fs'
  import Chip from '../ui/Chip.svelte'
  import type { ShadeMode, Viewer } from './model3d'

  let { path, load = fsReadBytes }: { path: string; load?: (path: string) => Promise<string> } = $props()

  const MODES: [ShadeMode, string][] = [
    ['texture', 'Textured'],
    ['plain', 'Plain'],
    ['wire', 'Wireframe'],
  ]

  let canvas: HTMLCanvasElement
  let viewer: Viewer | null = null
  let mode = $state<ShadeMode>('texture')
  let info = $state('')
  let error = $state('')

  const read = async (file: string) => {
    const bin = atob(await load(file))
    const out = new Uint8Array(bin.length)
    for (let i = 0; i < bin.length; i++) out[i] = bin.charCodeAt(i)
    return out.buffer
  }

  onMount(() => {
    let gone = false
    import('./model3d')
      .then(async ({ Viewer, studs }) => {
        if (gone) return
        viewer = new Viewer(canvas)
        const stats = await viewer.load(path, read)
        if (gone) return
        viewer.mode(mode)
        info = `${stats.faces.toLocaleString('en-US')} faces · ${studs(stats.height).toLocaleString('en-US')} studs`
      })
      .catch((e) => {
        if (gone) return
        viewer?.dispose()
        viewer = null
        error = e instanceof Error ? e.message : String(e)
      })
    return () => {
      gone = true
      viewer?.dispose()
      viewer = null
    }
  })

  function pick(next: ShadeMode) {
    mode = next
    viewer?.mode(next)
  }
</script>

<section class="model" aria-label="3D model">
  <div class="bar">
    {#each MODES as [id, label] (id)}
      <Chip active={mode === id} onclick={() => pick(id)}>{label}</Chip>
    {/each}
    <span class="info">{info}</span>
  </div>
  <div class="stage">
    <canvas bind:this={canvas} class:gone={!!error}></canvas>
    {#if error}
      <div class="error" role="alert">
        <p>Couldn't open this model</p>
        <p class="detail">{error}</p>
      </div>
    {/if}
  </div>
</section>

<style>
  .model { position: absolute; inset: 0; display: flex; flex-direction: column; background: var(--surface); }
  .bar { flex: none; height: 36px; display: flex; align-items: center; gap: 4px; padding: 0 8px; }
  .info { margin-left: auto; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font: 12px var(--font-code); color: var(--t3); }
  .stage { position: relative; flex: 1; min-height: 0; }
  canvas { position: absolute; inset: 0; width: 100%; height: 100%; display: block; }
  .gone { visibility: hidden; }
  .error { position: absolute; inset: 0; display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 4px; text-align: center; padding: 16px; font-size: 14px; color: var(--t1); }
  .error p { margin: 0; }
  .error .detail { font-size: 12px; color: var(--t3); overflow-wrap: anywhere; }
</style>
