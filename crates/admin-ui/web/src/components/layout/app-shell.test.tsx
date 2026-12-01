import type { ReactNode } from 'react'
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'

import { adminNavSections } from '@/components/layout/admin-nav'
import { AppShell } from '@/components/layout/app-shell'
import { TooltipProvider } from '@/components/ui/tooltip'
import { platformAdminSession, regularUserSession } from '@/test/auth-session'

let routerPath = '/admin/api-keys'
// The leaf of the rendered matches. It trails `routerPath` while a navigation is pending.
let presentedPath = '/api-keys'

vi.mock('@tanstack/react-router', async () => ({
  Link: ({ children, to }: { children: ReactNode; to: string }) => <a href={to}>{children}</a>,
  useMatches: ({ select }: { select: (matches: { pathname: string }[]) => unknown }) =>
    select([{ pathname: '/' }, { pathname: presentedPath }]),
  useRouterState: ({ select }: { select: (state: { location: { pathname: string } }) => string }) =>
    select({ location: { pathname: routerPath } }),
  useRouter: () => ({ getMatchedRoutes: () => [[], {}, undefined], loadRouteChunk: vi.fn() }),
}))

const logoutAdminSession = vi.fn()
const getAuthSession = vi.fn()
const replaceLocation = vi.fn()
const toastError = vi.fn()

vi.mock('@/server/admin-data.functions', () => ({
  logoutAdminSession: () => logoutAdminSession(),
  getAuthSession: () => getAuthSession(),
}))

const announceSignOut = vi.fn()

vi.mock('@/lib/session-broadcast', () => ({
  announceSignOut: () => announceSignOut(),
  onSignOutElsewhere: () => () => undefined,
}))

vi.mock('sonner', async (importOriginal) => ({
  ...(await importOriginal<typeof import('sonner')>()),
  toast: { error: (message: string) => toastError(message) },
}))

describe('AppShell', () => {
  const originalLocation = window.location

  beforeEach(() => {
    routerPath = '/admin/api-keys'
    presentedPath = '/api-keys'
    logoutAdminSession.mockReset()
    logoutAdminSession.mockResolvedValue({ data: { status: 'ok' } })
    getAuthSession.mockReset()
    toastError.mockReset()
    announceSignOut.mockReset()
    replaceLocation.mockReset()
    Object.defineProperty(window, 'location', {
      configurable: true,
      value: { href: originalLocation.href, replace: replaceLocation },
    })
  })

  afterEach(() => {
    cleanup()
  })

  it('renders all required menu sections and items', () => {
    render(
      <TooltipProvider>
        <AppShell oceansVersion="0.17.0" session={platformAdminSession()}>
          content
        </AppShell>
      </TooltipProvider>,
    )

    const labels = [
      'API Keys',
      'Models',
      'Control Plane',
      'Observability',
      'MCP Invocations',
      'Agent Extensions',
      'Agent Plugins',
      'Agent Skills',
      'MCP Servers',
      'Identity',
      'Admin User',
      'admin@example.com',
      'Oceans v0.17.0',
    ]

    for (const label of labels) {
      expect(screen.getAllByText(label).length).toBeGreaterThan(0)
    }

    expect(screen.queryByText('Server-first · same-origin')).not.toBeInTheDocument()
  })

  it('orders the agent extensions group', () => {
    const section = adminNavSections.find((item) => item.label === 'Agent Extensions')
    expect(section?.items.map((item) => item.label)).toEqual([
      'MCP Servers',
      'Agent Skills',
      'Agent Plugins',
    ])
  })

  it('renders an unversioned fallback when gateway version is unavailable', () => {
    render(
      <TooltipProvider>
        <AppShell oceansVersion={null} session={platformAdminSession()}>
          content
        </AppShell>
      </TooltipProvider>,
    )

    expect(screen.getByText('Oceans')).toBeVisible()
    expect(screen.queryByText(/^Oceans v/)).not.toBeInTheDocument()
  })

  it('groups agent extensions and omits connections from regular-user navigation', () => {
    routerPath = '/admin/profile'
    render(
      <TooltipProvider>
        <AppShell oceansVersion="0.17.0" session={regularUserSession()}>
          content
        </AppShell>
      </TooltipProvider>,
    )

    expect(screen.queryByText('Connections')).not.toBeInTheDocument()
    expect(screen.getByRole('link', { name: 'Agent Plugins' })).toHaveAttribute(
      'href',
      '/agent-plugins',
    )
    expect(screen.getByRole('link', { name: 'Agent Skills' })).toHaveAttribute('href', '/skills')
    expect(screen.getByRole('link', { name: 'Control Plane' })).toHaveAttribute('href', '/profile')
    expect(screen.getByText('Agent Extensions')).toBeVisible()
    expect(screen.getAllByText('Models').length).toBeGreaterThan(0)
    expect(screen.getAllByText('Identity').length).toBeGreaterThan(0)
  })

  it('remounts the page only once the next page is presented', () => {
    const shell = () => (
      <TooltipProvider>
        <AppShell oceansVersion="0.17.0" session={platformAdminSession()}>
          content
        </AppShell>
      </TooltipProvider>
    )
    const view = render(shell())
    const firstPage = screen.getByText('content')

    // The navigation has started, but the old page is still the one rendered.
    routerPath = '/admin/models'
    view.rerender(shell())
    expect(screen.getByText('content')).toBe(firstPage)
    expect(screen.getByRole('link', { current: 'page' })).toHaveTextContent('Models')

    presentedPath = '/models'
    view.rerender(shell())
    expect(screen.getByText('content')).not.toBe(firstPage)
  })

  it('signs out from the account menu', async () => {
    render(
      <TooltipProvider>
        <AppShell oceansVersion="0.17.0" session={platformAdminSession()}>
          content
        </AppShell>
      </TooltipProvider>,
    )

    fireEvent.pointerDown(screen.getByRole('button', { name: /Admin User/i }))
    expect(await screen.findByText('Change password')).toBeVisible()
    expect(screen.getByText('Platform Admin')).toBeVisible()

    fireEvent.click(screen.getByText('Sign out'))

    await waitFor(() => {
      expect(logoutAdminSession).toHaveBeenCalledTimes(1)
      expect(replaceLocation).toHaveBeenCalledWith('/admin/login')
    })
    expect(announceSignOut).toHaveBeenCalledOnce()
  })

  it('finishes signing out when the logout request fails after the session ended', async () => {
    logoutAdminSession.mockRejectedValue(new Error('Network error'))
    getAuthSession.mockResolvedValue({ data: null })
    render(
      <TooltipProvider>
        <AppShell oceansVersion="0.17.0" session={platformAdminSession()}>
          content
        </AppShell>
      </TooltipProvider>,
    )

    fireEvent.pointerDown(screen.getByRole('button', { name: /Admin User/i }))
    fireEvent.click(await screen.findByText('Sign out'))

    await waitFor(() => expect(replaceLocation).toHaveBeenCalledWith('/admin/login'))
    expect(toastError).not.toHaveBeenCalled()
    expect(announceSignOut).toHaveBeenCalledOnce()
  })

  it('stays signed in and shows the error when the session is still active', async () => {
    logoutAdminSession.mockRejectedValue(new Error('Network error'))
    getAuthSession.mockResolvedValue({ data: platformAdminSession() })
    render(
      <TooltipProvider>
        <AppShell oceansVersion="0.17.0" session={platformAdminSession()}>
          content
        </AppShell>
      </TooltipProvider>,
    )

    fireEvent.pointerDown(screen.getByRole('button', { name: /Admin User/i }))
    fireEvent.click(await screen.findByText('Sign out'))

    await waitFor(() => expect(toastError).toHaveBeenCalledWith('Network error'))
    expect(replaceLocation).not.toHaveBeenCalled()
    expect(announceSignOut).not.toHaveBeenCalled()
  })

  it('shows self-service credentials, models, and observability links to regular users', () => {
    render(
      <TooltipProvider>
        <AppShell oceansVersion="0.17.0" session={regularUserSession()}>
          content
        </AppShell>
      </TooltipProvider>,
    )

    expect(screen.getByText('Usage Costs')).toBeVisible()
    expect(screen.getByText('Request Logs')).toBeVisible()
    expect(screen.getByText('MCP Invocations')).toBeVisible()
    expect(screen.getByText('Agent Plugins')).toBeVisible()
    expect(screen.getAllByText('API Keys').length).toBeGreaterThan(0)
    expect(screen.getAllByText('Models').length).toBeGreaterThan(0)
    expect(screen.getByText('Teams')).toBeVisible()
    expect(screen.getByText('Users')).toBeVisible()
    expect(screen.getByText('Identity')).toBeVisible()
    expect(screen.getByText('Leaderboard')).toBeVisible()
    expect(screen.getByText('Agent Harnesses')).toBeVisible()
    expect(screen.getByText('Service Accounts')).toBeVisible()
  })

  it('hides pages that are absent from the resolved permission set', () => {
    render(
      <TooltipProvider>
        <AppShell oceansVersion="0.17.0" session={regularUserSession(['models'])}>
          content
        </AppShell>
      </TooltipProvider>,
    )

    expect(screen.getByText('Models')).toBeVisible()
    expect(screen.queryByText('API Keys')).not.toBeInTheDocument()
    expect(screen.queryByText('Identity')).not.toBeInTheDocument()
  })
})
