import { createFileRoute, type SearchSchemaInput } from '@tanstack/react-router'
import { AuthLayoutPending } from '@/components/layout/auth-layout'
import { getOidcLoginOptions } from '@/server/admin-data.functions'
import { LoginPage } from './-login-page'

export const Route = createFileRoute('/login')({
  validateSearch: (search: { redirect?: string; sso_error?: string } & SearchSchemaInput) => ({
    redirect: typeof search.redirect === 'string' ? search.redirect : undefined,
    sso_error: typeof search.sso_error === 'string' ? search.sso_error : undefined,
  }),
  loader: async () => {
    try {
      return await getOidcLoginOptions()
    } catch {
      return {
        oidcProviders: {
          data: { providers: [] },
          meta: { generated_at: new Date().toISOString() },
        },
        oauthProviders: {
          data: { providers: [] },
          meta: { generated_at: new Date().toISOString() },
        },
        startOrigin: '',
      }
    }
  },
  component: LoginPage,
  pendingComponent: AuthLayoutPending,
})
