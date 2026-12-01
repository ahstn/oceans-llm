export type ConnectionsSearch = {
  /** Server key from an MCP `connect_url`; starts the OAuth flow on load. */
  connect?: string
  oauth?: string
  oauth_error?: string
  /** Server ID the OAuth callback returned from. */
  server?: string
}

export function normalizeConnectionsSearch(search: Record<string, unknown>): ConnectionsSearch {
  return {
    connect: typeof search.connect === 'string' ? search.connect : undefined,
    oauth: typeof search.oauth === 'string' ? search.oauth : undefined,
    oauth_error: typeof search.oauth_error === 'string' ? search.oauth_error : undefined,
    server: typeof search.server === 'string' ? search.server : undefined,
  }
}
