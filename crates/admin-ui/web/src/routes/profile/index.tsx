import { createFileRoute } from '@tanstack/react-router'
import { loadProfilePage } from './-components/profile-page'
import { ProfileOverviewPage } from './-page'

export const Route = createFileRoute('/profile/')({
  loader: () => loadProfilePage(),
  component: ProfileOverviewPage,
})
