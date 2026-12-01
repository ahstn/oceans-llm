import type { McpInvocationFiltersInput, McpInvocationStatus } from '@/types/api'

export function normalizeFilterSearch(search: Record<string, unknown>): McpInvocationFiltersInput {
  const status = searchParamValue(search.status)
  return {
    request_id: searchParamValue(search.request_id),
    server_display_key: searchParamValue(search.server_display_key),
    tool_display_key: searchParamValue(search.tool_display_key),
    mcp_method: searchParamValue(search.mcp_method),
    api_key_id: searchParamValue(search.api_key_id),
    user_id: searchParamValue(search.user_id),
    team_id: searchParamValue(search.team_id),
    status: isMcpInvocationStatus(status) ? status : undefined,
    policy_result: searchParamValue(search.policy_result),
    occurred_at_start: searchParamValue(search.occurred_at_start),
    occurred_at_end: searchParamValue(search.occurred_at_end),
  }
}

function searchParamValue(value: unknown): string | undefined {
  if (typeof value !== 'string') {
    return undefined
  }

  const trimmed = value.trim()
  return trimmed.length > 0 ? trimmed : undefined
}

function isMcpInvocationStatus(value: string | undefined): value is McpInvocationStatus {
  return (
    value === 'success' ||
    value === 'unauthorized' ||
    value === 'policy_denied' ||
    value === 'upstream_error' ||
    value === 'gateway_error' ||
    value === 'timeout' ||
    value === 'invalid_request'
  )
}
