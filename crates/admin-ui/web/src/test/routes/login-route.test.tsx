import { fireEvent, render, screen } from '@testing-library/react'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { ssoErrorMessage } from '@/routes/-login-messages'
import { LoginPage } from '@/routes/-login-page'

// Hoisted with the mocks: the route module reads it as it loads.
const routeMock = vi.hoisted(() => ({
  useSearch: vi.fn(),
  useLoaderData: vi.fn(),
}))

vi.mock('@tanstack/react-router', () => ({
  getRouteApi: (id: string) => {
    if (id !== '/login') throw new Error(`Unexpected route ${id}`)
    return routeMock
  },
}))

vi.mock('sonner', () => ({
  toast: {
    success: vi.fn(),
    error: vi.fn(),
  },
}))

vi.mock('@/server/admin-data.functions', () => ({
  getOidcLoginOptions: vi.fn(),
  loginAdminWithPassword: vi.fn(),
}))

beforeEach(() => {
  routeMock.useSearch.mockReturnValue({})
  routeMock.useLoaderData.mockReturnValue({
    oidcProviders: {
      data: { providers: [{ key: 'google', label: 'Google' }] },
      meta: { generated_at: '2026-08-04T00:00:00.000Z' },
    },
    oauthProviders: {
      data: { providers: [{ key: 'github', label: 'GitHub' }] },
      meta: { generated_at: '2026-08-04T00:00:00.000Z' },
    },
    startOrigin: 'https://gateway.example',
  })
})

describe('login SSO errors', () => {
  it('explains GitHub unverified primary email failures', () => {
    expect(ssoErrorMessage('github_unverified_email')).toContain(
      'https://github.com/settings/emails',
    )
  })

  it('provides a safe fallback for unknown provider errors', () => {
    expect(ssoErrorMessage('unexpected_provider_error')).toBe(
      'SSO sign-in did not complete. Start sign-in again.',
    )
  })
})

describe('LoginPage', () => {
  it('uses user-facing sign-in copy and provider actions', () => {
    const { container } = render(<LoginPage />)

    expect(screen.getByRole('heading', { name: 'Sign in' })).toBeInTheDocument()
    expect(
      screen.getByText('Use your Oceans credentials or a supported SSO provider.'),
    ).toBeInTheDocument()
    expect(screen.queryByText('Admin access')).not.toBeInTheDocument()
    const passwordInput = screen.getByLabelText('Password')
    expect(passwordInput).toHaveAttribute('type', 'password')

    fireEvent.click(screen.getByRole('button', { name: 'Show password' }))

    expect(passwordInput).toHaveAttribute('type', 'text')
    expect(screen.getByRole('button', { name: 'Hide password' })).toBeInTheDocument()
    const heroSource = container.querySelector('picture source')
    const heroImage = container.querySelector('picture img')
    expect(heroSource).toHaveAttribute('media', '(min-width: 64rem)')
    expect(heroSource).toHaveAttribute('srcset')
    expect(heroImage).not.toHaveAttribute('src')
    expect(screen.getByRole('link', { name: 'Google' })).toHaveAttribute(
      'href',
      'https://gateway.example/api/v1/auth/oidc/start?provider_key=google&redirect_to=%2Fadmin',
    )
    expect(screen.getByRole('link', { name: 'GitHub' })).toHaveAttribute(
      'href',
      'https://gateway.example/api/v1/auth/oauth/start?provider_key=github&redirect_to=%2Fadmin',
    )
  })

  it('shows callback errors in an alert', () => {
    routeMock.useSearch.mockReturnValue({ sso_error: 'provider_failure' })

    render(<LoginPage />)

    expect(screen.getByRole('alert')).toHaveTextContent('SSO sign in failed')
    expect(screen.getByRole('alert')).toHaveTextContent(
      'The identity provider did not complete sign-in.',
    )
  })
})
