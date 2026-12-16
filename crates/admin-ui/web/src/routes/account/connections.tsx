import { createFileRoute } from '@tanstack/react-router'
import { getAuthorizedMcpClients, getMcpOauthConnections } from '@/server/admin-data.functions'
import { ConnectionsPage } from './-connections-page'
import { normalizeConnectionsSearch } from './-connections-search'

export const Route = createFileRoute('/account/connections')({
  validateSearch: (search: Record<string, unknown>) => normalizeConnectionsSearch(search),
  loader: async () => {
    const [connections, authorizedClients] = await Promise.all([
      getMcpOauthConnections(),
      getAuthorizedMcpClients(),
    ])
    return { connections, authorizedClients }
  },
  component: ConnectionsPage,
})
