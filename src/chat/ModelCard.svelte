<script lang="ts">
  import ModelView from '../editor/ModelView.svelte'
  import Review from './Review.svelte'
  import { presentBytes } from './ipc'
  import { chats } from './state.svelte'
  import { baseName } from './view'
  import type { Present } from './types'

  let { present }: { present: Present } = $props()

  const path = $derived(present.paths[0] ?? '')
  const load = (file: string) => presentBytes(chats.current ?? '', present.requestId, file)
</script>

<Review {present} picked={path} meta={baseName(path)}>
  <div class="stage"><ModelView {path} {load} /></div>
</Review>

<style>
  .stage { position: relative; height: clamp(200px, 40vh, 320px); border-radius: var(--r-ctl); overflow: hidden; }
</style>
