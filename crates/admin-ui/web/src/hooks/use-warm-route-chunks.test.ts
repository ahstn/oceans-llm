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

describe('warmRouteChunks default scheduler', () => {
  afterEach(() => {
    vi.restoreAllMocks()
    vi.useRealTimers()
  })

  function stubIdleCallback() {
    const callbacks: Array<() => void> = []
    const requestIdleCallback = vi.fn((callback: () => void) => callbacks.push(callback))
    const cancelIdleCallback = vi.fn()
    vi.stubGlobal('requestIdleCallback', requestIdleCallback)
    vi.stubGlobal('cancelIdleCallback', cancelIdleCallback)
    return { callbacks, requestIdleCallback, cancelIdleCallback }
  }

  it('waits for the load event, then for an idle callback', () => {
    vi.spyOn(document, 'readyState', 'get').mockReturnValue('loading')
    const idle = stubIdleCallback()
    const { router } = fakeRouter(['/a'])

    warmRouteChunks(router, ['/a'])
    expect(idle.requestIdleCallback).not.toHaveBeenCalled()

    window.dispatchEvent(new Event('load'))
    expect(idle.requestIdleCallback).toHaveBeenCalledWith(expect.any(Function), { timeout: 3000 })
    expect(router.loadRouteChunk).not.toHaveBeenCalled()

    idle.callbacks[0]()
    expect(router.loadRouteChunk).toHaveBeenCalledWith({ id: '/a' })
  })

  it('schedules nothing when stopped before the load event', () => {
    vi.spyOn(document, 'readyState', 'get').mockReturnValue('loading')
    const idle = stubIdleCallback()
    const { router } = fakeRouter(['/a'])

    warmRouteChunks(router, ['/a'])()
    window.dispatchEvent(new Event('load'))

    expect(idle.requestIdleCallback).not.toHaveBeenCalled()
  })

  it('cancels the idle callback when stopped after the page has loaded', () => {
    vi.spyOn(document, 'readyState', 'get').mockReturnValue('complete')
    const idle = stubIdleCallback()
    const { router } = fakeRouter(['/a'])

    warmRouteChunks(router, ['/a'])()

    expect(idle.cancelIdleCallback).toHaveBeenCalledWith(1)
  })

  it('falls back to a timer without requestIdleCallback, and stopping clears it', () => {
    vi.useFakeTimers()
    vi.spyOn(document, 'readyState', 'get').mockReturnValue('complete')
    vi.stubGlobal('requestIdleCallback', undefined)
    const { router } = fakeRouter(['/a'])

    warmRouteChunks(router, ['/a'])
    vi.advanceTimersByTime(199)
    expect(router.loadRouteChunk).not.toHaveBeenCalled()
    vi.advanceTimersByTime(1)
    expect(router.loadRouteChunk).toHaveBeenCalledOnce()

    const stopped = fakeRouter(['/a'])
    warmRouteChunks(stopped.router, ['/a'])()
    expect(vi.getTimerCount()).toBe(0)
    vi.advanceTimersByTime(1000)
    expect(stopped.router.loadRouteChunk).not.toHaveBeenCalled()
  })
})
