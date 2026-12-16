import { createFileRoute } from '@tanstack/react-router'
import { isPlatformAdminSession } from '@/routes/-auth-routing'
import { getTeams, getTeamDirectory } from '@/server/admin-data.functions'
import { TeamsPage } from './-teams/page'

export const Route = createFileRoute('/identity/teams')({
  loader: ({ context }) =>
    isPlatformAdminSession(context.session) ? getTeams() : getTeamDirectory(),
  component: TeamsPage,
})
