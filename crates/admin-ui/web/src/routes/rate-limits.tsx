import { createFileRoute } from '@tanstack/react-router'
import {
  getApiKeys,
  getMcpServers,
  getRateLimitPolicies,
  getTeams,
} from '@/server/admin-data.functions'
import type { ApiKeyView } from '@/types/api'

import { type PolicyOption, type PolicyOptions } from './rate-limits/-policy-dialog'
import { RateLimitsPage } from './rate-limits/-page'

export const Route = createFileRoute('/rate-limits')({
  loader: async () => {
    const [policies, apiKeys, teams, servers] = await Promise.all([
      getRateLimitPolicies(),
      getApiKeys(),
      getTeams(),
      getMcpServers({ data: { include_disabled: false } }),
    ])
    const options: PolicyOptions = {
      apiKeys: activeKeyOptions(apiKeys.data.items),
      users: apiKeys.data.users.map((user) => ({ value: user.id, label: user.email })),
      teams: teams.data.teams.map((team) => ({ value: team.id, label: team.name })),
      models: apiKeys.data.models.map((model) => ({ value: model.key, label: model.key })),
      mcpServers: servers.data.items.map((server) => ({
        value: server.id,
        label: server.server_key,
      })),
    }
    return { policies: policies.data.policies, options }
  },
  component: RateLimitsPage,
})

/** Revoked keys cannot be rate limited, so they are left out of the picker. */
function activeKeyOptions(keys: ApiKeyView[]): PolicyOption[] {
  const options: PolicyOption[] = []
  for (const key of keys) {
    if (!key.revoked_at) options.push({ value: key.id, label: `${key.name} (${key.prefix})` })
  }
  return options
}
