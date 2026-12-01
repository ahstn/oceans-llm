import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'

import { createSessionReuse } from '@/routes/-session-reuse'

type Response = { data: { user: string } | null }

describe('createSessionReuse', () => {
  beforeEach(() => {
    vi.useFakeTimers()
  })

  afterEach(() => {
    vi.useRealTimers()
  })

  it('reuses a signed-in session read until the window passes', async () => {
    const readSession = vi.fn(async (): Promise<Response> => ({ data: { user: 'ada' } }))
    const read = createSessionReuse(readSession, 30_000)

    await read()
    vi.advanceTimersByTime(29_999)
    await read()
    expect(readSession).toHaveBeenCalledTimes(1)

    vi.advanceTimersByTime(1)
    await read()
    expect(readSession).toHaveBeenCalledTimes(2)
  })

  it('shares one request between reads made while it is in flight', async () => {
    const readSession = vi.fn(async (): Promise<Response> => ({ data: { user: 'ada' } }))
    const read = createSessionReuse(readSession, 30_000)

    await Promise.all([read(), read()])
    expect(readSession).toHaveBeenCalledTimes(1)
  })

  it('never reuses a read that found no session', async () => {
    const readSession = vi.fn(async (): Promise<Response> => ({ data: null }))
    const read = createSessionReuse(readSession, 30_000)

    await read()
    await read()
    expect(readSession).toHaveBeenCalledTimes(2)
  })

  it('never reuses a failed read', async () => {
    const readSession = vi
      .fn<() => Promise<Response>>()
      .mockRejectedValueOnce(new Error('gateway unavailable'))
      .mockResolvedValue({ data: { user: 'ada' } })
    const read = createSessionReuse(readSession, 30_000)

    await expect(read()).rejects.toThrow('gateway unavailable')
    await expect(read()).resolves.toEqual({ data: { user: 'ada' } })
    expect(readSession).toHaveBeenCalledTimes(2)
  })
})
