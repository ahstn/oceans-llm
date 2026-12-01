import { afterEach, describe, expect, it, vi } from 'vitest'

import { announceSignOut, onSignOutElsewhere } from '@/lib/session-broadcast'

// Another tab is any other channel with the same name.
const CHANNEL_NAME = 'oceans-admin-session'

describe('session broadcast', () => {
  const cleanups: Array<() => void> = []

  function openOtherTab() {
    const channel = new BroadcastChannel(CHANNEL_NAME)
    cleanups.push(() => channel.close())
    return channel
  }

  afterEach(() => {
    for (const cleanup of cleanups.splice(0)) cleanup()
  })

  it('tells other tabs when this one signs out, but not itself', async () => {
    const otherTab = openOtherTab()
    const received = vi.fn()
    otherTab.onmessage = (event: MessageEvent<unknown>) => received(event.data)
    const ownListener = vi.fn()
    cleanups.push(onSignOutElsewhere(ownListener))

    announceSignOut()

    await vi.waitFor(() => expect(received).toHaveBeenCalledWith('signed-out'))
    expect(ownListener).not.toHaveBeenCalled()
  })

  it('calls the listener when another tab signs out, and ignores other messages', async () => {
    const listener = vi.fn()
    cleanups.push(onSignOutElsewhere(listener))
    const otherTab = openOtherTab()

    otherTab.postMessage('something-else')
    otherTab.postMessage('signed-out')

    await vi.waitFor(() => expect(listener).toHaveBeenCalledOnce())
  })

  it('stops calling the listener once unsubscribed', async () => {
    const listener = vi.fn()
    const unsubscribe = onSignOutElsewhere(listener)
    const witness = vi.fn()
    cleanups.push(onSignOutElsewhere(witness))
    const otherTab = openOtherTab()

    unsubscribe()
    otherTab.postMessage('signed-out')

    await vi.waitFor(() => expect(witness).toHaveBeenCalledOnce())
    expect(listener).not.toHaveBeenCalled()
  })
})
