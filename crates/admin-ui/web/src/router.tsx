import { QueryClient } from '@tanstack/react-query'
import { createRouter } from '@tanstack/react-router'
import { setupRouterSsrQueryIntegration } from '@tanstack/react-router-ssr-query'

import { RoutePendingSkeleton } from '@/components/layout/route-pending'
import { routeTree } from './routeTree.gen'

export function getRouter() {
  const queryClient = new QueryClient()

  const router = createRouter({
    routeTree,
    basepath: '/admin',
    context: { queryClient },
    defaultPreload: 'intent',
    // A page visited again within 15s shows its cached loader data without fetching it again.
    // Mutations call `router.invalidate()`, which reloads every cached match whatever its age.
    defaultStaleTime: 15_000,
    // The header's progress bar covers short waits. A navigation still loading after 1s swaps the
    // page for a skeleton, held for at least 500ms so it doesn't flash. Both are the router's
    // defaults, written out because the skeleton's timing is a design decision.
    defaultPendingComponent: RoutePendingSkeleton,
    defaultPendingMs: 1000,
    defaultPendingMinMs: 500,
    scrollRestoration: true,
  })

  setupRouterSsrQueryIntegration({ router, queryClient })

  return router
}

declare module '@tanstack/react-router' {
  interface Register {
    router: ReturnType<typeof getRouter>
  }
}
