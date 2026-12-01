import { Suspense, lazy, useState, useTransition } from 'react'
import { createFileRoute } from '@tanstack/react-router'
import { toast } from 'sonner'

import { preloadChartKit } from '@/lib/chart-kit'
import { AgentHarnessLabel } from '@/components/icons/agent-harness-icon'
import { PageHeader } from '@/components/layout/page-header'
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card'
import type { ChartConfig } from '@/components/ui/chart'
import { Empty, EmptyDescription, EmptyHeader, EmptyTitle } from '@/components/ui/empty'
import { Skeleton } from '@/components/ui/skeleton'
import { AdminTableHeader } from '@/components/shared/admin-table-header'
import { Table, TableBody, TableCell, TableRow } from '@/components/ui/table'
import { ToggleGroup, ToggleGroupItem } from '@/components/ui/toggle-group'
import { chartAnimation } from '@/lib/chart-motion'
import { formatTimestamp } from '@/lib/format'
import {
  getAttribution,
  getObservabilityHarnessUsage,
  refreshObservabilityHarnessUsage,
} from '@/server/admin-data.functions'
import type { HarnessUsageLeaderView, HarnessUsageRange, HarnessUsageView } from '@/types/api'

import {
  DeferredHarnessAttribution,
  HarnessAttributionSkeleton,
} from './-agent-harnesses/harness-attribution'
import { formatBucketDay, utcDayTicks } from './-bucket-axis'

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

const NUMBER_FORMATTER = new Intl.NumberFormat('en-US')

// Keep chart and ranking projections with their shared range and harness data derivation.
// oxlint-disable-next-line eslint/max-lines-per-function
export function AgentHarnessesPage() {
  const loaderData = Route.useLoaderData()
  const [usage, setUsage] = useState<HarnessUsageView>(loaderData.data)
  const [range, setRange] = useState<HarnessUsageRange>(toHarnessUsageRange(loaderData.data.range))
  const [isRefreshing, setIsRefreshing] = useState(false)
  const [isPending, startTransition] = useTransition()
  const isLoading = isPending || isRefreshing

  const chartSeries = usage.chart_harnesses.map((harness, index) => ({
    ...harness,
    key: `harness_${index + 1}`,
    color: `var(--chart-${index + 1})`,
    gradientId: `harness-fill-${index + 1}`,
  }))

  const chartConfig = chartSeries.reduce<ChartConfig>((config, harness) => {
    config[harness.key] = {
      label: (
        <AgentHarnessLabel harnessKey={harness.agent_harness_key} iconSize={14}>
          {harness.agent_harness_label}
        </AgentHarnessLabel>
      ),
      color: harness.color,
    }
    return config
  }, {})
  const chartKeyByHarnessKey = new Map(
    chartSeries.map((harness) => [harness.agent_harness_key, harness.key]),
  )

  const chartData = usage.series.map((point) => {
    const row: Record<string, number | string> = {
      bucket_start: point.bucket_start,
    }

    for (const harness of chartSeries) {
      row[harness.key] = 0
    }

    for (const value of point.values) {
      const chartKey = chartKeyByHarnessKey.get(value.agent_harness_key)
      if (chartKey) {
        row[chartKey] = value.request_count
      }
    }

    return row
  })
  const dayTicks = utcDayTicks(chartData.map((row) => String(row.bucket_start)))

  function refreshRange(nextRange: HarnessUsageRange) {
    setIsRefreshing(true)

    startTransition(async () => {
      try {
        const response = await refreshObservabilityHarnessUsage({
          data: {
            range: nextRange,
          },
        })
        setUsage(response.data)
        setRange(toHarnessUsageRange(response.data.range))
      } catch (error) {
        toast.error(getErrorMessage(error))
      } finally {
        setIsRefreshing(false)
      }
    })
  }

  return (
    <div className="flex min-w-0 flex-1 flex-col gap-6">
      <PageHeader
        section="Observability"
        title="Agent harnesses"
        description="Compare what each harness ships for its cost, and its request activity over time."
      />

      {loaderData.attributionEnabled && loaderData.attribution ? (
        <Suspense fallback={<HarnessAttributionSkeleton />}>
          <DeferredHarnessAttribution report={loaderData.attribution} />
        </Suspense>
      ) : null}

      <Card>
        <CardHeader className="flex flex-col gap-4 lg:flex-row lg:items-start lg:justify-between">
          <div className="flex flex-col gap-1">
            <CardTitle>Request activity</CardTitle>
            <CardDescription>
              Compare request counts for each harness in 12-hour periods.
            </CardDescription>
          </div>
          <ToggleGroup
            type="single"
            value={range}
            onValueChange={(value) => {
              if (value === '7d' || value === '31d') {
                refreshRange(value)
              }
            }}
            disabled={isLoading}
            className="justify-start lg:justify-end"
          >
            <ToggleGroupItem value="7d" aria-label="Last 7 days">
              7d
            </ToggleGroupItem>
            <ToggleGroupItem value="31d" aria-label="Last 31 days">
              31d
            </ToggleGroupItem>
          </ToggleGroup>
        </CardHeader>
        <CardContent>
          {isLoading ? (
            <HarnessChartSkeleton />
          ) : chartSeries.length === 0 ? (
            <HarnessEmptyState />
          ) : (
            <Suspense fallback={<HarnessChartSkeleton />}>
              <HarnessChart
                series={chartSeries}
                config={chartConfig}
                data={chartData}
                dayTicks={dayTicks}
              />
            </Suspense>
          )}
        </CardContent>
      </Card>

      <Card>
        <CardHeader>
          <CardTitle>Top Harnesses</CardTitle>
          <CardDescription>
            Ranked by request count for the selected range with input, output, and total tokens.
          </CardDescription>
        </CardHeader>
        <CardContent>
          {isLoading ? (
            <HarnessTableSkeleton />
          ) : usage.leaders.length === 0 ? (
            <HarnessEmptyState />
          ) : (
            <HarnessRankings leaders={usage.leaders} />
          )}
        </CardContent>
      </Card>
    </div>
  )
}

// Keep mobile and desktop projections together so harness metrics cannot drift.
// oxlint-disable-next-line eslint/max-lines-per-function
function HarnessRankings({ leaders }: { leaders: HarnessUsageLeaderView[] }) {
  return (
    <div className="flex flex-col gap-4">
      <div className="grid gap-3 md:hidden" data-testid="harness-usage-mobile-list">
        {leaders.map((leader, index) => (
          <article
            key={leader.agent_harness_key}
            className="border-border bg-surface-muted rounded-lg border p-4"
          >
            <div className="flex items-start gap-3">
              <span className="text-muted-foreground text-xs font-semibold">Rank {index + 1}</span>
              <div className="min-w-0">
                <p className="text-foreground font-semibold">
                  <AgentHarnessLabel harnessKey={leader.agent_harness_key}>
                    {leader.agent_harness_label}
                  </AgentHarnessLabel>
                </p>
                <p className="text-muted-foreground truncate font-mono text-xs">
                  {leader.agent_harness_key}
                </p>
              </div>
            </div>

            <dl className="mt-4 grid grid-cols-2 gap-3 text-sm">
              <div>
                <dt className="tracking-label text-muted-foreground text-xs font-semibold uppercase">
                  Requests
                </dt>
                <dd className="mt-1 tabular-nums">
                  {NUMBER_FORMATTER.format(leader.total_requests)}
                </dd>
              </div>
              <div>
                <dt className="tracking-label text-muted-foreground text-xs font-semibold uppercase">
                  Input tokens
                </dt>
                <dd className="mt-1 tabular-nums">{formatTokenCount(leader.prompt_tokens)}</dd>
              </div>
              <div>
                <dt className="tracking-label text-muted-foreground text-xs font-semibold uppercase">
                  Output tokens
                </dt>
                <dd className="mt-1 tabular-nums">{formatTokenCount(leader.completion_tokens)}</dd>
              </div>
              <div>
                <dt className="tracking-label text-muted-foreground text-xs font-semibold uppercase">
                  Total tokens
                </dt>
                <dd className="mt-1 tabular-nums">{formatTokenCount(leader.total_tokens)}</dd>
              </div>
            </dl>
          </article>
        ))}
      </div>

      <div className="border-border hidden overflow-hidden rounded-md border md:block">
        <Table data-testid="harness-usage-table" className="min-w-[64rem] text-left">
          <AdminTableHeader
            columns={[
              { label: 'Rank', narrow: true },
              'Harness',
              { label: 'Requests', align: 'right' },
              { label: 'Input tokens', align: 'right' },
              { label: 'Output tokens', align: 'right' },
              { label: 'Total tokens', align: 'right' },
              'Key',
            ]}
          />
          <TableBody>
            {leaders.map((leader, index) => (
              <TableRow key={leader.agent_harness_key}>
                <TableCell className="text-muted-foreground px-3 py-3 font-medium">
                  {index + 1}
                </TableCell>
                <TableCell className="px-3 py-3 font-medium">
                  <AgentHarnessLabel harnessKey={leader.agent_harness_key}>
                    {leader.agent_harness_label}
                  </AgentHarnessLabel>
                </TableCell>
                <TableCell className="px-3 py-3 text-right tabular-nums">
                  {NUMBER_FORMATTER.format(leader.total_requests)}
                </TableCell>
                <TableCell className="px-3 py-3 text-right tabular-nums">
                  {formatTokenCount(leader.prompt_tokens)}
                </TableCell>
                <TableCell className="px-3 py-3 text-right tabular-nums">
                  {formatTokenCount(leader.completion_tokens)}
                </TableCell>
                <TableCell className="px-3 py-3 text-right tabular-nums">
                  {formatTokenCount(leader.total_tokens)}
                </TableCell>
                <TableCell className="text-subtle-foreground px-3 py-3 font-mono text-xs">
                  {leader.agent_harness_key}
                </TableCell>
              </TableRow>
            ))}
          </TableBody>
        </Table>
      </div>
    </div>
  )
}

function formatTokenCount(value: number | null | undefined) {
  return value == null ? 'n/a' : NUMBER_FORMATTER.format(value)
}

function HarnessEmptyState() {
  return (
    <Empty>
      <EmptyHeader>
        <EmptyTitle>No harness data yet</EmptyTitle>
        <EmptyDescription>
          Harness usage appears after request logging captures gateway requests.
        </EmptyDescription>
      </EmptyHeader>
    </Empty>
  )
}

function HarnessChartSkeleton() {
  return <Skeleton data-testid="harness-chart-skeleton" className="h-[24rem] w-full" />
}

function HarnessTableSkeleton() {
  return <Skeleton data-testid="harness-table-skeleton" className="h-48 w-full" />
}

function getErrorMessage(error: unknown) {
  return error instanceof Error ? error.message : 'Harness usage could not be refreshed.'
}

function toHarnessUsageRange(value: string): HarnessUsageRange {
  return value === '31d' ? '31d' : '7d'
}

type HarnessChartSeries = {
  agent_harness_key: string
  key: string
  color: string
  gradientId: string
}

// Recharts stays out of the route chunk and the shared entry, and loads on first render like the
// leaderboard and usage cost charts.
const HarnessChart = lazy(async () => {
  const [
    { Area, AreaChart, CartesianGrid, XAxis },
    { ChartContainer, ChartLegend, ChartLegendContent, ChartTooltip, ChartTooltipContent },
  ] = await Promise.all([import('recharts'), import('@/components/ui/chart')])

  function HarnessChartComponent({
    series,
    config,
    data,
    dayTicks,
  }: {
    series: HarnessChartSeries[]
    config: ChartConfig
    data: Record<string, number | string>[]
    dayTicks: string[]
  }) {
    return (
      <ChartContainer config={config} className="h-[24rem] w-full">
        <AreaChart accessibilityLayer data={data} margin={{ left: 12, right: 12 }}>
          <defs>
            {series.map((harness) => (
              <linearGradient
                key={harness.gradientId}
                id={harness.gradientId}
                x1="0"
                y1="0"
                x2="0"
                y2="1"
              >
                <stop offset="5%" stopColor={harness.color} stopOpacity={0.35} />
                <stop offset="95%" stopColor={harness.color} stopOpacity={0.04} />
              </linearGradient>
            ))}
          </defs>
          <CartesianGrid vertical={false} />
          <XAxis
            dataKey="bucket_start"
            ticks={dayTicks}
            tickLine={false}
            axisLine={false}
            minTickGap={24}
            tickFormatter={formatBucketDay}
          />
          <ChartTooltip
            cursor={false}
            content={
              <ChartTooltipContent
                labelFormatter={(_, payload) =>
                  formatTimestamp(String(payload?.[0]?.payload?.bucket_start ?? ''))
                }
                formatter={(value, name) => (
                  <>
                    <span className="text-muted-foreground">
                      {config[String(name)]?.label ?? String(name)}
                    </span>
                    <span className="font-mono font-medium tabular-nums">
                      {NUMBER_FORMATTER.format(Number(value))} requests
                    </span>
                  </>
                )}
              />
            }
          />
          <ChartLegend content={<ChartLegendContent />} />
          {series.map((harness) => (
            <Area
              {...chartAnimation}
              key={harness.agent_harness_key}
              dataKey={harness.key}
              type="monotone"
              stroke={harness.color}
              fill={`url(#${harness.gradientId})`}
              fillOpacity={1}
              strokeWidth={2}
              stackId={undefined}
            />
          ))}
        </AreaChart>
      </ChartContainer>
    )
  }

  return { default: HarnessChartComponent }
})
