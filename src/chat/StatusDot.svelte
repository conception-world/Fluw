<script lang="ts">
  import type { ChatMeta } from './types'

  let { chat, tone }: { chat: ChatMeta; tone?: 'unread' | 'waiting' | 'error' } = $props()

  const kind = $derived(tone ?? (chat.status === 'idle' ? (chat.unread ? 'unread' : 'idle') : chat.status))
</script>

<span class="dot {kind}"></span>

<style>
  .dot { width: 6px; height: 6px; border-radius: 50%; background: var(--fill); flex: none; }
  .dot.running { background: var(--acc-t); animation: live 1.6s var(--ease) infinite alternate; }
  .dot.waiting { background: var(--warn); }
  .dot.error { background: var(--bad); }
  .dot.unread { background: var(--good); }
  @keyframes live { from { opacity: 1; } to { opacity: .35; } }
</style>
