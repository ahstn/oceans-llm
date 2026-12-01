import { createFileRoute } from '@tanstack/react-router'
import { getUsageCosts } from '@/server/admin-data.functions'
import { UsageCostsPage } from './-usage-costs/page'

export const Route = createFileRoute('/observability/usage-costs')({
  loader: () => getUsageCosts(),
  component: UsageCostsPage,
})
