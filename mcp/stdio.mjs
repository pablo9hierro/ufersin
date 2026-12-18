#!/usr/bin/env node
// Ponte MCP stdio -> HTTP. O servidor MCP de verdade é o motor (POST /mcp);
// aqui só repassamos mensagens JSON-RPC, uma por linha.
//   SERVITRINE_MCP_TOKEN  token criado no painel da loja (Assistente MCP)
//   SERVITRINE_MCP_URL    padrão http://localhost:4000/mcp
import readline from 'node:readline'

const url = process.env.SERVITRINE_MCP_URL || 'http://localhost:4000/mcp'
const token = process.env.SERVITRINE_MCP_TOKEN
if (!token) {
  process.stderr.write('Defina SERVITRINE_MCP_TOKEN.\n')
  process.exit(1)
}

const send = (msg) => process.stdout.write(JSON.stringify(msg) + '\n')

async function forward(line) {
  let message
  try {
    message = JSON.parse(line)
  } catch {
    return send({ jsonrpc: '2.0', id: null, error: { code: -32700, message: 'JSON inválido' } })
  }
  const fail = (text) => message.id !== undefined && send({ jsonrpc: '2.0', id: message.id, error: { code: -32000, message: text } })
  try {
    const res = await fetch(url, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json', Accept: 'application/json, text/event-stream', Authorization: `Bearer ${token}` },
      body: line,
      signal: AbortSignal.timeout(130_000),
    })
    if (res.status === 202) return
    const body = await res.json().catch(() => null)
    if (!res.ok) return fail(body?.error?.message ?? body?.error ?? `HTTP ${res.status}`)
    send(body)
  } catch (e) {
    fail(`Servitrine indisponível em ${url}: ${e.message}`)
  }
}

// Em ordem: confirmações dependem da resposta anterior.
let queue = Promise.resolve()
readline.createInterface({ input: process.stdin }).on('line', (line) => {
  if (line.trim()) queue = queue.then(() => forward(line))
})
