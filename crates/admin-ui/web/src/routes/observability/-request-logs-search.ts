import type { RequestLogFiltersInput } from '@/types/api'
import { costParam } from './-request-log-filter-options'

/** The gateway's default page size, so a URL without `page_size` shows the same rows. */
export const defaultRequestLogPageSize = 100
export const requestLogPageSizes = [50, 100, 200] as const

export function normalizeFilterSearch(search: Record<string, unknown>): RequestLogFiltersInput {
  const pageSize = positiveInteger(search.page_size, 200)
  return {
    // Defaults stay out of the URL, so a plain link and the first page read the same.
    page: omitDefault(positiveInteger(search.page), 1),
    page_size: requestLogPageSizes.some((size) => size === pageSize)
      ? omitDefault(pageSize, defaultRequestLogPageSize)
      : undefined,
    min_cost_usd: costParam(search.min_cost_usd),
    q: searchParamValue(search.q),
    request_id: searchParamValue(search.request_id),
    model_key: searchParamValue(search.model_key),
    provider_key: searchParamValue(search.provider_key),
    status_code: statusCodeParam(search.status_code),
    service: searchParamValue(search.service),
    component: searchParamValue(search.component),
    env: searchParamValue(search.env),
    tag_key: searchParamValue(search.tag_key),
    tag_value: searchParamValue(search.tag_value),
  }
}

/** Status codes arrive as numbers from the URL and as strings from the filter picker. */
function statusCodeParam(value: unknown): number | undefined {
  const code = typeof value === 'string' ? Number(value.trim()) : value
  return typeof code === 'number' && Number.isInteger(code) && code >= 100 && code <= 599
    ? code
    : undefined
}

function positiveInteger(value: unknown, maximum = Number.MAX_SAFE_INTEGER) {
  const parsed = typeof value === 'number' ? value : Number(value)
  return Number.isInteger(parsed) && parsed > 0 && parsed <= maximum ? parsed : undefined
}

function omitDefault<T>(value: T | undefined, fallback: T) {
  return value === fallback ? undefined : value
}

function searchParamValue(value: unknown): string | undefined {
  if (typeof value !== 'string') {
    return undefined
  }

  const trimmed = value.trim()
  return trimmed.length > 0 ? trimmed : undefined
}
