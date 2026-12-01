import { createFileRoute } from '@tanstack/react-router'
import { AccountReadyPage } from './-account-ready-page'

export const Route = createFileRoute('/account-ready')({
  validateSearch: (search: Record<string, unknown>) => ({
    mode:
      search.mode === 'oauth' || search.mode === 'oidc' || search.mode === 'password'
        ? search.mode
        : undefined,
    email: typeof search.email === 'string' ? search.email : undefined,
  }),
  component: AccountReadyPage,
})
