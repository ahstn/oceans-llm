import { createFileRoute } from '@tanstack/react-router'
import { getOauthAuthorization } from '@/server/admin-data.functions'
import type { OauthAuthorizationRequestView } from '@/types/api'
import { OauthConsentPage } from './-consent-page'

type ConsentSearch = {
  /** Set by the gateway's `/oauth/authorize` redirect. */
  request_id?: string
}

type ConsentLoaderData =
  | { status: 'ready'; request: OauthAuthorizationRequestView }
  | { status: 'unavailable' }
  | { status: 'error' }

export const Route = createFileRoute('/oauth/consent')({
  validateSearch: (search: Record<string, unknown>): ConsentSearch => ({
    request_id: typeof search.request_id === 'string' ? search.request_id : undefined,
  }),
  loaderDeps: ({ search }) => ({ requestId: search.request_id }),
  loader: async ({ deps }): Promise<ConsentLoaderData> => {
    if (!deps.requestId) return { status: 'unavailable' }
    try {
      const request = await getOauthAuthorization({ data: { requestId: deps.requestId } })
      // Expired, already decided, or unknown requests all need a fresh sign-in.
      return request ? { status: 'ready', request } : { status: 'unavailable' }
    } catch {
      // The request may still be valid; let the user retry.
      return { status: 'error' }
    }
  },
  component: OauthConsentPage,
})
