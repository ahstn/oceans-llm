import type { BatchFiltersInput, BatchStatus } from '@/types/api'

const defaultPageSize = 30
const batchStatuses = new Set<BatchStatus>([
  'queued',
  'submitting',
  'submission_unknown',
  'validating',
  'in_progress',
  'finalizing',
  'completed',
  'failed',
  'expired',
  'cancel_requested',
  'cancelling',
  'cancelled',
])

export function normalizeBatchSearch(search: Record<string, unknown>): BatchFiltersInput {
  const page = positiveInteger(search.page, 1)
  const normalized: BatchFiltersInput = { page, page_size: defaultPageSize }
  if (typeof search.status === 'string' && isBatchStatus(search.status)) {
    normalized.status = search.status
  }
  if (typeof search.user_id === 'string' && search.user_id) normalized.user_id = search.user_id
  if (typeof search.service_account_id === 'string' && search.service_account_id) {
    normalized.service_account_id = search.service_account_id
  }
  if (isValidDateString(search.created_at_start)) {
    normalized.created_at_start = search.created_at_start
  }
  if (isValidDateString(search.created_at_end)) normalized.created_at_end = search.created_at_end
  return normalized
}

function isBatchStatus(value: string): value is BatchStatus {
  return batchStatuses.has(value as BatchStatus)
}

function positiveInteger(value: unknown, fallback: number) {
  const parsed = typeof value === 'number' ? value : Number(value)
  return Number.isInteger(parsed) && parsed > 0 ? parsed : fallback
}

function isValidDateString(value: unknown): value is string {
  return typeof value === 'string' && value.length > 0 && !Number.isNaN(new Date(value).getTime())
}
