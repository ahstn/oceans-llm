import { createFileRoute, redirect } from '@tanstack/react-router'
import { pageBeyondLast } from '@/lib/pagination'
import { getAgentSessions } from '@/server/admin-data.functions'
import { normalizeSearch } from './-agent-sessions-search'
import { AgentSessionsPage } from './-agent-sessions-page'

export const Route = createFileRoute('/observability/agent-sessions')({
  validateSearch: (search: Record<string, unknown>) => normalizeSearch(search),
  // The open session lives in the URL but does not change the list, so it stays out of the
  // deps: opening or closing a session then reuses the loaded list instead of reading it again.
  loaderDeps: ({ search: { session_id: _sessionId, ...filters } }) => filters,
  loader: async ({ deps, location }) => {
    const sessionPage = await getAgentSessions({ data: deps })
    // A saved page past the end (sessions aged out, or a smaller page size) moves to the last page.
    const lastPage = pageBeyondLast(deps.page, deps.page_size ?? 50, sessionPage.data.total)
    if (lastPage !== null) {
      throw redirect({
        to: '/observability/agent-sessions',
        search: normalizeSearch({ ...location.search, page: lastPage }),
        replace: true,
      })
    }
    return sessionPage
  },
  component: AgentSessionsPage,
})
