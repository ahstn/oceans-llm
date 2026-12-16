import { useRouter } from '@tanstack/react-router'
import { useEffect } from 'react'

/** The part of the router that warming uses. It loads route chunks, never loaders. */
export interface RouteChunkLoader<TRoute> {
  getMatchedRoutes: (pathname: string) => readonly [unknown, unknown, TRoute | undefined]
  loadRouteChunk: (route: TRoute) => Promise<void> | undefined
}

interface WarmOptions {
  /** How many chunk downloads run at once. */
  concurrency?: number
  /** Waits until the browser is idle; tests replace it. */
  whenIdle?: (callback: () => void) => () => void
}

const DEFAULT_CONCURRENCY = 3

/**
 * Downloads the code-split chunks of `paths` once the browser is idle, so the first visit to each
 * page doesn't wait for its chunk. It runs no loaders and sends no server function requests. It
 * returns a function that stops downloads that haven't started.
 */
export function warmRouteChunks<TRoute>(
  router: RouteChunkLoader<TRoute>,
  paths: readonly string[],
  { concurrency = DEFAULT_CONCURRENCY, whenIdle = afterLoadWhenIdle }: WarmOptions = {},
) {
  if (prefersReducedData()) return () => {}
  const queue = [...new Set(paths)].filter(Boolean)
  let stopped = false

  const next = async (): Promise<void> => {
    const path = queue.shift()
    if (stopped || path === undefined) return
    const route = router.getMatchedRoutes(path)[2]
    // A failed download is not fatal: the router fetches the chunk again on navigation.
    if (route) await router.loadRouteChunk(route)?.catch(() => undefined)
    return next()
  }

  const cancelIdle = whenIdle(() => {
    for (let lane = 0; lane < concurrency; lane++) void next()
  })
  return () => {
    stopped = true
    cancelIdle()
  }
}

/** Warms the chunks of `paths` in the background after the current page has loaded. */
export function useWarmRouteChunks(paths: readonly string[]) {
  const router = useRouter()
  const key = paths.join('\n')
  useEffect(() => warmRouteChunks(router, key.split('\n')), [router, key])
}

function prefersReducedData() {
  const connection = (
    navigator as Navigator & { connection?: { saveData?: boolean; effectiveType?: string } }
  ).connection
  return Boolean(connection?.saveData || connection?.effectiveType?.endsWith('2g'))
}

function afterLoadWhenIdle(callback: () => void) {
  let cancel = () => {}
  const schedule = () => {
    if (typeof window.requestIdleCallback === 'function') {
      const handle = window.requestIdleCallback(callback, { timeout: 3000 })
      cancel = () => window.cancelIdleCallback(handle)
    } else {
      const handle = window.setTimeout(callback, 200)
      cancel = () => window.clearTimeout(handle)
    }
  }
  if (document.readyState === 'complete') {
    schedule()
    return () => cancel()
  }
  window.addEventListener('load', schedule, { once: true })
  return () => {
    window.removeEventListener('load', schedule)
    cancel()
  }
}
