import { createFileRoute } from '@tanstack/react-router'
import { getMcpInvocations } from '@/server/admin-data.functions'
import { normalizeFilterSearch } from './-mcp-invocations-search'
import { McpInvocationsPage } from './-mcp-invocations-page'

export const Route = createFileRoute('/observability/mcp-invocations')({
  validateSearch: (search: Record<string, unknown>) => normalizeFilterSearch(search),
  loaderDeps: ({ search }) => search,
  loader: ({ deps }) => getMcpInvocations({ data: deps }),
  component: McpInvocationsPage,
})
