import { useTransition } from 'react'
import { getRouteApi, Link, useRouter } from '@tanstack/react-router'
import { Settings02Icon } from '@hugeicons/core-free-icons'

import { GuardrailsDashboard } from '@/components/guardrails/guardrails-dashboard'
import { AppIcon } from '@/components/icons/app-icon'
import { PageHeader } from '@/components/layout/page-header'
import { Button } from '@/components/ui/button'
import type { GuardrailDecisionFiltersInput } from '@/types/api'
import { normalizeFilterValues } from './-guardrails-search'

const Route = getRouteApi('/observability/guardrails')

export function GuardrailsPage() {
  const { decisions } = Route.useLoaderData()
  const search = Route.useSearch()
  const router = useRouter()
  const [pending, startTransition] = useTransition()

  const navigate = (next: GuardrailDecisionFiltersInput) =>
    startTransition(async () => {
      await router.navigate({ to: '/observability/guardrails', search: next })
    })

  return (
    <div className="flex min-w-0 flex-1 flex-col gap-6">
      <PageHeader
        section="Observability"
        title="Guardrails"
        description="Review privacy-safe guardrail decisions."
        actions={
          <Button variant="outline" size="sm" asChild>
            <Link to="/guardrails">
              <AppIcon icon={Settings02Icon} data-icon="inline-start" aria-hidden />
              Configure
            </Link>
          </Button>
        }
      />
      <GuardrailsDashboard
        decisions={decisions}
        search={search}
        pending={pending}
        onSearch={navigate}
        onPage={(page) =>
          navigate({ ...normalizeFilterValues(search), page, page_size: decisions.page_size })
        }
      />
    </div>
  )
}
