import { afterEach, expect, test, vi } from 'vitest'
import { JsonRpc, RpcError, type Transport } from './jsonrpc'

function fakeTransport() {
  const sent: unknown[] = []
  let deliver: (m: string) => void = () => {}
  const transport: Transport = {
    send: (m) => {
      sent.push(JSON.parse(m))
    },
    onMessage: (cb) => {
      deliver = cb
      return () => (deliver = () => {})
    },
  }
  return { transport, sent, receive: (msg: object) => deliver(JSON.stringify(msg)) }
}

afterEach(() => vi.useRealTimers())

test('request resolve com a resposta do mesmo id', async () => {
  const t = fakeTransport()
  const rpc = new JsonRpc(t.transport)
  const pending = rpc.request('textDocument/hover', { a: 1 })
  await vi.waitFor(() => expect(t.sent).toHaveLength(1))
  expect(t.sent[0]).toEqual({ jsonrpc: '2.0', id: 1, method: 'textDocument/hover', params: { a: 1 } })
  t.receive({ jsonrpc: '2.0', id: 1, result: { ok: true } })
  await expect(pending).resolves.toEqual({ ok: true })
})

test('erro do servidor vira RpcError', async () => {
  const t = fakeTransport()
  const rpc = new JsonRpc(t.transport)
  const pending = rpc.request('textDocument/rename', {})
  t.receive({ jsonrpc: '2.0', id: 1, error: { code: -32803, message: 'Unable to find symbol' } })
  await expect(pending).rejects.toMatchObject({ code: -32803, message: 'Unable to find symbol' })
})

test('timeout rejeita e manda $/cancelRequest', async () => {
  vi.useFakeTimers()
  const t = fakeTransport()
  const rpc = new JsonRpc(t.transport)
  const pending = rpc.request('textDocument/completion', {}, 100)
  vi.advanceTimersByTime(101)
  await expect(pending).rejects.toBeInstanceOf(RpcError)
  expect(t.sent[1]).toEqual({ jsonrpc: '2.0', method: '$/cancelRequest', params: { id: 1 } })
})

test('cancelamento rejeita e manda $/cancelRequest', async () => {
  const t = fakeTransport()
  const rpc = new JsonRpc(t.transport)
  let cancel = () => {}
  const pending = rpc.request('textDocument/completion', {}, 10_000, { onCancellationRequested: (cb) => (cancel = cb) })
  cancel()
  await expect(pending).rejects.toMatchObject({ code: -32800 })
  await vi.waitFor(() => expect(t.sent).toContainEqual({ jsonrpc: '2.0', method: '$/cancelRequest', params: { id: 1 } }))
})

test('notificação chega ao ouvinte', () => {
  const t = fakeTransport()
  const rpc = new JsonRpc(t.transport)
  const cb = vi.fn()
  rpc.onNotification('textDocument/publishDiagnostics', cb)
  t.receive({ jsonrpc: '2.0', method: 'textDocument/publishDiagnostics', params: { uri: 'x' } })
  expect(cb).toHaveBeenCalledWith({ uri: 'x' })
})

test('pedido do servidor é respondido; sem handler responde null', async () => {
  const t = fakeTransport()
  const rpc = new JsonRpc(t.transport)
  rpc.onRequest('workspace/configuration', () => [{ a: 1 }])
  t.receive({ jsonrpc: '2.0', id: 7, method: 'workspace/configuration', params: {} })
  t.receive({ jsonrpc: '2.0', id: 8, method: 'window/workDoneProgress/create', params: {} })
  await vi.waitFor(() => expect(t.sent).toHaveLength(2))
  expect(t.sent).toContainEqual({ jsonrpc: '2.0', id: 7, result: [{ a: 1 }] })
  expect(t.sent).toContainEqual({ jsonrpc: '2.0', id: 8, result: null })
})

test('dispose rejeita pedidos pendentes', async () => {
  const t = fakeTransport()
  const rpc = new JsonRpc(t.transport)
  const pending = rpc.request('initialize', {})
  rpc.dispose()
  await expect(pending).rejects.toBeInstanceOf(RpcError)
})
