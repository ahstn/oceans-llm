import { Card, CardContent, CardHeader } from '@/components/ui/card'
import { Skeleton } from '@/components/ui/skeleton'

const SKELETON_ROWS = ['first', 'second', 'third', 'fourth', 'fifth'] as const

/**
 * The page slot's placeholder when a navigation's loaders outlast the router's `defaultPendingMs`.
 * It follows `PageHeader` and a table card, the shape most admin pages share, so the real page
 * replaces it without a large jump. The app shell and the header's progress bar stay in place.
 */
export function RoutePendingSkeleton() {
  return (
    <div role="status" aria-label="Loading page" className="flex min-w-0 flex-1 flex-col gap-6">
      <div className="flex flex-col gap-2">
        <Skeleton className="h-5 w-24" />
        <Skeleton className="h-8 w-64 max-w-full" />
        <Skeleton className="h-5 w-full max-w-xl" />
      </div>
      <Card>
        <CardHeader>
          <Skeleton className="h-5 w-40" />
          <Skeleton className="h-4 w-72 max-w-full" />
        </CardHeader>
        <CardContent className="flex flex-col gap-3">
          {SKELETON_ROWS.map((row) => (
            <Skeleton key={row} className="h-10 w-full" />
          ))}
        </CardContent>
      </Card>
    </div>
  )
}
