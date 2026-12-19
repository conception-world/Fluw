<script lang="ts">
  import { onMount } from 'svelte'
  import { markdownDoc } from '../chat/text'
  import { openUrl } from '../chat/ipc'
  import { fsReadBytes, fsReadText, onFsChanged } from '../files/fs'
  import { resolveRelative } from '../lib/relative'
  import { toast } from '../ui/toast.svelte'
  import { editors, openFile } from './editors.svelte'

  let { path }: { path: string } = $props()

  let root: HTMLDivElement
  let disk = $state('')
  const images = new Map<string, string>()

  const folder = $derived(path.slice(0, Math.max(0, path.lastIndexOf('/'))))
  const html = $derived(markdownDoc(editors.docs[path]?.text ?? disk, folder))
  const fail = (e: unknown) => toast(String(e))

  const mime = (p: string) => {
    const ext = p.slice(p.lastIndexOf('.') + 1).toLowerCase()
    return ext === 'svg' ? 'image/svg+xml' : ext === 'jpg' ? 'image/jpeg' : `image/${ext}`
  }

  async function load() {
    try {
      disk = await fsReadText(path)
    } catch (e) {
      fail(e)
    }
  }

  onMount(() => {
    void load()
    const off = onFsChanged((paths) => paths.includes(path) && void load())
    return () => void off.then((f) => f())
  })

  $effect(() => {
    void html
    for (const img of root.querySelectorAll<HTMLImageElement>('img[data-path]')) {
      const file = img.dataset.path!
      const known = images.get(file)
      if (known) {
        img.src = known
        continue
      }
      fsReadBytes(file).then(
        (b64) => {
          const url = `data:${mime(file)};base64,${b64}`
          images.set(file, url)
          img.src = url
        },
        () => img.removeAttribute('data-path'),
      )
    }
  })

  function click(e: MouseEvent) {
    const a = (e.target as HTMLElement).closest('a')
    if (!a) return
    e.preventDefault()
    const href = a.getAttribute('href') ?? ''
    if (/^https?:/i.test(href)) return void openUrl(href).catch(fail)
    const target = resolveRelative(folder, href)
    if (target) void openFile(target).catch(fail)
  }
</script>

<div class="view" bind:this={root} role="presentation" onclick={click}>{@html html}</div>

<style>
  .view { position: absolute; inset: 0; overflow: auto; padding: 16px 24px 32px; color: var(--t1); font: 14px/22px var(--font-ui); user-select: text; overflow-wrap: anywhere; }
  .view :global(> :first-child) { margin-top: 0; }
  .view :global(h1), .view :global(h2), .view :global(h3), .view :global(h4) { margin: 24px 0 8px; font-weight: 600; color: var(--t1); }
  .view :global(h1) { font-size: 22px; line-height: 28px; }
  .view :global(h2) { font-size: 18px; line-height: 24px; }
  .view :global(h3) { font-size: 15px; line-height: 22px; }
  .view :global(h4) { font-size: 14px; line-height: 22px; }
  .view :global(p) { margin: 0 0 8px; }
  .view :global(ul), .view :global(ol) { margin: 0 0 8px; padding-left: 24px; }
  .view :global(a) { color: var(--acc-t); text-decoration: none; cursor: pointer; }
  .view :global(a:hover) { text-decoration: underline; }
  .view :global(code) { font: 12.5px var(--font-code); padding: 1px 4px; border-radius: var(--r-key); background: var(--raised); color: var(--t1); }
  .view :global(pre.code) { margin: 0 0 8px; padding: 8px 12px; border-radius: var(--r-ctl); background: var(--well); overflow: auto; tab-size: 4; }
  .view :global(pre.code code) { padding: 0; background: none; font: 12.5px/20px var(--font-code); white-space: pre; }
  .view :global(.copy) { display: none; }
  .view :global(blockquote) { margin: 0 0 8px; padding-left: 12px; color: var(--t2); box-shadow: inset 2px 0 0 var(--hair); }
  .view :global(hr) { margin: 16px 0; border: 0; height: 1px; background: var(--hair); }
  .view :global(img) { max-width: 100%; border-radius: var(--r-ctl); }
  .view :global(table) { margin: 0 0 8px; border-collapse: collapse; }
  .view :global(th), .view :global(td) { padding: 4px 12px; text-align: left; box-shadow: inset 0 -1px 0 var(--hair); }
</style>
