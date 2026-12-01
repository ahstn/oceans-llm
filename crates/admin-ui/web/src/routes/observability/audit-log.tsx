import { createFileRoute } from '@tanstack/react-router'
import { getAuditLogPage } from '@/server/admin-data.functions'
import type { AuditLogFiltersInput } from '@/types/api'
import { AuditLogPage } from './-audit-log-page'

export const Route = createFileRoute('/observability/audit-log')({
  validateSearch: (search: Record<string, unknown>) => normalizeSearch(search),
  loaderDeps: ({ search }) => search,
  loader: async ({ deps }) => ({
    page: (await getAuditLogPage({ data: deps })).data,
  }),
  component: AuditLogPage,
})

const STRING_FILTERS = [
  'actor_user_id',
  'action',
  'target_type',
  'target_id',
  'occurred_at_start',
  'occurred_at_end',
  'cursor',
] as const

function normalizeSearch(search: Record<string, unknown>): AuditLogFiltersInput {
  const filters: AuditLogFiltersInput = {}
  for (const key of STRING_FILTERS) {
    const value = search[key]
    if (typeof value === 'string' && value.trim()) filters[key] = value.trim()
  }
  // Search params usually arrive JSON-parsed, but `?limit="20"` stays a string.
  const limit = typeof search.limit === 'string' ? Number(search.limit) : search.limit
  if (typeof limit === 'number' && Number.isInteger(limit) && limit > 0) filters.limit = limit
  return filters
}
