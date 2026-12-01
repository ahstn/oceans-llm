import { afterEach, describe, expect, it, vi } from 'vitest'

import { warmRouteChunks } from './use-warm-route-chunks'

type Route = { id: string }

function fakeRouter(known: string[]) {
  const pending: Array<{ id: string; resolve: () => void; reject: (error: Error) => void }> = []
  const router = {
    getMatchedRoutes: (path: string) =>
      [[], {}, known.includes(path) ? { id: path } : undefined] as const,
    loadRouteChunk: vi.fn(
      (route: Route) =>
        new Promise<void>((resolve, reject) => pending.push({ id: route.id, resolve, reject })),
    ),
  }
  return { router, pending }
}

function manualIdle() {
  let run: (() => void) | undefined
  const cancel = vi.fn()
  return {
    whenIdle: (callback: () => void) => {
      run = callback
      return cancel
    },
    fire: () => run?.(),
    cancel,
  }
}

const settle = () => new Promise((resolve) => setTimeout(resolve, 0))

afterEach(() => {
  vi.unstubAllGlobals()
})

describe('warmRouteChunks', () => {
  it('waits for idle, then loads each known route once with bounded concurrency', async () => {
    const { router, pending } = fakeRouter(['/a', '/b', '/c', '/d'])
    const idle = manualIdle()

    warmRouteChunks(router, ['/a', '/b', '/a', '/missing', '/c', '/d'], {
      concurrency: 2,
      whenIdle: idle.whenIdle,
    })
    expect(router.loadRouteChunk).not.toHaveBeenCalled()

    idle.fire()
    await settle()
    expect(pending.map((entry) => entry.id)).toEqual(['/a', '/b'])

    pending[0].resolve()
    pending[1].reject(new Error('offline'))
    await settle()
    expect(pending.map((entry) => entry.id)).toEqual(['/a', '/b', '/c', '/d'])
  })

  it('starts nothing new once stopped', async () => {
    const { router, pending } = fakeRouter(['/a', '/b'])
    const idle = manualIdle()

    const stop = warmRouteChunks(router, ['/a', '/b'], { concurrency: 1, whenIdle: idle.whenIdle })
    idle.fire()
    await settle()
    stop()
    pending[0].resolve()
    await settle()

    expect(pending.map((entry) => entry.id)).toEqual(['/a'])
    expect(idle.cancel).toHaveBeenCalledOnce()
  })

  it('skips warming when the connection asks to save data', () => {
    vi.stubGlobal('navigator', { connection: { saveData: true } })
    const { router } = fakeRouter(['/a'])
    const idle = manualIdle()

    warmRouteChunks(router, ['/a'], { whenIdle: idle.whenIdle })
    idle.fire()

    expect(router.loadRouteChunk).not.toHaveBeenCalled()
  })
})
