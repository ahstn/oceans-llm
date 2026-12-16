import type { ReactNode } from 'react'
import { cleanup, fireEvent, render, screen, within } from '@testing-library/react'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'

import type { AuthSessionView } from '@/types/api'
import { ProfileOverviewPage } from '@/routes/profile/-page'
import { apiKey, profileView } from '@/test/profile-fixtures'

// Hoisted with the mocks: the route module reads it as it loads.
const routeMock = vi.hoisted(() => ({
  useLoaderData: vi.fn(),
  useRouteContext: vi.fn(),
}))

class ResizeObserverMock {
  observe() {}
  unobserve() {}
  disconnect() {}
}

vi.mock('@tanstack/react-router', () => ({
  getRouteApi: (id: string) => {
    if (id !== '/profile/') throw new Error(`Unexpected route ${id}`)
    return routeMock
  },
  Link: ({
    to,
    search,
    children,
    ...props
  }: {
    to: string
    search?: Record<string, unknown>
    children: ReactNode
  }) => {
    const query = new URLSearchParams(
      Object.entries(search ?? {}).map(([key, value]) => [key, String(value)]),
    ).toString()
    return (
      <a href={query ? `${to}?${query}` : to} {...props}>
        {children}
      </a>
    )
  },
}))

vi.mock('@/server/admin-data.functions', () => ({
  getMyProfile: vi.fn(),
}))

function session(overrides: Partial<AuthSessionView['permissions']> = {}): AuthSessionView {
  return {
    must_change_password: false,
    capabilities: {
      agent_analysis: false,
      calibrated_score_visible: false,
      passive_analysis_enabled: false,
      platform_admin: false,
      shadow_diagnostics_visible: false,
      team_admin_analytics_enabled: false,
    },
    permissions: {
      group: 'users',
      pages: ['api_keys'],
      actions: ['create_api_key', 'update_api_key'],
      default_page: 'api_keys',
      ...overrides,
    },
    user: { id: 'user_1', name: 'Jane User', email: 'jane@example.com', global_role: 'user' },
  } as AuthSessionView
}

const FIVE_KEYS = ['a', 'b', 'c', 'd', 'e'].map((id) => apiKey(id))

// Unmount after each test so no React work is still scheduled when the environment tears down.
function resetPage() {
  cleanup()
  vi.unstubAllGlobals()
}

function setUpPage() {
  vi.stubGlobal('ResizeObserver', ResizeObserverMock)
  routeMock.useLoaderData.mockReturnValue({ profile: profileView({ api_keys: FIVE_KEYS }) })
  routeMock.useRouteContext.mockReturnValue({ session: session() })
}

describe('profile page', () => {
  afterEach(resetPage)
  beforeEach(setUpPage)

  it('shows budget used against the limit and the headline figures', () => {
    const Page = ProfileOverviewPage
    render(<Page />)

    const meter = screen.getByTestId('budget-meter')
    expect(meter).toHaveTextContent('$25.00')
    expect(meter).toHaveTextContent('of $100.00')
    expect(meter).toHaveTextContent('$75.00 remaining')
    const headlines = screen.getByTestId('profile-headlines')
    expect(headlines).toHaveTextContent('reasoning')
    expect(headlines).toHaveTextContent('Claude Code')
    expect(headlines).toHaveTextContent('Cache hit rate')
    expect(screen.getByTestId('profile-headlines-period')).toHaveTextContent('Last 30 days')
  })

  it('pads the heatmap before the history window so days keep their weekday rows', () => {
    const Page = ProfileOverviewPage
    render(<Page />)

    // History starts on Friday 2025-09-26, so Sunday to Thursday of the first column are padding.
    const slots = [...screen.getByTestId('usage-heatmap').children]
    expect(slots.slice(0, 5).every((slot) => slot.hasAttribute('data-pad'))).toBe(true)
    expect(slots[5]).toHaveAttribute('data-day', '2025-09-26')
  })

  it('shows requests, tokens and cost for a hovered heatmap day', () => {
    const Page = ProfileOverviewPage
    render(<Page />)

    const heatmap = screen.getByTestId('usage-heatmap')
    const day = within(heatmap).getByRole('img', { name: /Fri, Sep 25, 2026/ })
    expect(day).toHaveAttribute('data-level', '4')
    fireEvent.pointerOver(day)

    const tooltip = screen.getByTestId('heatmap-tooltip')
    expect(tooltip).toHaveTextContent('Fri, Sep 25, 2026')
    expect(tooltip).toHaveTextContent('Requests10')
    expect(tooltip).toHaveTextContent('Total tokens9,000')
    expect(tooltip).toHaveTextContent('Cost$2.50')

    fireEvent.pointerLeave(heatmap)
    expect(screen.queryByTestId('heatmap-tooltip')).toBeNull()
  })

  it('explains a missing budget instead of showing an empty meter', () => {
    routeMock.useLoaderData.mockReturnValue({
      profile: profileView({ budget: null, api_keys: FIVE_KEYS }),
    })
    const Page = ProfileOverviewPage
    render(<Page />)

    expect(screen.queryByTestId('budget-meter')).toBeNull()
    expect(screen.getByTestId('no-budget')).toBeInTheDocument()
  })
})

describe('profile page API keys', () => {
  afterEach(resetPage)
  beforeEach(setUpPage)

  it('links to the API keys page from the page header', () => {
    const Page = ProfileOverviewPage
    render(<Page />)

    const header = screen.getByRole('heading', { name: 'Welcome back, Jane' }).closest('header')
    expect(header).not.toBeNull()
    expect(within(header!).getByRole('link', { name: 'Manage keys' })).toHaveAttribute(
      'href',
      '/api-keys',
    )
  })

  it('links each key to its manage dialog when the viewer can manage keys', () => {
    const Page = ProfileOverviewPage
    render(<Page />)

    expect(screen.getByRole('link', { name: 'Key a' })).toHaveAttribute(
      'href',
      '/api-keys?api_key_id=a',
    )
  })

  it('omits per-key links when the viewer can only create keys', () => {
    routeMock.useRouteContext.mockReturnValue({
      session: session({ actions: ['create_api_key'] }),
    })
    const Page = ProfileOverviewPage
    render(<Page />)

    expect(screen.queryByRole('link', { name: 'Key a' })).toBeNull()
    expect(screen.getByText('Key a')).toBeInTheDocument()
    for (const link of screen.getAllByRole('link', { name: 'Manage keys' })) {
      expect(link).toHaveAttribute('href', '/api-keys')
    }
  })

  it('offers only a view link to viewers without key actions', () => {
    routeMock.useRouteContext.mockReturnValue({ session: session({ actions: [] }) })
    const Page = ProfileOverviewPage
    render(<Page />)

    expect(screen.queryByRole('link', { name: 'Key a' })).toBeNull()
    expect(screen.queryByRole('link', { name: 'Manage keys' })).toBeNull()
    for (const link of screen.getAllByRole('link', { name: 'View keys' })) {
      expect(link).toHaveAttribute('href', '/api-keys')
    }
  })

  it('limits the key table to three rows until expanded', () => {
    const Page = ProfileOverviewPage
    render(<Page />)

    expect(screen.getByText('Key a')).toBeInTheDocument()
    expect(screen.queryByText('Key d')).toBeNull()

    const toggle = screen.getByRole('button', { name: 'Show 2 more' })
    expect(toggle).toHaveAttribute('aria-expanded', 'false')
    fireEvent.click(toggle)

    expect(screen.getByText('Key e')).toBeInTheDocument()
    expect(screen.getByRole('button', { name: 'Show fewer' })).toHaveAttribute(
      'aria-expanded',
      'true',
    )
  })

  it('links the empty state to the create key dialog', () => {
    routeMock.useLoaderData.mockReturnValue({ profile: profileView() })
    const Page = ProfileOverviewPage
    render(<Page />)

    expect(screen.getByText('No personal API keys yet')).toBeInTheDocument()
    expect(screen.getByRole('link', { name: 'Create your first key' })).toHaveAttribute(
      'href',
      '/api-keys?create=true',
    )
  })

  it('hides the create link from users who cannot create keys', () => {
    routeMock.useLoaderData.mockReturnValue({ profile: profileView() })
    routeMock.useRouteContext.mockReturnValue({ session: session({ actions: [] }) })
    const Page = ProfileOverviewPage
    render(<Page />)

    expect(screen.queryByRole('link', { name: 'Create your first key' })).toBeNull()
    expect(screen.getByText(/Ask a platform admin/)).toBeInTheDocument()
  })
})
