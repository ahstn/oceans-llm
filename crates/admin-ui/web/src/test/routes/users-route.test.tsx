import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'

import type { IdentityUsersPayload } from '@/types/api'
import { UsersPage } from '@/routes/identity/-users/page'
import { sanitizeOnboardingUpdateForm } from '@/routes/identity/-user-form'

// Hoisted with the mocks: the route module reads it as it loads.
const routeMock = vi.hoisted(() => ({
  useLoaderData: vi.fn(),
  useRouteContext: vi.fn(),
  useSearch: vi.fn(),
}))

const routerMock = {
  invalidate: vi.fn(async () => {}),
}

const createIdentityUserMock = vi.fn()
const resendInviteMock = vi.fn()
const resetOnboardingMock = vi.fn()
const updateIdentityUserMock = vi.fn()
const saveProviderCredentialMock = vi.fn()
const removeProviderCredentialMock = vi.fn()

vi.mock('@tanstack/react-router', () => ({
  getRouteApi: (id: string) => {
    if (id !== '/identity/users') throw new Error(`Unexpected route ${id}`)
    return routeMock
  },
  useRouter: () => routerMock,
}))

vi.mock('sonner', () => ({
  toast: {
    success: vi.fn(),
    error: vi.fn(),
  },
}))

vi.mock('@/server/admin-data.functions', () => ({
  deactivateIdentityUser: vi.fn(),
  createIdentityUser: (...args: unknown[]) => createIdentityUserMock(...args),
  getUsers: vi.fn(),
  getUserDirectory: vi.fn(),
  reactivateIdentityUser: vi.fn(),
  resetIdentityUserOnboarding: (...args: unknown[]) => resetOnboardingMock(...args),
  saveIdentityUserProviderCredential: (...args: unknown[]) => saveProviderCredentialMock(...args),
  removeIdentityUserProviderCredential: (...args: unknown[]) =>
    removeProviderCredentialMock(...args),
  resendIdentityUserPasswordInvite: (...args: unknown[]) => resendInviteMock(...args),
  updateIdentityUser: (...args: unknown[]) => updateIdentityUserMock(...args),
}))

const basePayload: IdentityUsersPayload = {
  users: [],
  teams: [],
  oidc_providers: [],
  oauth_providers: [],
  copilot_user_providers: [],
}

type UserPayload = IdentityUsersPayload['users'][number]

function invitedUser(overrides: Partial<UserPayload> = {}): UserPayload {
  return {
    id: 'user_1',
    name: 'Jane Operator',
    email: 'jane@example.com',
    auth_mode: 'password',
    global_role: 'user',
    team_id: null,
    team_name: null,
    team_role: null,
    request_logging_enabled: true,
    status: 'invited',
    tags: [],
    onboarding: null,
    ...overrides,
  }
}

function deferred<T>() {
  let resolve!: (value: T) => void
  const promise = new Promise<T>((resolvePromise) => {
    resolve = resolvePromise
  })
  return { promise, resolve }
}

describe('UsersPage', () => {
  beforeEach(() => {
    if (!Element.prototype.hasPointerCapture) {
      Element.prototype.hasPointerCapture = () => false
    }
    if (!Element.prototype.releasePointerCapture) {
      Element.prototype.releasePointerCapture = () => {}
    }
    routeMock.useLoaderData.mockReset()
    routeMock.useRouteContext.mockReset()
    routeMock.useRouteContext.mockReturnValue({
      session: {
        must_change_password: false,
        user: {
          id: 'admin_1',
          name: 'Admin User',
          email: 'admin@example.com',
          global_role: 'platform_admin',
        },
      },
    })
    routeMock.useSearch.mockReturnValue({ user_id: undefined, user_section: 'overview' })
    routerMock.invalidate.mockClear()
    createIdentityUserMock.mockReset()
    resendInviteMock.mockReset()
    resetOnboardingMock.mockReset()
    updateIdentityUserMock.mockReset()
    saveProviderCredentialMock.mockReset()
    removeProviderCredentialMock.mockReset()
  })

  afterEach(() => {
    cleanup()
  })

  it('shows the user directory without mutation controls to regular users', () => {
    routeMock.useRouteContext.mockReturnValue({
      session: {
        must_change_password: false,
        user: {
          id: 'user_1',
          name: 'Regular User',
          email: 'regular@example.com',
          global_role: 'user',
        },
      },
    })
    routeMock.useLoaderData.mockReturnValue({
      data: {
        users: [
          {
            id: 'user_1',
            name: 'Regular User',
            email: 'regular@example.com',
            global_role: 'user',
            status: 'active',
            team_id: 'team_1',
            team_name: 'Platform',
            team_role: 'member',
          },
          {
            id: 'user_2',
            name: 'Other User',
            email: 'other@example.com',
            global_role: 'user',
            status: 'active',
            team_id: 'team_2',
            team_name: 'Research',
            team_role: 'admin',
          },
        ],
      },
    })

    render(<UsersPage />)

    expect(screen.getByText('Regular User')).toBeInTheDocument()
    expect(screen.getByText('Other User')).toBeInTheDocument()
    expect(screen.getByText('other@example.com')).toBeInTheDocument()
    expect(screen.queryByRole('button', { name: 'Add user' })).not.toBeInTheDocument()
    expect(screen.queryByRole('button', { name: 'Manage' })).not.toBeInTheDocument()
    expect(screen.queryByText('Sign-in')).not.toBeInTheDocument()
    expect(screen.getByText(/Only administrators can make changes/)).toBeInTheDocument()
  })

  it('teaches the next step when no users exist', () => {
    routeMock.useLoaderData.mockReturnValue({ data: basePayload })

    render(<UsersPage />)

    expect(screen.getByText('No users provisioned yet')).toBeInTheDocument()

    fireEvent.click(screen.getByRole('button', { name: 'Create first user' }))

    expect(
      screen.getByText('Pre-provision the account and generate the onboarding URL to share.'),
    ).toBeInTheDocument()
  })

  it('renders the generated URL inside an input group after provisioning', async () => {
    routeMock.useLoaderData.mockReturnValue({ data: basePayload })
    createIdentityUserMock.mockResolvedValue({
      data: {
        kind: 'password_invite',
        invite_url: 'http://example.test/invite/user-1',
        expires_at: '2026-03-14T12:00:00Z',
        user: {
          id: 'user_1',
          name: 'Jane Operator',
          email: 'jane@example.com',
          auth_mode: 'password',
          global_role: 'user',
          team_id: null,
          team_name: null,
          team_role: null,
          request_logging_enabled: true,
          status: 'invited',
          tags: [],
          onboarding: null,
        },
      },
    })

    render(<UsersPage />)

    fireEvent.click(screen.getByRole('button', { name: 'Add user' }))
    fireEvent.change(screen.getByLabelText('Name'), { target: { value: 'Jane Operator' } })
    fireEvent.change(screen.getByLabelText('Email'), { target: { value: 'jane@example.com' } })
    fireEvent.submit(screen.getByRole('button', { name: 'Create user' }).closest('form')!)

    await waitFor(() => expect(createIdentityUserMock).toHaveBeenCalledTimes(1))

    await waitFor(() =>
      expect(screen.getByLabelText('Generated URL')).toHaveValue(
        'http://example.test/invite/user-1',
      ),
    )

    const group = screen.getByLabelText('Generated URL').closest('[role="group"]')

    expect(group).not.toBeNull()
    expect(screen.getByRole('button', { name: 'Copy' })).toBeInTheDocument()
  })

  it('clears a created user from the form when the dialog is dismissed', async () => {
    routeMock.useLoaderData.mockReturnValue({ data: basePayload })
    createIdentityUserMock.mockResolvedValue({
      data: {
        kind: 'password_invite',
        invite_url: 'http://example.test/invite/user-1',
        expires_at: '2026-03-14T12:00:00Z',
        user: { ...basePayload.users[0], id: 'user_new', email: 'jane@example.com' },
      },
    })

    render(<UsersPage />)
    fireEvent.click(screen.getByRole('button', { name: 'Add user' }))
    fireEvent.change(screen.getByLabelText('Name'), { target: { value: 'Jane Operator' } })
    fireEvent.change(screen.getByLabelText('Email'), { target: { value: 'jane@example.com' } })
    fireEvent.submit(screen.getByRole('button', { name: 'Create user' }).closest('form')!)
    await screen.findByLabelText('Generated URL')

    fireEvent.keyDown(screen.getByRole('dialog'), { key: 'Escape' })
    await waitFor(() => expect(screen.queryByRole('dialog')).not.toBeInTheDocument())
    fireEvent.click(screen.getByRole('button', { name: 'Add user' }))

    expect(screen.getByLabelText('Name')).toHaveValue('')
    expect(screen.getByLabelText('Email')).toHaveValue('')
  })

  it('locks owner membership controls and invited-only auth mode edits', () => {
    routeMock.useLoaderData.mockReturnValue({
      data: {
        users: [
          {
            id: 'user_1',
            name: 'Jane Admin',
            email: 'jane@example.com',
            auth_mode: 'password',
            global_role: 'platform_admin',
            team_id: 'team_1',
            team_name: 'Core Platform',
            team_role: 'owner',
            status: 'active',
            request_logging_enabled: true,
            tags: [],
            onboarding: null,
          },
        ],
        teams: [{ id: 'team_1', name: 'Core Platform' }],
        oidc_providers: [],
        oauth_providers: [],
        copilot_user_providers: [],
      } satisfies IdentityUsersPayload,
    })

    routeMock.useSearch.mockReturnValue({ user_id: 'user_1', user_section: 'configuration' })

    const { rerender } = render(<UsersPage />)

    expect(screen.getAllByLabelText('User avatar for Jane Admin').length).toBeGreaterThan(0)
    expect(screen.getByText('Owner membership is locked')).toBeInTheDocument()

    routeMock.useSearch.mockReturnValue({ user_id: 'user_1', user_section: 'auth' })
    rerender(<UsersPage />)

    expect(screen.getByText('Auth mode is locked after activation')).toBeInTheDocument()
    expect(screen.getByRole('button', { name: 'Reset onboarding' })).toBeDisabled()
    const authMethodControls = screen.getAllByLabelText('Auth method')
    expect(authMethodControls[authMethodControls.length - 1]).toBeDisabled()
  })

  it('keeps a reset onboarding URL visible after the user list refreshes', async () => {
    const user = invitedUser()
    routeMock.useLoaderData.mockReturnValue({
      data: {
        ...basePayload,
        users: [user],
      },
    })
    routeMock.useSearch.mockReturnValue({ user_id: 'user_1', user_section: 'auth' })
    resetOnboardingMock.mockResolvedValue({
      data: {
        kind: 'password_invite',
        invite_url: 'http://example.test/invite/reset-user-1',
        expires_at: '2026-03-14T12:00:00Z',
        user,
      },
    })

    const { rerender } = render(<UsersPage />)

    fireEvent.click(screen.getByRole('button', { name: 'Reset onboarding' }))

    await waitFor(() =>
      expect(screen.getByLabelText('Generated URL')).toHaveValue(
        'http://example.test/invite/reset-user-1',
      ),
    )

    routeMock.useLoaderData.mockReturnValue({
      data: {
        ...basePayload,
        users: [{ ...user }],
      },
    })
    rerender(<UsersPage />)

    expect(screen.getByLabelText('Generated URL')).toHaveValue(
      'http://example.test/invite/reset-user-1',
    )
  })

  it('drops a reset onboarding URL when another user is selected', async () => {
    const firstUser = invitedUser()
    const secondUser = invitedUser({
      id: 'user_2',
      name: 'Second User',
      email: 'second@example.com',
    })
    routeMock.useLoaderData.mockReturnValue({
      data: {
        ...basePayload,
        users: [firstUser, secondUser],
      },
    })
    routeMock.useSearch.mockReturnValue({ user_id: firstUser.id, user_section: 'auth' })
    resetOnboardingMock.mockResolvedValue({
      data: {
        kind: 'password_invite',
        invite_url: 'http://example.test/invite/reset-user-1',
        expires_at: '2026-03-14T12:00:00Z',
        user: firstUser,
      },
    })

    const { UsersPage } = await import('@/routes/identity/-users/page')

    const { rerender } = render(<UsersPage />)

    fireEvent.click(screen.getByRole('button', { name: 'Reset onboarding' }))
    await waitFor(() =>
      expect(screen.getByLabelText('Generated URL')).toHaveValue(
        'http://example.test/invite/reset-user-1',
      ),
    )

    routeMock.useSearch.mockReturnValue({ user_id: secondUser.id, user_section: 'auth' })
    rerender(<UsersPage />)
    expect(screen.queryByLabelText('Generated URL')).not.toBeInTheDocument()

    routeMock.useSearch.mockReturnValue({ user_id: firstUser.id, user_section: 'auth' })
    rerender(<UsersPage />)
    expect(screen.queryByLabelText('Generated URL')).not.toBeInTheDocument()
  })

  it('clears a stale reset onboarding URL before retrying', async () => {
    const user = invitedUser()
    routeMock.useLoaderData.mockReturnValue({
      data: {
        ...basePayload,
        users: [user],
      },
    })
    routeMock.useSearch.mockReturnValue({ user_id: 'user_1', user_section: 'auth' })
    resetOnboardingMock
      .mockResolvedValueOnce({
        data: {
          kind: 'password_invite',
          invite_url: 'http://example.test/invite/reset-user-1',
          expires_at: '2026-03-14T12:00:00Z',
          user,
        },
      })
      .mockRejectedValueOnce(new Error('reset failed'))

    render(<UsersPage />)

    fireEvent.click(screen.getByRole('button', { name: 'Reset onboarding' }))
    await waitFor(() =>
      expect(screen.getByLabelText('Generated URL')).toHaveValue(
        'http://example.test/invite/reset-user-1',
      ),
    )

    await waitFor(() => expect(routerMock.invalidate).toHaveBeenCalledTimes(1))
    await waitFor(() =>
      expect(screen.getByRole('button', { name: 'Reset onboarding' })).toBeEnabled(),
    )
    fireEvent.click(screen.getByRole('button', { name: 'Reset onboarding' }))

    await waitFor(() => expect(resetOnboardingMock).toHaveBeenCalledTimes(2))
    await waitFor(() => expect(screen.queryByLabelText('Generated URL')).not.toBeInTheDocument())
  })

  it('blocks reset onboarding while an invited SSO user has no provider chosen', () => {
    // An OAuth invite with no provider on record; two providers, so none is preselected.
    const user = invitedUser({ auth_mode: 'oauth', onboarding: null })
    routeMock.useLoaderData.mockReturnValue({
      data: {
        ...basePayload,
        users: [user],
        oauth_providers: [
          { key: 'github', label: 'GitHub' },
          { key: 'gitlab', label: 'GitLab' },
        ],
      },
    })
    routeMock.useSearch.mockReturnValue({ user_id: 'user_1', user_section: 'auth' })

    render(<UsersPage />)

    // The reset would first save the auth change, which has no provider to save.
    expect(screen.getByRole('button', { name: 'Reset onboarding' })).toBeDisabled()
    expect(screen.getByRole('button', { name: 'Save changes' })).toBeDisabled()
  })

  it('renders an OAuth reset onboarding URL', async () => {
    const user = invitedUser({
      auth_mode: 'oauth',
      onboarding: {
        kind: 'oauth_sign_in',
        provider_key: 'github',
        provider_label: 'GitHub',
        sign_in_url: 'http://example.test/api/v1/auth/oauth/start?provider=github',
      },
    })
    routeMock.useLoaderData.mockReturnValue({
      data: {
        ...basePayload,
        users: [user],
        oauth_providers: [{ key: 'github', label: 'GitHub' }],
      },
    })
    routeMock.useSearch.mockReturnValue({ user_id: 'user_1', user_section: 'auth' })
    resetOnboardingMock.mockResolvedValue({
      data: {
        kind: 'oauth_sign_in',
        provider_label: 'github',
        sign_in_url: 'http://example.test/api/v1/auth/oauth/start?provider=github',
      },
    })

    render(<UsersPage />)

    fireEvent.click(screen.getByRole('button', { name: 'Reset onboarding' }))

    await waitFor(() =>
      expect(screen.getByLabelText('Generated URL')).toHaveValue(
        'http://example.test/api/v1/auth/oauth/start?provider=github',
      ),
    )
    expect(updateIdentityUserMock).not.toHaveBeenCalled()
    expect(
      screen.getByText('Share this URL with the user so they can finish SSO onboarding.'),
    ).toBeInTheDocument()
  })

  it('submits a Copilot token through its own form without updating the user', async () => {
    const user = invitedUser({ status: 'active' })
    routeMock.useLoaderData.mockReturnValue({
      data: {
        ...basePayload,
        users: [user],
        copilot_user_providers: [
          {
            provider_key: 'github-copilot-user',
            credentials: [
              {
                user_id: user.id,
                configured: false,
                updated_at: null,
                last_used_at: null,
              },
            ],
          },
        ],
      },
    })
    routeMock.useSearch.mockReturnValue({
      user_id: user.id,
      user_section: 'provider-configuration',
    })
    saveProviderCredentialMock.mockResolvedValue({ data: { configured: true } })

    render(<UsersPage />)

    expect(screen.getAllByText('Provider Configuration').length).toBeGreaterThan(0)
    expect(screen.getByText(/no extra GitHub OAuth scope/i)).toBeInTheDocument()
    expect(screen.getByText('gh auth refresh --hostname github.com')).toBeInTheDocument()

    fireEvent.change(screen.getByLabelText('GitHub token'), {
      target: { value: 'gho_secret-user-token' },
    })
    fireEvent.submit(screen.getByLabelText('GitHub token').closest('form')!)

    await waitFor(() =>
      expect(saveProviderCredentialMock).toHaveBeenCalledWith({
        data: {
          userId: user.id,
          providerKey: 'github-copilot-user',
          token: 'gho_secret-user-token',
        },
      }),
    )
    await waitFor(() => expect(screen.getByLabelText('GitHub token')).toHaveValue(''))
    expect(screen.queryByDisplayValue('gho_secret-user-token')).not.toBeInTheDocument()
    expect(updateIdentityUserMock).not.toHaveBeenCalled()
  })

  it('removes the selected user provider credential', async () => {
    const user = invitedUser({ status: 'active' })
    routeMock.useLoaderData.mockReturnValue({
      data: {
        ...basePayload,
        users: [user],
        copilot_user_providers: [
          {
            provider_key: 'github-copilot-user',
            credentials: [
              {
                user_id: user.id,
                configured: true,
                updated_at: '2026-08-29T09:00:00Z',
                last_used_at: null,
              },
            ],
          },
        ],
      },
    })
    routeMock.useSearch.mockReturnValue({
      user_id: user.id,
      user_section: 'provider-configuration',
    })
    removeProviderCredentialMock.mockResolvedValue({ data: { status: 'deleted' } })

    render(<UsersPage />)

    fireEvent.click(screen.getByRole('button', { name: 'Remove token' }))

    await waitFor(() =>
      expect(removeProviderCredentialMock).toHaveBeenCalledWith({
        data: {
          userId: user.id,
          providerKey: 'github-copilot-user',
        },
      }),
    )
    expect(screen.getByLabelText('GitHub token')).toHaveValue('')
  })

  it('does not clear another user draft when a save completes', async () => {
    const firstUser = invitedUser({ status: 'active' })
    const secondUser = invitedUser({
      id: 'user_2',
      name: 'Second User',
      email: 'second@example.com',
      status: 'active',
    })
    routeMock.useLoaderData.mockReturnValue({
      data: {
        ...basePayload,
        users: [firstUser, secondUser],
        copilot_user_providers: [
          {
            provider_key: 'github-copilot-user',
            credentials: [firstUser, secondUser].map((user) => ({
              user_id: user.id,
              configured: false,
              updated_at: null,
              last_used_at: null,
            })),
          },
        ],
      },
    })
    routeMock.useSearch.mockReturnValue({
      user_id: firstUser.id,
      user_section: 'provider-configuration',
    })
    const saveRequest = deferred<{ data: { configured: boolean } }>()
    saveProviderCredentialMock.mockReturnValue(saveRequest.promise)

    const { rerender } = render(<UsersPage />)

    fireEvent.change(screen.getByLabelText('GitHub token'), {
      target: { value: 'first-user-token' },
    })
    fireEvent.submit(screen.getByLabelText('GitHub token').closest('form')!)
    await waitFor(() => expect(saveProviderCredentialMock).toHaveBeenCalled())

    routeMock.useSearch.mockReturnValue({
      user_id: secondUser.id,
      user_section: 'provider-configuration',
    })
    rerender(<UsersPage />)
    fireEvent.change(screen.getByLabelText('GitHub token'), {
      target: { value: 'second-user-draft' },
    })

    saveRequest.resolve({ data: { configured: true } })
    await waitFor(() =>
      expect(screen.getByLabelText('GitHub token')).toHaveValue('second-user-draft'),
    )
  })

  it('does not clear another user draft when a removal completes', async () => {
    const firstUser = invitedUser({ status: 'active' })
    const secondUser = invitedUser({
      id: 'user_2',
      name: 'Second User',
      email: 'second@example.com',
      status: 'active',
    })
    routeMock.useLoaderData.mockReturnValue({
      data: {
        ...basePayload,
        users: [firstUser, secondUser],
        copilot_user_providers: [
          {
            provider_key: 'github-copilot-user',
            credentials: [firstUser, secondUser].map((user) => ({
              user_id: user.id,
              configured: true,
              updated_at: '2026-08-29T09:00:00Z',
              last_used_at: null,
            })),
          },
        ],
      },
    })
    routeMock.useSearch.mockReturnValue({
      user_id: firstUser.id,
      user_section: 'provider-configuration',
    })
    const removeRequest = deferred<{ data: { status: string } }>()
    removeProviderCredentialMock.mockReturnValue(removeRequest.promise)

    const { rerender } = render(<UsersPage />)

    fireEvent.click(screen.getByRole('button', { name: 'Remove token' }))
    await waitFor(() => expect(removeProviderCredentialMock).toHaveBeenCalled())

    routeMock.useSearch.mockReturnValue({
      user_id: secondUser.id,
      user_section: 'provider-configuration',
    })
    rerender(<UsersPage />)
    fireEvent.change(screen.getByLabelText('GitHub token'), {
      target: { value: 'second-user-draft' },
    })

    removeRequest.resolve({ data: { status: 'deleted' } })
    await waitFor(() =>
      expect(screen.getByLabelText('GitHub token')).toHaveValue('second-user-draft'),
    )
  })

  it('does not clear a newer draft when a save completes', async () => {
    const user = invitedUser({ status: 'active' })
    routeMock.useLoaderData.mockReturnValue({
      data: {
        ...basePayload,
        users: [user],
        copilot_user_providers: [
          {
            provider_key: 'github-copilot-user',
            credentials: [
              {
                user_id: user.id,
                configured: false,
                updated_at: null,
                last_used_at: null,
              },
            ],
          },
        ],
      },
    })
    routeMock.useSearch.mockReturnValue({
      user_id: user.id,
      user_section: 'provider-configuration',
    })
    const saveRequest = deferred<{ data: { configured: boolean } }>()
    saveProviderCredentialMock.mockReturnValue(saveRequest.promise)

    render(<UsersPage />)

    fireEvent.change(screen.getByLabelText('GitHub token'), {
      target: { value: 'submitted-token' },
    })
    fireEvent.submit(screen.getByLabelText('GitHub token').closest('form')!)
    await waitFor(() => expect(saveProviderCredentialMock).toHaveBeenCalled())
    fireEvent.change(screen.getByLabelText('GitHub token'), {
      target: { value: 'newer-draft' },
    })

    saveRequest.resolve({ data: { configured: true } })
    await waitFor(() => expect(screen.getByLabelText('GitHub token')).toHaveValue('newer-draft'))
  })

  it('does not clear a newer draft when a removal completes', async () => {
    const user = invitedUser({ status: 'active' })
    routeMock.useLoaderData.mockReturnValue({
      data: {
        ...basePayload,
        users: [user],
        copilot_user_providers: [
          {
            provider_key: 'github-copilot-user',
            credentials: [
              {
                user_id: user.id,
                configured: true,
                updated_at: '2026-08-29T09:00:00Z',
                last_used_at: null,
              },
            ],
          },
        ],
      },
    })
    routeMock.useSearch.mockReturnValue({
      user_id: user.id,
      user_section: 'provider-configuration',
    })
    const removeRequest = deferred<{ data: { status: string } }>()
    removeProviderCredentialMock.mockReturnValue(removeRequest.promise)

    render(<UsersPage />)

    fireEvent.change(screen.getByLabelText('GitHub token'), {
      target: { value: 'draft-before-removal' },
    })
    fireEvent.click(screen.getByRole('button', { name: 'Remove token' }))
    await waitFor(() => expect(removeProviderCredentialMock).toHaveBeenCalled())
    fireEvent.change(screen.getByLabelText('GitHub token'), {
      target: { value: 'newer-draft' },
    })

    removeRequest.resolve({ data: { status: 'deleted' } })
    await waitFor(() => expect(screen.getByLabelText('GitHub token')).toHaveValue('newer-draft'))
  })

  it('sanitizes onboarding updates to auth fields and persisted role/team membership', () => {
    const input = sanitizeOnboardingUpdateForm(
      {
        auth_mode: 'oauth',
        global_role: 'platform_admin',
        team_id: 'team_1',
        team_role: 'admin',
        tags: [{ key: 'department', value: 'engineering' }],
        oidc_provider_key: 'oidc',
        oauth_provider_key: 'github',
      },
      invitedUser({ global_role: 'user', team_id: 'team_existing', team_role: 'admin' }),
      [{ id: 'oidc_1', key: 'oidc', label: 'OIDC' }],
      [{ id: 'github_1', key: 'github', label: 'GitHub' }],
    )

    expect(input).toEqual({
      global_role: 'user',
      team_id: 'team_existing',
      team_role: 'admin',
      auth_mode: 'oauth',
      oidc_provider_key: null,
      oauth_provider_key: 'github',
    })
  })
})
