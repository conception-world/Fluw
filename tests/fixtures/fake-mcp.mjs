import { createInterface } from 'node:readline'

createInterface({ input: process.stdin }).on('line', (line) => {
  let msg
  try {
    msg = JSON.parse(line)
  } catch {
    return
  }
  if (msg.method !== 'initialize') return
  const result = { protocolVersion: msg.params?.protocolVersion ?? '2025-06-18', capabilities: {}, serverInfo: { name: 'fake-mcp', version: '1' } }
  process.stdout.write(JSON.stringify({ jsonrpc: '2.0', id: msg.id, result }) + '\n')
})
