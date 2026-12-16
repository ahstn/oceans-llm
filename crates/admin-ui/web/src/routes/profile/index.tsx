import { createFileRoute } from '@tanstack/react-router'
import { preloadChartKit } from '@/lib/chart-kit'
import { loadProfilePage } from './-components/profile-page'
import { ProfileOverviewPage } from './-page'

export const Route = createFileRoute('/profile/')({
  loader: () => {
    preloadChartKit()
    return loadProfilePage()
  },
  component: ProfileOverviewPage,
})
