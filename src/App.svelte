<script lang="ts">
  import Frame from './frame/Frame.svelte'
  import Gallery from './gallery/Gallery.svelte'
  import Home from './home/Home.svelte'
  import ConfirmHost from './ui/ConfirmHost.svelte'
  import ToastHost from './ui/ToastHost.svelte'
  import { project } from './lib/ipc'
  import { onMount } from 'svelte'
  import { announceUpdate } from './settings/update'

  const gallery = location.hash === '#gallery'

  onMount(() => {
    if (!gallery) void announceUpdate()
  })
</script>

{#if gallery}
  <Gallery />
{:else if project}
  <Frame />
{:else}
  <Home />
{/if}
<ConfirmHost />
<ToastHost />
