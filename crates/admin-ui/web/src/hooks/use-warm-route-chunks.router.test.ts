import { describe, expect, it } from 'vitest'

import { adminNavSections } from '@/components/layout/admin-nav'
import { getRouter } from '@/router'

import { warmRouteChunks } from './use-warm-route-chunks'

// The warming unit tests use a fake router. This one checks the real route tree, so a change in
// what `getMatchedRoutes` returns can't turn warming into a silent no-op.
describe('warmRouteChunks with the app router', () => {
  const paths = adminNavSections.flatMap((section) => section.items.map((item) => item.to))

  it.each(paths)('resolves the sidebar path %s to its own route', (path) => {
    const route = getRouter().getMatchedRoutes(path)[2]
    expect(route?.fullPath.replace(/\/$/, '')).toBe(path.replace(/\/$/, ''))
  })

  it('loads a route chunk for every sidebar page', () => {
    const router = getRouter()
    const loaded: Array<string | undefined> = []
    warmRouteChunks(
      {
        getMatchedRoutes: (path) => router.getMatchedRoutes(path),
        loadRouteChunk: (route) => {
          loaded.push(route.fullPath?.replace(/\/$/, ''))
          return Promise.resolve()
        },
      },
      paths,
      { concurrency: paths.length, whenIdle: (callback) => (callback(), () => {}) },
    )
    const expected = new Set(paths.map((path) => path.replace(/\/$/, '')))
    expect(new Set(loaded)).toEqual(expected)
    expect(loaded).toHaveLength(expected.size)
  })
})
