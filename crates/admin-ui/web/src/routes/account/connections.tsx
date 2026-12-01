import { createFileRoute } from '@tanstack/react-router'
import { getAuthorizedMcpClients, getMcpOauthConnections } from '@/server/admin-data.functions'
import { ConnectionsPage } from './-connections-page'

export type ConnectionsSearch = {
  /** Server key from an MCP `connect_url`; starts the OAuth flow on load. */
  connect?: string
  oauth?: string
  oauth_error?: string
  /** Server ID the OAuth callback returned from. */
  server?: string
}

export const Route = createFileRoute('/account/connections')({
  validateSearch: (search: Record<string, unknown>): ConnectionsSearch => ({
    connect: typeof search.connect === 'string' ? search.connect : undefined,
    oauth: typeof search.oauth === 'string' ? search.oauth : undefined,
    oauth_error: typeof search.oauth_error === 'string' ? search.oauth_error : undefined,
    server: typeof search.server === 'string' ? search.server : undefined,
  }),
  loader: async () => {
    const [connections, authorizedClients] = await Promise.all([
      getMcpOauthConnections(),
      getAuthorizedMcpClients(),
    ])
    return { connections, authorizedClients }
  },
  component: ConnectionsPage,
})
