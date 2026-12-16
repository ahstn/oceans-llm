import { sessionFilterParams } from '@/components/observability/agent-sessions/session-filter-fields'
import type { AgentSessionFiltersInput } from '@/types/api'

export type AgentSessionRouteSearch = AgentSessionFiltersInput & {
  session_id?: string
}

export function normalizeSearch(search: Record<string, unknown>): AgentSessionRouteSearch {
  const result: AgentSessionRouteSearch = {
    page: positiveInteger(search.page, 1),
    page_size: positiveInteger(search.page_size, 50, 100),
  }
  // Filter params come from the chip registry, so every URL filter has a chip and vice versa.
  for (const param of sessionFilterParams) {
    if (param === 'minimum_coverage_percent') {
      const percent = integerInRange(search[param], 0, 100)
      if (percent !== undefined) result[param] = percent
      continue
    }
    const value = trimmedText(search[param])
    if (value) result[param] = value
  }
  const query = trimmedText(search.q)
  if (query) result.q = query
  const sessionId = trimmedText(search.session_id)
  if (sessionId) result.session_id = sessionId
  return result
}

function trimmedText(value: unknown) {
  return typeof value === 'string' ? value.trim() : ''
}

function positiveInteger(value: unknown, fallback: number, maximum = Number.MAX_SAFE_INTEGER) {
  const parsed = typeof value === 'number' ? value : Number(value)
  return Number.isInteger(parsed) && parsed > 0 ? Math.min(parsed, maximum) : fallback
}

function integerInRange(value: unknown, minimum: number, maximum: number) {
  if (value === null || value === undefined || value === '') return undefined
  const parsed = typeof value === 'number' ? value : Number(value)
  return Number.isInteger(parsed) && parsed >= minimum && parsed <= maximum ? parsed : undefined
}
