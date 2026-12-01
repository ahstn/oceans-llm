import { createFileRoute } from '@tanstack/react-router'
import { getObservabilityLeaderboard } from '@/server/admin-data.functions'
import { ObservabilityLeaderboardPage } from './-leaderboard-page'

export const Route = createFileRoute('/observability/leaderboard')({
  loader: () => getObservabilityLeaderboard({ data: { range: '7d' } }),
  component: ObservabilityLeaderboardPage,
})
