/**
 * Reuses a signed-in session read for `reuseMs`. A read that finds no session, or fails, is never
 * reused, so signing in and recovering from an error take effect on the next read.
 */
export function createSessionReuse<TResponse extends { data: unknown }>(
  readSession: () => Promise<TResponse>,
  reuseMs: number,
) {
  let cached: { read: Promise<TResponse>; expiresAt: number } | null = null

  function forget(read: Promise<TResponse>) {
    if (cached?.read === read) cached = null
  }

  return function read(): Promise<TResponse> {
    if (cached && Date.now() < cached.expiresAt) return cached.read
    const read = readSession().then(
      (response) => {
        if (!response.data) forget(read)
        return response
      },
      (error: unknown) => {
        forget(read)
        throw error
      },
    )
    cached = { read, expiresAt: Date.now() + reuseMs }
    return read
  }
}
