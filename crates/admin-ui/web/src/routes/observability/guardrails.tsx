import { createFileRoute } from '@tanstack/react-router'
import { getGuardrailDecisionPage } from '@/server/admin-data.functions'
import type { GuardrailDecisionFiltersInput } from '@/types/api'
import { normalizeFilterValues } from './-guardrails-search'
import { GuardrailsPage } from './-guardrails-page'

export const Route = createFileRoute('/observability/guardrails')({
  validateSearch: (search: Record<string, unknown>) => normalizeSearch(search),
  loaderDeps: ({ search }) => search,
  loader: async ({ deps }) => ({
    decisions: (await getGuardrailDecisionPage({ data: deps })).data,
  }),
  component: GuardrailsPage,
})

function normalizeSearch(search: Record<string, unknown>): GuardrailDecisionFiltersInput {
  const filters = normalizeFilterValues(search)
  for (const key of ['page', 'page_size'] as const) {
    const value = search[key]
    if (typeof value === 'number' && Number.isInteger(value) && value > 0) filters[key] = value
  }
  return filters
}
