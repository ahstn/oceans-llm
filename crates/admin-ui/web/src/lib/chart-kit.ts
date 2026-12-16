import { createIsomorphicFn } from '@tanstack/react-start'

/**
 * Starts downloading Recharts and the chart wrappers from a route loader, so they arrive alongside
 * the page's data rather than after the page renders its lazy charts. The charts import the same
 * modules on render; the module cache makes that free, and a failed download surfaces there. The
 * server renders charts itself, so this does nothing on the server.
 */
export const preloadChartKit = createIsomorphicFn().client(() => {
  Promise.all([import('recharts'), import('@/components/ui/chart')]).catch(() => undefined)
})
