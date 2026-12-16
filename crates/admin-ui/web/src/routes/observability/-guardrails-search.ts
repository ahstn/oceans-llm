import type { GuardrailDecisionFiltersInput } from '@/types/api'

export function normalizeFilterValues(
  search: Record<string, unknown>,
): GuardrailDecisionFiltersInput {
  const filters: GuardrailDecisionFiltersInput = {}
  for (const key of [
    'request_id',
    'phase',
    'action',
    'evaluator',
    'occurred_at_start',
    'occurred_at_end',
  ] as const) {
    const value = search[key]
    if (typeof value === 'string' && value.trim()) filters[key] = value.trim()
  }
  return filters
}
