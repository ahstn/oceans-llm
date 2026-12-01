/// <reference types="vite/client" />

import type { ReactNode } from 'react'
import { queryOptions, useQuery, type QueryClient } from '@tanstack/react-query'
import { createIsomorphicFn } from '@tanstack/react-start'
import {
  HeadContent,
  Navigate,
  Outlet,
  Scripts,
  createRootRouteWithContext,
  redirect,
  useRouterState,
} from '@tanstack/react-router'
import { Toaster } from 'sonner'

import { AppShell } from '@/components/layout/app-shell'
import { GlobalErrorPage } from '@/components/layout/global-error-page'
import { TooltipProvider } from '@/components/ui/tooltip'
import { getAuthSession, getOceansVersion } from '@/server/admin-data.functions'
// Start resolves this stylesheet from the client manifest when it renders the document head.
import '@/styles/globals.css'
import faviconUrl from '@/assets/oceans-logo-rounded-square.png?url'
import {
  buildRedirectTarget,
  canAccessSignedInPath,
  defaultSignedInPath,
  isPublicAdminRoute,
  normalizeAdminPath,
} from '@/routes/-auth-routing'
import { createSessionReuse } from '@/routes/-session-reuse'

// The root `beforeLoad` runs before any loader on every client navigation and hover preload, so a
// fresh session read put one gateway round trip in front of every page. The browser reuses a
// signed-in session read for 30s instead. Server functions still forward the session cookie and the
// gateway authorises each call, so a reused read can only be late to notice a sign-out elsewhere or
// a role change; it never grants access. Signing in or out and changing the password reload the
// page, which starts a new cache, and signing out reloads the browser's other admin tabs too
// (`lib/session-broadcast.ts`).
const readClientSession = createSessionReuse(() => getAuthSession(), 30_000)

const loadAuthSession = createIsomorphicFn()
  .server(async () => {
    const { getSession } = await import('@/server/admin-data.server')
    return getSession()
  })
  .client(readClientSession)

// The version belongs to the deployment. A fresh document gets a fresh QueryClient.
const gatewayVersionQuery = queryOptions({
  queryKey: ['gateway-version'],
  queryFn: () => getOceansVersion(),
  staleTime: (query) => (query.state.data ? Infinity : 0),
  retry: false,
})

// SSR runs this loader alongside the page loader and hydrates the result into the browser.
const prefetchGatewayVersion = createIsomorphicFn().server((queryClient: QueryClient) =>
  queryClient.prefetchQuery(gatewayVersionQuery),
)

export const Route = createRootRouteWithContext<{ queryClient: QueryClient }>()({
  beforeLoad: async ({ location }) => {
    const currentPath = normalizeAdminPath(location.pathname)
    const isPublicRoute = isPublicAdminRoute(currentPath)
    const { data: session } = await loadAuthSession()

    if (isPublicRoute) {
      if (currentPath === '/login' && session) {
        throw redirect({
          to: session.must_change_password ? '/change-password' : defaultSignedInPath(session),
        })
      }

      if (currentPath === '/change-password' && !session) {
        throw redirect({
          to: '/login',
          search: { redirect: '/change-password' },
        })
      }

      return { session }
    }

    if (!session) {
      throw redirect({
        to: '/login',
        search: {
          redirect: buildRedirectTarget(location.pathname, location.search),
        },
      })
    }

    if (session.must_change_password && currentPath !== '/change-password') {
      throw redirect({ to: '/change-password' })
    }

    if (!canAccessSignedInPath(session, currentPath)) {
      throw redirect({ to: defaultSignedInPath(session) })
    }

    return { session }
  },
  loader: ({ context, location }) => {
    if (context.session && !isPublicAdminRoute(normalizeAdminPath(location.pathname))) {
      return prefetchGatewayVersion(context.queryClient)
    }
  },
  errorComponent: RootErrorComponent,
  head: () => ({
    meta: [
      { charSet: 'utf-8' },
      { name: 'viewport', content: 'width=device-width, initial-scale=1' },
      { title: 'Oceans Gateway Admin' },
      {
        name: 'description',
        content: 'Oceans LLM gateway control plane powered by TanStack Start',
      },
    ],
    links: [
      { rel: 'icon', type: 'image/png', href: faviconUrl },
      { rel: 'apple-touch-icon', href: faviconUrl },
    ],
  }),
  component: RootComponent,
})

function RootErrorComponent(props: Parameters<typeof GlobalErrorPage>[0]) {
  return (
    <RootDocument>
      <GlobalErrorPage {...props} />
    </RootDocument>
  )
}

function RootComponent() {
  const location = useRouterState({
    select: (state) => state.location,
  })
  const currentPath = normalizeAdminPath(location.pathname)
  const isPublicRoute = isPublicAdminRoute(currentPath)
  const { session } = Route.useRouteContext()
  const { data: oceansVersion } = useQuery({
    ...gatewayVersionQuery,
    enabled: Boolean(session) && !isPublicRoute,
  })

  if (!isPublicRoute && !session) {
    return (
      <RootDocument>
        <Navigate
          to="/login"
          search={{ redirect: buildRedirectTarget(location.pathname, location.search) }}
          replace
        />
      </RootDocument>
    )
  }

  if (!isPublicRoute && session?.must_change_password) {
    return (
      <RootDocument>
        <Navigate to="/change-password" />
      </RootDocument>
    )
  }

  if (!isPublicRoute && session && !canAccessSignedInPath(session, currentPath)) {
    return (
      <RootDocument>
        <Navigate to={defaultSignedInPath(session)} replace />
      </RootDocument>
    )
  }

  return (
    <RootDocument>
      {isPublicRoute ? (
        <Outlet />
      ) : session ? (
        <AppShell session={session} oceansVersion={oceansVersion ?? null}>
          <Outlet />
        </AppShell>
      ) : null}
    </RootDocument>
  )
}

function RootDocument({ children }: { children: ReactNode }) {
  return (
    <html lang="en" className="dark">
      <head>
        <HeadContent />
      </head>
      <body>
        <TooltipProvider>{children}</TooltipProvider>
        <Toaster
          position="top-right"
          theme="dark"
          toastOptions={{
            style: {
              background: 'var(--card)',
              border: '1px solid var(--border)',
              color: 'var(--foreground)',
            },
          }}
        />
        <Scripts />
      </body>
    </html>
  )
}
