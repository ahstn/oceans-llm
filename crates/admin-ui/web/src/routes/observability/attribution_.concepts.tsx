import { createFileRoute, redirect } from '@tanstack/react-router'

import { DEFAULT_ATTRIBUTION_WINDOW } from './-attribution/shared'
import { CONCEPT_WINDOWS, type ConceptWindow } from './-attribution-concepts/metrics'
import { CONCEPTS } from './-attribution-concepts/concepts'
import { AttributionConceptsPage } from './-attribution-concepts/page'

type ConceptSearch = { tab: string; days: ConceptWindow }

export const Route = createFileRoute('/observability/attribution_/concepts')({
  validateSearch: (search: Record<string, unknown>): ConceptSearch => {
    const tab = CONCEPTS.some((concept) => concept.id === search.tab)
      ? String(search.tab)
      : 'impact'
    const days = CONCEPT_WINDOWS.find((window) => window === Number(search.days)) ?? 30
    return { tab, days }
  },
  // Off unless `attribution.pages.concepts` is on in the gateway config.
  beforeLoad: ({ context }) => {
    if (!context.session?.capabilities.attribution_tabs.includes('concepts')) {
      throw redirect({
        to: '/observability/attribution',
        search: { days: DEFAULT_ATTRIBUTION_WINDOW },
      })
    }
  },
  component: AttributionConceptsPage,
})
