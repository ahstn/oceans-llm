import { createFileRoute, redirect } from '@tanstack/react-router'
import { pageBeyondLast } from '@/lib/pagination'
import { getRequestLogs } from '@/server/admin-data.functions'
import { defaultRequestLogPageSize, normalizeFilterSearch } from './-request-logs-search'
import { RequestLogsPage } from './-request-logs-page'

export const Route = createFileRoute('/observability/request-logs')({
  validateSearch: (search: Record<string, unknown>) => normalizeFilterSearch(search),
  loaderDeps: ({ search }) => search,
  loader: async ({ deps }) => {
    const logPage = await getRequestLogs({ data: deps })
    // A saved page past the end (rows aged out, or a smaller page size) moves to the last page.
    const lastPage = pageBeyondLast(
      deps.page ?? undefined,
      deps.page_size ?? defaultRequestLogPageSize,
      logPage.data.total,
      logPage.data.total_capped,
    )
    if (lastPage !== null) {
      throw redirect({
        to: '/observability/request-logs',
        search: normalizeFilterSearch({ ...deps, page: lastPage }),
        replace: true,
      })
    }
    return logPage
  },
  component: RequestLogsPage,
})
