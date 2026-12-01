import { createFileRoute } from '@tanstack/react-router'
import { preloadChartKit } from '@/lib/chart-kit'
import { getUsageCosts } from '@/server/admin-data.functions'
import { UsageCostsPage } from './-usage-costs/page'

export const Route = createFileRoute('/observability/usage-costs')({
  loader: () => {
    preloadChartKit()
    return getUsageCosts()
  },
  component: UsageCostsPage,
})
