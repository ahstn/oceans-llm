import { createFileRoute } from '@tanstack/react-router'
import { preloadChartKit } from '@/lib/chart-kit'
import { getObservabilityLeaderboard } from '@/server/admin-data.functions'
import { ObservabilityLeaderboardPage } from './-leaderboard-page'

export const Route = createFileRoute('/observability/leaderboard')({
  loader: () => {
    preloadChartKit()
    return getObservabilityLeaderboard({ data: { range: '7d' } })
  },
  component: ObservabilityLeaderboardPage,
})
