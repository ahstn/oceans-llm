import { createFileRoute } from '@tanstack/react-router'
import { preloadChartKit } from '@/lib/chart-kit'
import { getAttribution, getObservabilityHarnessUsage } from '@/server/admin-data.functions'
import { AgentHarnessesPage } from './-agent-harnesses/page'

export const Route = createFileRoute('/observability/agent-harnesses')({
  loader: async ({ context }) => {
    preloadChartKit()
    // With every Attribution report tab turned off, attribution is off for this gateway, so the
    // page reads no report and leaves the section out.
    const attributionEnabled = (context.session?.capabilities.attribution_tabs ?? []).some(
      (tab) => tab !== 'concepts',
    )
    // The report is not awaited: request activity renders at once and the attribution section
    // streams in when it is ready. A failed report resolves to `null`, which the section shows.
    const attribution = attributionEnabled
      ? getAttribution({ data: { days: 7, shape: 'harness' } }).then(
          (response) => response.data,
          () => null,
        )
      : null
    const usage = await getObservabilityHarnessUsage({ data: { range: '7d' } })
    return { ...usage, attributionEnabled, attribution }
  },
  component: AgentHarnessesPage,
})
