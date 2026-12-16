// Tabs reuse a signed-in session read for up to 30s (`routes/__root.tsx`), so a tab would not notice
// a sign-out in another tab until that read expires. Signing out tells the browser's other admin
// tabs on this channel, so they can drop their cached session and page data at once.
const CHANNEL_NAME = 'oceans-admin-session'
const SIGNED_OUT = 'signed-out'

// One channel per tab, for sending and listening alike. A channel never receives its own messages,
// so the tab that signs out isn't told about it.
let tabChannel: BroadcastChannel | null = null

function sessionChannel() {
  if (typeof BroadcastChannel === 'undefined') return null
  tabChannel ??= new BroadcastChannel(CHANNEL_NAME)
  return tabChannel
}

/** Tells the browser's other admin tabs that this one signed out. */
export function announceSignOut() {
  sessionChannel()?.postMessage(SIGNED_OUT)
}

/** Calls `listener` when another admin tab signs out. Returns the unsubscribe function. */
export function onSignOutElsewhere(listener: () => void): () => void {
  const channel = sessionChannel()
  if (!channel) return () => undefined
  function handleMessage(event: MessageEvent<unknown>) {
    if (event.data === SIGNED_OUT) listener()
  }
  channel.addEventListener('message', handleMessage)
  return () => channel.removeEventListener('message', handleMessage)
}
