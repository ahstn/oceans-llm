import { useTransition } from 'react'
import { getRouteApi, useRouter } from '@tanstack/react-router'

import { AuditLogTable } from '@/components/audit/audit-log-table'
import { PageHeader } from '@/components/layout/page-header'
import type { AuditLogFiltersInput } from '@/types/api'
const Route = getRouteApi('/observability/audit-log')

export function AuditLogPage() {
  const { page } = Route.useLoaderData()
  const search = Route.useSearch()
  const router = useRouter()
  const [pending, startTransition] = useTransition()

  const navigate = (next: AuditLogFiltersInput) =>
    startTransition(async () => {
      await router.navigate({ to: '/observability/audit-log', search: next })
    })

  return (
    <div className="flex min-w-0 flex-1 flex-col gap-6">
      <PageHeader
        section="Observability"
        title="Audit Log"
        description="Review administrator changes to keys, identity, budgets, rate limits, sessions and MCP access."
      />
      <AuditLogTable page={page} search={search} pending={pending} onSearch={navigate} />
    </div>
  )
}
