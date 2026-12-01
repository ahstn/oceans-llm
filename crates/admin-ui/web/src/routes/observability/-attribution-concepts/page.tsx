import { getRouteApi, Link } from '@tanstack/react-router'
import { Suspense } from 'react'

import { AppIcon } from '@/components/icons/app-icon'
import { PageHeader } from '@/components/layout/page-header'
import { Alert, AlertDescription, AlertTitle } from '@/components/ui/alert'
import { Button } from '@/components/ui/button'
import { Skeleton } from '@/components/ui/skeleton'
import { ToggleGroup, ToggleGroupItem } from '@/components/ui/toggle-group'

import { CONCEPT_WINDOWS, type ConceptWindow } from './metrics'
import { ReadinessBadge } from '@/components/attribution/parts'
import { READINESS, type Readiness } from '@/components/attribution/format'
import { CONCEPTS } from './concepts'

const Route = getRouteApi('/observability/attribution_/concepts')

// Design exploration for the Attribution page: eight candidate tabs on sample data, each widget
// labelled with how close it is to data Oceans already has.
export function AttributionConceptsPage() {
  const search = Route.useSearch()
  const navigate = Route.useNavigate()
  const concept = CONCEPTS.find((entry) => entry.id === search.tab) ?? CONCEPTS[0]
  const Concept = concept.component

  return (
    <div className="flex min-w-0 flex-1 flex-col gap-6">
      <PageHeader
        section="Observability · Concepts"
        title="Attribution"
        description={concept.question}
        actions={
          <ToggleGroup
            type="single"
            variant="outline"
            value={String(search.days)}
            onValueChange={(next) => {
              if (next)
                void navigate({ search: { tab: search.tab, days: Number(next) as ConceptWindow } })
            }}
            aria-label="Report window"
          >
            {CONCEPT_WINDOWS.map((window) => (
              <ToggleGroupItem key={window} value={String(window)}>
                {window}d
              </ToggleGroupItem>
            ))}
          </ToggleGroup>
        }
      />

      <nav
        aria-label="Attribution concepts"
        className="flex flex-wrap items-center gap-2 border-b pb-4"
      >
        {CONCEPTS.map((entry, index) => (
          <Button key={entry.id} asChild variant={entry.id === concept.id ? 'secondary' : 'ghost'}>
            <Link
              to="/observability/attribution/concepts"
              search={{ tab: entry.id, days: search.days }}
              aria-current={entry.id === concept.id ? 'page' : undefined}
            >
              <AppIcon icon={entry.icon} size={16} aria-hidden data-icon="inline-start" />
              <span className="text-muted-foreground tabular-nums">{index + 1}</span>
              {entry.label}
            </Link>
          </Button>
        ))}
      </nav>

      <Alert>
        <AlertTitle>Concept mockup on sample data</AlertTitle>
        <AlertDescription className="flex flex-col gap-2">
          <span>
            A fictional six-person team over 200 days, generated in the browser. Every section
            carries a badge that says how far it is from real data:
          </span>
          <span className="flex flex-wrap gap-x-4 gap-y-2">
            {(Object.keys(READINESS) as Readiness[]).map((level) => (
              <span key={level} className="inline-flex items-center gap-1.5 text-xs">
                <ReadinessBadge level={level} />
                <span className="text-muted-foreground">{READINESS[level].detail}</span>
              </span>
            ))}
          </span>
        </AlertDescription>
      </Alert>

      <Suspense fallback={<ConceptSkeleton />}>
        <Concept key={concept.id} days={search.days} />
      </Suspense>
    </div>
  )
}

function ConceptSkeleton() {
  return (
    <div className="flex flex-col gap-6" aria-busy>
      <div className="grid gap-3 sm:grid-cols-2 xl:grid-cols-4">
        {['a', 'b', 'c', 'd'].map((key) => (
          <Skeleton key={key} className="h-32 rounded-xl" />
        ))}
      </div>
      <Skeleton className="h-80 rounded-xl" />
    </div>
  )
}
