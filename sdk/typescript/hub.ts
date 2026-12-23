export type Strategy = 'cost' | 'quality' | 'latency' | 'hardware'
export type Options = {
  port?: number
  allowExternal?: boolean
  group?: string
  strategy?: Strategy
  failover?: boolean | string[]
}
export class Hub {
  private token: string
  constructor(token: string) { this.token = token }
  async chat(model: string, prompt: string, options: Options = {}): Promise<string> {
    const port = options.port ?? 3210
    if (!Number.isInteger(port) || port < 1 || port > 65535) throw Error('Invalid port')
    const response = await fetch('http://127.0.0.1:' + port + '/v1/chat/completions', {
      method: 'POST', redirect: 'error',
      headers: { Authorization: 'Bearer ' + this.token, 'Content-Type': 'application/json' },
      body: JSON.stringify({
        model, stream: false, messages: [{ role: 'user', content: prompt }],
        metadata: { failover: options.failover, policy_profile: options.allowExternal ? 'external_allowed' : 'local_only',
          group: options.group, strategy: options.strategy ?? 'cost' }
      })
    })
    if (!response.ok) throw Error('Hub HTTP ' + response.status)
    const text = (await response.json()).choices?.[0]?.message?.content
    if (typeof text !== 'string') throw Error('No text response')
    return text
  }
}
