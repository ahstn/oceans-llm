import { normalizeToolsetsSearch, type ToolsetsSearch } from './-search'

type McpTab = 'servers' | 'toolsets' | 'access'

export type McpSearch = ToolsetsSearch & {
  tab: McpTab
  server_id?: string
}

export function normalizeMcpSearch(search: Record<string, unknown>): McpSearch {
  const tab = search.tab
  return {
    ...normalizeToolsetsSearch(search),
    tab: tab === 'toolsets' || tab === 'access' ? tab : 'servers',
    server_id:
      typeof search.server_id === 'string' && search.server_id ? search.server_id : undefined,
  }
}
