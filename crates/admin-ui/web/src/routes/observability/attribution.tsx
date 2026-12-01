import { createFileRoute, redirect } from '@tanstack/react-router'
import { getAttribution } from '@/server/admin-data.functions'
import {
  attributionReportDeps,
  attributionReportInput,
  reportShapeTab,
  attributionTabRedirect,
} from './-attribution/insights'
import { normalizeAttributionSearch } from './-attribution/shared'
import { AttributionPage } from './-attribution/page'

export const Route = createFileRoute('/observability/attribution')({
  validateSearch: (search: Record<string, unknown>) => normalizeAttributionSearch(search),
  loaderDeps: ({ search }) => attributionReportDeps(search),
  beforeLoad: ({ search, context }) => {
    const next = attributionTabRedirect(search, context.session)
    if (next) throw redirect({ to: '/observability/attribution', search: next, replace: true })
  },
  loader: ({ deps: { report, ...filters }, context }) => {
    const tab = reportShapeTab(report, context.session)
    const input = attributionReportInput({ ...filters, tab }, context.session)
    return input ? getAttribution({ data: input }) : null
  },
  component: AttributionPage,
})
