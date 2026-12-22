export const meta = {
  name: 'probe-flow',
  description: 'Probe workflow for a one-off experiment: two agents, each returns a fixed marker',
}

const results = await parallel([
  () => agent('Reply with exactly: PROBE-FLOW-A-2204. Do not use any tool.', { label: 'a' }),
  () => agent('Reply with exactly: PROBE-FLOW-B-2205. Do not use any tool.', { label: 'b' }),
])

return results
