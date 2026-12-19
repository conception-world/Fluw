export type Transport = {
  send(message: string): unknown
  onMessage(cb: (message: string) => void): () => void
}

type Message = {
  id?: number | string
  method?: string
  params?: unknown
  result?: unknown
  error?: { code: number; message: string }
}

type Pending = { resolve: (value: unknown) => void; reject: (error: Error) => void; timer: ReturnType<typeof setTimeout> }

export class RpcError extends Error {
  constructor(
    public code: number,
    message: string,
  ) {
    super(message)
  }
}

export class JsonRpc {
  private nextId = 1
  private pending = new Map<number | string, Pending>()
  private notifications = new Map<string, (params: never) => void>()
  private handlers = new Map<string, (params: never) => unknown>()
  private off: () => void

  constructor(private transport: Transport) {
    this.off = transport.onMessage((raw) => this.receive(raw))
  }

  private send(message: object) {
    return Promise.resolve()
      .then(() => this.transport.send(JSON.stringify({ jsonrpc: '2.0', ...message })))
  }

  request<T>(
    method: string,
    params: unknown,
    timeoutMs = 10_000,
    cancel?: { onCancellationRequested(cb: () => void): unknown },
  ): Promise<T> {
    const id = this.nextId++
    return new Promise<T>((resolve, reject) => {
      const timer = setTimeout(() => {
        this.pending.delete(id)
        this.notify('$/cancelRequest', { id })
        reject(new RpcError(-32800, `${method} took more than ${timeoutMs} ms`))
      }, timeoutMs)
      this.pending.set(id, { resolve: resolve as (value: unknown) => void, reject, timer })
      cancel?.onCancellationRequested(() => {
        if (!this.pending.delete(id)) return
        clearTimeout(timer)
        this.notify('$/cancelRequest', { id })
        reject(new RpcError(-32800, `${method} was canceled`))
      })
      this.send({ id, method, params }).catch((e) => {
        clearTimeout(timer)
        this.pending.delete(id)
        reject(new RpcError(-32603, String(e)))
      })
    })
  }

  notify(method: string, params: unknown) {
    this.send({ method, params }).catch(() => {})
  }

  onNotification<P>(method: string, cb: (params: P) => void) {
    this.notifications.set(method, cb as (params: never) => void)
  }

  onRequest<P>(method: string, handler: (params: P) => unknown) {
    this.handlers.set(method, handler as (params: never) => unknown)
  }

  private receive(raw: string) {
    let msg: Message
    try {
      msg = JSON.parse(raw)
    } catch {
      return
    }
    if (msg.id !== undefined && msg.method === undefined) {
      const p = this.pending.get(msg.id)
      if (!p) return
      this.pending.delete(msg.id)
      clearTimeout(p.timer)
      if (msg.error) p.reject(new RpcError(msg.error.code, msg.error.message))
      else p.resolve(msg.result ?? null)
    } else if (msg.id !== undefined && msg.method) {
      const id = msg.id
      const handler = this.handlers.get(msg.method)
      Promise.resolve()
        .then(() => (handler ? handler(msg.params as never) : null))
        .then((result) => this.send({ id, result: result ?? null }))
        .catch((e) => this.send({ id, error: { code: -32603, message: String(e) } }))
    } else if (msg.method) {
      this.notifications.get(msg.method)?.(msg.params as never)
    }
  }

  dispose() {
    this.off()
    for (const p of this.pending.values()) {
      clearTimeout(p.timer)
      p.reject(new RpcError(-32099, 'Connection to luau-lsp closed'))
    }
    this.pending.clear()
  }
}
