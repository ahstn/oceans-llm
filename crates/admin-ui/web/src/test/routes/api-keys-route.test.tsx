import { cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react'
import { beforeEach, describe, expect, it, vi } from 'vitest'

import type { ApiKeysPayload } from '@/types/api'
import { ApiKeysPage } from '@/routes/api-keys/-page'

// Hoisted with the mocks: the route module reads it as it loads.
const routeMock = vi.hoisted(() => ({
  useLoaderData: vi.fn(),
  useRouteContext: vi.fn(),
  useSearch: vi.fn(),
}))

class ResizeObserverMock {
  observe() {}
  unobserve() {}
  disconnect() {}
}

const routerMock = {
  invalidate: vi.fn(async () => {}),
}

const createGatewayApiKeyMock = vi.fn()
const revealGatewayApiKeySecretMock = vi.fn()
const revokeGatewayApiKeyMock = vi.fn()
const updateGatewayApiKeyMock = vi.fn()
const updateGatewayApiKeyScopesMock = vi.fn()
const writeClipboardTextMock = vi.fn(async () => {})

vi.mock('@tanstack/react-router', () => ({
  getRouteApi: (id: string) => {
    if (id !== '/api-keys') throw new Error(`Unexpected route ${id}`)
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
  createGatewayApiKey: (...args: unknown[]) => createGatewayApiKeyMock(...args),
  getApiKeys: vi.fn(),
  revealGatewayApiKeySecret: (...args: unknown[]) => revealGatewayApiKeySecretMock(...args),
  revokeGatewayApiKey: (...args: unknown[]) => revokeGatewayApiKeyMock(...args),
  updateGatewayApiKey: (...args: unknown[]) => updateGatewayApiKeyMock(...args),
  updateGatewayApiKeyScopes: (...args: unknown[]) => updateGatewayApiKeyScopesMock(...args),
}))

const basePayload: ApiKeysPayload = {
  items: [
    {
      id: 'api_key_1',
      name: 'Production Gateway',
      prefix: 'gwk_prod_live_123456789',
      status: 'active',
      owner_kind: 'user',
      owner_id: 'user_1',
      owner_name: 'Jane Admin',
      owner_email: 'jane@example.com',
      owner_team_key: null,
      owner_service_account_key: null,
      owner_service_account_team_id: null,
      owner_service_account_team_key: null,
      model_grant_mode: 'explicit',
      model_keys: ['fast'],
      created_at: '2026-03-14T12:00:00Z',
      last_used_at: '2026-03-18T09:15:00Z',
      revoked_at: null,
    },
  ],
  users: [
    {
      id: 'user_1',
      name: 'Jane Admin',
      email: 'jane@example.com',
    },
  ],
  service_accounts: [
    {
      id: 'service_account_1',
      name: 'Deploy Bot',
      key: 'deploy-bot',
      team_id: 'team_1',
      team_key: 'core-platform',
      team_name: 'Core Platform',
    },
  ],
  models: [
    {
      id: 'model_1',
      key: 'fast',
      description: 'Fast tier',
      tags: ['fast'],
    },
    {
      id: 'model_2',
      key: 'reasoning',
      description: 'Reasoning tier',
      tags: ['reasoning'],
    },
  ],
  available_scopes: ['inference', 'mcp:aggregate', 'mcp:proxy', 'attribution:write'],
  mcp_servers: [
    { key: 'notes', display_name: 'Notes' },
    { key: 'wiki', display_name: 'Wiki' },
  ],
}

describe('ApiKeysPage', () => {
  beforeEach(() => {
    cleanup()
    vi.stubGlobal('ResizeObserver', ResizeObserverMock)
    routeMock.useLoaderData.mockReset()
    routeMock.useLoaderData.mockReturnValue({ data: basePayload })
    routeMock.useRouteContext.mockReset()
    routeMock.useRouteContext.mockReturnValue({
      session: {
        must_change_password: false,
        permissions: {
          group: 'platform_admins',
          pages: ['api_keys'],
          actions: ['create_api_key', 'update_api_key', 'revoke_api_key', 'reveal_api_key'],
          default_page: 'api_keys',
        },
        user: {
          id: 'admin_1',
          name: 'Admin User',
          email: 'admin@example.com',
          global_role: 'platform_admin',
        },
      },
    })
    routeMock.useSearch.mockReset()
    routeMock.useSearch.mockReturnValue({ api_key_id: undefined })
    routerMock.invalidate.mockClear()
    createGatewayApiKeyMock.mockReset()
    revealGatewayApiKeySecretMock.mockReset()
    revokeGatewayApiKeyMock.mockReset()
    updateGatewayApiKeyMock.mockReset()
    updateGatewayApiKeyScopesMock.mockReset()
    writeClipboardTextMock.mockReset()
    Object.assign(navigator, {
      clipboard: {
        writeText: writeClipboardTextMock,
      },
    })
  })

  it('renders masked prefixes and normalized owner and timestamp metadata', () => {
    render(<ApiKeysPage />)

    expect(screen.getAllByText('gwk_prod_liv****').length).toBeGreaterThan(0)
    expect(screen.getAllByText('Jane Admin').length).toBeGreaterThan(0)
    expect(screen.queryByText('jane@example.com')).not.toBeInTheDocument()
    expect(screen.getAllByText('14 Mar 2026, 12:00 UTC').length).toBeGreaterThan(0)
    expect(screen.getAllByText('18 Mar 2026, 09:15 UTC').length).toBeGreaterThan(0)
    // Timestamps never wrap, so the table scrolls sideways and keeps Manage pinned right.
    const table = screen.getByTestId('api-key-table')
    expect(table).toHaveClass('overflow-x-auto')
    expect(table).not.toHaveClass('overflow-hidden')
    for (const manage of within(table).getAllByRole('button', { name: 'Manage' })) {
      expect(manage.closest('td')).toHaveClass('sticky', 'right-0', 'shadow-sticky-edge-end')
    }
    expect(screen.queryByRole('button', { name: 'Copy prefix' })).not.toBeInTheDocument()
  })

  it('keeps create submission disabled until required fields are populated', () => {
    render(<ApiKeysPage />)

    fireEvent.click(screen.getAllByRole('button', { name: 'Create API key' })[0])

    expect(screen.getAllByRole('button', { name: 'Create API key' }).at(-1)).toBeDisabled()

    const dialog = screen.getByRole('dialog', { name: 'Create API key' })
    fireEvent.change(within(dialog).getByLabelText('Name'), { target: { value: 'Production Web' } })

    expect(within(dialog).getByRole('button', { name: 'Create API key' })).toBeDisabled()
  })

  it('shows the raw key once after a successful create flow', async () => {
    createGatewayApiKeyMock.mockResolvedValue({
      data: {
        api_key: {
          id: 'api_key_2',
          name: 'Production Web',
          prefix: 'gwk_prod_live_987654321',
          status: 'active',
          owner_kind: 'user',
          owner_id: 'user_1',
          owner_name: 'Jane Admin',
          owner_email: 'jane@example.com',
          owner_team_key: null,
          owner_service_account_key: null,
          owner_service_account_team_id: null,
          owner_service_account_team_key: null,
          model_grant_mode: 'all',
          model_keys: [],
          created_at: '2026-03-20T09:00:00Z',
          last_used_at: null,
          revoked_at: null,
        },
        raw_key: 'gwk_prod_2.secret-value',
      },
    })

    render(<ApiKeysPage />)

    fireEvent.click(screen.getAllByRole('button', { name: 'Create API key' })[0])
    const dialog = screen.getByRole('dialog', { name: 'Create API key' })
    fireEvent.change(within(dialog).getByLabelText('Name'), { target: { value: 'Production Web' } })
    fireEvent.click(screen.getByRole('combobox', { name: 'Owner user' }))
    fireEvent.click(screen.getByRole('option', { name: /Jane Admin/ }))

    const submitButton = within(dialog).getByRole('button', { name: 'Create API key' })
    await waitFor(() => expect(submitButton).toBeEnabled())
    fireEvent.click(submitButton)

    await waitFor(() => expect(createGatewayApiKeyMock).toHaveBeenCalledTimes(1))
    expect(createGatewayApiKeyMock).toHaveBeenCalledWith({
      data: {
        name: 'Production Web',
        owner_kind: 'user',
        owner_user_id: 'user_1',
        owner_team_id: null,
        owner_service_account_id: null,
        model_grant_mode: 'all',
        model_keys: [],
        scopes: null,
        mcp_server_keys: null,
      },
    })
    await waitFor(() =>
      expect(screen.getByTestId('new-api-key-raw-key')).toHaveTextContent(
        'gwk_prod_2.secret-value',
      ),
    )
    expect(routerMock.invalidate).toHaveBeenCalledTimes(1)
  })

  it('creates service-account-owned API keys with the selected service account owner', async () => {
    createGatewayApiKeyMock.mockResolvedValue({
      data: {
        api_key: {
          id: 'api_key_2',
          name: 'Deploy Worker',
          prefix: 'gwk_deploy_live_987654321',
          status: 'active',
          owner_kind: 'service_account',
          owner_id: 'service_account_1',
          owner_name: 'Deploy Bot',
          owner_email: null,
          owner_team_key: 'core-platform',
          owner_service_account_key: 'deploy-bot',
          owner_service_account_team_id: 'team_1',
          owner_service_account_team_key: 'core-platform',
          model_grant_mode: 'explicit',
          model_keys: ['fast'],
          created_at: '2026-03-20T09:00:00Z',
          last_used_at: null,
          revoked_at: null,
        },
        raw_key: 'gwk_deploy_2.secret-value',
      },
    })

    render(<ApiKeysPage />)

    fireEvent.click(screen.getAllByRole('button', { name: 'Create API key' })[0])
    const dialog = screen.getByRole('dialog', { name: 'Create API key' })
    fireEvent.change(within(dialog).getByLabelText('Name'), { target: { value: 'Deploy Worker' } })
    fireEvent.click(within(dialog).getByRole('radio', { name: 'Service account' }))
    fireEvent.click(within(dialog).getByRole('combobox', { name: 'Owner service account' }))
    fireEvent.click(screen.getByRole('option', { name: /Deploy Bot/ }))
    await toggleModelSelection(dialog, 'fast')

    const submitButton = within(dialog).getByRole('button', { name: 'Create API key' })
    await waitFor(() => expect(submitButton).toBeEnabled())
    fireEvent.click(submitButton)

    await waitFor(() => expect(createGatewayApiKeyMock).toHaveBeenCalledTimes(1))
    expect(createGatewayApiKeyMock).toHaveBeenCalledWith({
      data: {
        name: 'Deploy Worker',
        owner_kind: 'service_account',
        owner_user_id: null,
        owner_team_id: 'team_1',
        owner_service_account_id: 'service_account_1',
        model_grant_mode: 'explicit',
        model_keys: ['fast'],
        scopes: null,
        mcp_server_keys: null,
      },
    })
  })

  it('marks the selected option in every create dialog pill group', () => {
    render(<ApiKeysPage />)

    fireEvent.click(screen.getAllByRole('button', { name: 'Create API key' })[0])
    const dialog = screen.getByRole('dialog', { name: 'Create API key' })
    // The API key forms override DialogContent's 384px cap so fields wrap less.
    expect(dialog).toHaveClass('sm:max-w-xl', 'lg:max-w-5xl')
    expect(dialog).not.toHaveClass('sm:max-w-sm')
    // From lg up, owner and model access sit on the left and scopes on the right.
    expect(within(dialog).getByTestId('api-key-dialog-body')).toHaveClass(
      'lg:grid-cols-2',
      'overflow-y-auto',
    )
    const scopesColumn = within(dialog).getByTestId('api-key-dialog-scopes')
    expect(scopesColumn).toHaveClass('min-w-0')
    expect(within(scopesColumn).getByRole('radiogroup', { name: 'Capabilities' })).toBeVisible()
    expect(within(scopesColumn).getByRole('radiogroup', { name: 'MCP servers' })).toBeVisible()
    expect(within(scopesColumn).queryByLabelText('Name')).toBeNull()
    expect(within(scopesColumn).queryByRole('radiogroup', { name: 'Model grant mode' })).toBeNull()

    // The default variant's on state is invisible on the dialog surface; every mode switch
    // uses the lilac checked pills (DESIGN.md "Toggles").
    for (const group of ['Owner type', 'Model grant mode', 'Capabilities', 'MCP servers']) {
      expect(within(dialog).getByRole('radiogroup', { name: group })).toHaveAttribute(
        'data-variant',
        'checked',
      )
    }
    expect(within(dialog).getByRole('radio', { name: 'User' })).toHaveAttribute(
      'aria-checked',
      'true',
    )
    expect(within(dialog).getByRole('radio', { name: 'Full access' })).toHaveAttribute(
      'aria-checked',
      'true',
    )

    fireEvent.click(within(dialog).getByRole('radio', { name: 'Limited' }))
    expect(within(dialog).getByRole('radio', { name: 'Limited' })).toHaveAttribute(
      'aria-checked',
      'true',
    )
    expect(within(dialog).getByRole('radio', { name: 'Full access' })).toHaveAttribute(
      'aria-checked',
      'false',
    )
  })

  it('shows full access for keys without scopes', () => {
    render(<ApiKeysPage />)

    expect(screen.getAllByText('Full access').length).toBeGreaterThan(0)
  })

  it('creates a key limited to MCP proxy on selected servers', async () => {
    createGatewayApiKeyMock.mockResolvedValue({
      data: { api_key: { ...basePayload.items[0], id: 'api_key_2' }, raw_key: 'gwk_x.y' },
    })

    render(<ApiKeysPage />)

    fireEvent.click(screen.getAllByRole('button', { name: 'Create API key' })[0])
    const dialog = screen.getByRole('dialog', { name: 'Create API key' })
    fireEvent.change(within(dialog).getByLabelText('Name'), { target: { value: 'MCP client' } })
    fireEvent.click(screen.getByRole('combobox', { name: 'Owner user' }))
    fireEvent.click(screen.getByRole('option', { name: /Jane Admin/ }))
    const submitButton = within(dialog).getByRole('button', { name: 'Create API key' })
    await waitFor(() => expect(submitButton).toBeEnabled())

    // Limited with nothing ticked can't be saved.
    fireEvent.click(within(dialog).getByRole('radio', { name: 'Limited' }))
    expect(submitButton).toBeDisabled()
    fireEvent.click(within(dialog).getByRole('checkbox', { name: /MCP proxy/ }))
    await waitFor(() => expect(submitButton).toBeEnabled())

    fireEvent.click(within(dialog).getByRole('radio', { name: 'Selected servers' }))
    expect(submitButton).toBeDisabled()
    fireEvent.click(within(dialog).getByRole('checkbox', { name: /Notes/ }))
    await waitFor(() => expect(submitButton).toBeEnabled())
    fireEvent.click(submitButton)

    await waitFor(() => expect(createGatewayApiKeyMock).toHaveBeenCalledTimes(1))
    expect(createGatewayApiKeyMock.mock.calls[0][0].data).toMatchObject({
      scopes: ['mcp:proxy'],
      mcp_server_keys: ['notes'],
    })
  })

  it('drops the server list when the last MCP scope is unticked', () => {
    render(<ApiKeysPage />)

    fireEvent.click(screen.getAllByRole('button', { name: 'Create API key' })[0])
    const dialog = screen.getByRole('dialog', { name: 'Create API key' })
    fireEvent.click(within(dialog).getByRole('radio', { name: 'Limited' }))
    fireEvent.click(within(dialog).getByRole('checkbox', { name: /MCP proxy/ }))
    fireEvent.click(within(dialog).getByRole('radio', { name: 'Selected servers' }))
    expect(within(dialog).getByRole('checkbox', { name: /Wiki/ })).toBeInTheDocument()

    fireEvent.click(within(dialog).getByRole('checkbox', { name: /MCP proxy/ }))
    fireEvent.click(within(dialog).getByRole('checkbox', { name: /Inference/ }))
    expect(within(dialog).queryByRole('radiogroup', { name: 'MCP servers' })).toBeNull()
    expect(within(dialog).queryByRole('checkbox', { name: /Wiki/ })).toBeNull()
  })

  it("keeps a key's server list when it is narrowed from full access", async () => {
    const serverOnly = { ...basePayload.items[0], scopes: null, mcp_server_keys: ['notes'] }
    routeMock.useLoaderData.mockReturnValue({ data: { ...basePayload, items: [serverOnly] } })
    updateGatewayApiKeyScopesMock.mockResolvedValue({ data: { api_key: serverOnly } })

    render(<ApiKeysPage />)

    fireEvent.click(screen.getAllByRole('button', { name: 'Manage' })[0])
    const dialog = screen.getByRole('dialog', { name: 'Manage API key' })
    // Limited starts with no scope ticked, which hides the server list but keeps it.
    fireEvent.click(within(dialog).getByRole('radio', { name: 'Limited' }))
    fireEvent.click(within(dialog).getByRole('checkbox', { name: /MCP proxy/ }))
    expect(within(dialog).getByRole('checkbox', { name: /Notes/ })).toBeChecked()
    expect(within(dialog).getByRole('checkbox', { name: /Wiki/ })).not.toBeChecked()

    const saveButton = within(dialog).getByRole('button', { name: 'Save access' })
    await waitFor(() => expect(saveButton).toBeEnabled())
    fireEvent.click(saveButton)
    await waitFor(() => expect(updateGatewayApiKeyScopesMock).toHaveBeenCalledTimes(1))
    expect(updateGatewayApiKeyScopesMock).toHaveBeenCalledWith({
      data: { apiKeyId: 'api_key_1', input: { scopes: ['mcp:proxy'], mcp_server_keys: ['notes'] } },
    })
  })

  it('drops a hidden server list when no MCP scope is saved', async () => {
    const serverOnly = { ...basePayload.items[0], scopes: null, mcp_server_keys: ['notes'] }
    routeMock.useLoaderData.mockReturnValue({ data: { ...basePayload, items: [serverOnly] } })
    updateGatewayApiKeyScopesMock.mockResolvedValue({ data: { api_key: serverOnly } })

    render(<ApiKeysPage />)

    fireEvent.click(screen.getAllByRole('button', { name: 'Manage' })[0])
    const dialog = screen.getByRole('dialog', { name: 'Manage API key' })
    fireEvent.click(within(dialog).getByRole('radio', { name: 'Limited' }))
    fireEvent.click(within(dialog).getByRole('checkbox', { name: /Inference/ }))
    const saveButton = within(dialog).getByRole('button', { name: 'Save access' })
    await waitFor(() => expect(saveButton).toBeEnabled())
    fireEvent.click(saveButton)
    await waitFor(() => expect(updateGatewayApiKeyScopesMock).toHaveBeenCalledTimes(1))
    expect(updateGatewayApiKeyScopesMock).toHaveBeenCalledWith({
      data: { apiKeyId: 'api_key_1', input: { scopes: ['inference'], mcp_server_keys: null } },
    })
  })

  it('edits scopes after creation without touching model access', async () => {
    updateGatewayApiKeyScopesMock.mockResolvedValue({ data: { api_key: basePayload.items[0] } })

    render(<ApiKeysPage />)

    fireEvent.click(screen.getAllByRole('button', { name: 'Manage' })[0])
    const dialog = screen.getByRole('dialog', { name: 'Manage API key' })
    const saveButton = within(dialog).getByRole('button', { name: 'Save access' })
    expect(saveButton).toBeDisabled()

    fireEvent.click(within(dialog).getByRole('radio', { name: 'Limited' }))
    fireEvent.click(within(dialog).getByRole('checkbox', { name: /Inference/ }))
    await waitFor(() => expect(saveButton).toBeEnabled())
    fireEvent.click(saveButton)

    await waitFor(() => expect(updateGatewayApiKeyScopesMock).toHaveBeenCalledTimes(1))
    expect(updateGatewayApiKeyScopesMock).toHaveBeenCalledWith({
      data: { apiKeyId: 'api_key_1', input: { scopes: ['inference'], mcp_server_keys: null } },
    })
    expect(updateGatewayApiKeyMock).not.toHaveBeenCalled()
    expect(routerMock.invalidate).toHaveBeenCalledTimes(1)
  })

  it('refreshes saved model access when the scope save then fails', async () => {
    updateGatewayApiKeyMock.mockResolvedValue({ data: { api_key: basePayload.items[0] } })
    updateGatewayApiKeyScopesMock.mockRejectedValue(new Error('gateway unavailable'))
    const { toast } = await import('sonner')

    render(<ApiKeysPage />)

    fireEvent.click(screen.getAllByRole('button', { name: 'Manage' })[0])
    const dialog = screen.getByRole('dialog', { name: 'Manage API key' })
    await toggleModelSelection(dialog, 'reasoning')
    fireEvent.click(within(dialog).getByRole('radio', { name: 'Limited' }))
    fireEvent.click(within(dialog).getByRole('checkbox', { name: /Inference/ }))
    const saveButton = within(dialog).getByRole('button', { name: 'Save access' })
    await waitFor(() => expect(saveButton).toBeEnabled())
    fireEvent.click(saveButton)

    await waitFor(() => expect(updateGatewayApiKeyScopesMock).toHaveBeenCalledTimes(1))
    expect(updateGatewayApiKeyMock).toHaveBeenCalledTimes(1)
    await waitFor(() =>
      expect(toast.error).toHaveBeenCalledWith(
        'Model access saved, but scopes were not: gateway unavailable',
      ),
    )
    expect(routerMock.invalidate).toHaveBeenCalledTimes(1)
    expect(screen.getByRole('dialog', { name: 'Manage API key' })).toBeInTheDocument()
  })

  it('keeps create actions disabled until the mutation resolves', async () => {
    let resolveCreate: (value: unknown) => void = () => {}
    createGatewayApiKeyMock.mockReturnValue(
      new Promise((resolve) => {
        resolveCreate = resolve
      }),
    )

    render(<ApiKeysPage />)

    fireEvent.click(screen.getAllByRole('button', { name: 'Create API key' })[0])
    const dialog = screen.getByRole('dialog', { name: 'Create API key' })
    fireEvent.change(within(dialog).getByLabelText('Name'), { target: { value: 'Production Web' } })
    fireEvent.click(screen.getByRole('combobox', { name: 'Owner user' }))
    fireEvent.click(screen.getByRole('option', { name: /Jane Admin/ }))

    const submitButton = within(dialog).getByRole('button', { name: 'Create API key' })
    await waitFor(() => expect(submitButton).toBeEnabled())
    fireEvent.click(submitButton)

    await waitFor(() => expect(createGatewayApiKeyMock).toHaveBeenCalledTimes(1))
    expect(within(dialog).getByRole('button', { name: 'Creating...' })).toBeDisabled()

    resolveCreate({
      data: {
        api_key: {
          id: 'api_key_2',
          name: 'Production Web',
          prefix: 'gwk_prod_live_987654321',
          status: 'active',
          owner_kind: 'user',
          owner_id: 'user_1',
          owner_name: 'Jane Admin',
          owner_email: 'jane@example.com',
          owner_team_key: null,
          owner_service_account_key: null,
          owner_service_account_team_id: null,
          owner_service_account_team_key: null,
          model_grant_mode: 'all',
          model_keys: [],
          created_at: '2026-03-20T09:00:00Z',
          last_used_at: null,
          revoked_at: null,
        },
        raw_key: 'gwk_prod_2.secret-value',
      },
    })

    await waitFor(() =>
      expect(screen.getByTestId('new-api-key-raw-key')).toHaveTextContent(
        'gwk_prod_2.secret-value',
      ),
    )
  })

  it('opens the targeted manage dialog from the api_key_id search param', async () => {
    routeMock.useSearch.mockReturnValue({ api_key_id: 'api_key_1' })

    render(<ApiKeysPage />)

    const dialog = await screen.findByRole('dialog', { name: 'Manage API key' })
    expect(within(dialog).getByText('Production Gateway')).toBeInTheDocument()
    expect(within(dialog).getByText('gwk_prod_liv****')).toBeInTheDocument()
  })

  it('opens the create dialog for a personal key from the create search param', async () => {
    const context = routeMock.useRouteContext()
    routeMock.useRouteContext.mockReturnValue({
      session: { ...context.session, user: { ...context.session.user, id: 'user_1' } },
    })
    routeMock.useSearch.mockReturnValue({ api_key_id: undefined, create: true })

    render(<ApiKeysPage />)

    const dialog = await screen.findByRole('dialog', { name: 'Create API key' })
    // Platform admins normally pick an owner; the profile link pre-selects the viewer.
    expect(within(dialog).getByRole('combobox', { name: 'Owner user' })).toHaveTextContent(
      'Jane Admin',
    )
  })

  it('does not reopen an already dismissed api_key_id deeplink after items refresh', async () => {
    routeMock.useSearch.mockReturnValue({ api_key_id: 'api_key_1' })

    const { rerender } = render(<ApiKeysPage />)

    const dialog = await screen.findByRole('dialog', { name: 'Manage API key' })
    fireEvent.click(within(dialog).getByRole('button', { name: 'Cancel' }))

    await waitFor(() => expect(screen.queryByRole('dialog')).not.toBeInTheDocument())

    routeMock.useLoaderData.mockReturnValue({
      data: {
        ...basePayload,
        items: basePayload.items.map((item) => ({ ...item })),
      },
    })
    rerender(<ApiKeysPage />)

    expect(screen.queryByRole('dialog')).not.toBeInTheDocument()
  })

  it('opens the manage dialog and updates model access when the selection changes', async () => {
    updateGatewayApiKeyMock.mockResolvedValue({
      data: {
        api_key: {
          ...basePayload.items[0],
          model_grant_mode: 'explicit',
          model_keys: ['fast', 'reasoning'],
        },
      },
    })

    render(<ApiKeysPage />)

    fireEvent.click(screen.getAllByRole('button', { name: 'Manage' })[0])

    const dialog = screen.getByRole('dialog', { name: 'Manage API key' })
    expect(within(dialog).getByText('gwk_prod_liv****')).toBeInTheDocument()
    expect(within(dialog).getByText('Jane Admin')).toBeInTheDocument()
    expect(within(dialog).queryByText('jane@example.com')).not.toBeInTheDocument()
    expect(within(dialog).getByText('14 Mar 2026, 12:00 UTC')).toBeInTheDocument()
    expect(within(dialog).getByText('18 Mar 2026, 09:15 UTC')).toBeInTheDocument()

    const summary = within(dialog).getByTestId('manage-api-key-summary')
    expect(summary).toHaveClass('border-y')
    expect(summary).not.toHaveClass('rounded-lg')
    expect(summary).not.toHaveClass('bg-surface-muted')

    const metadata = within(dialog).getByTestId('manage-api-key-metadata')
    expect(metadata).toHaveClass('divide-y')
    expect(within(metadata).getByText('Owner').closest('div')).toHaveTextContent('Jane Admin')
    expect(within(metadata).getByText('Created').closest('div')).toHaveTextContent(
      '14 Mar 2026, 12:00 UTC',
    )
    expect(within(metadata).getByText('Last used').closest('div')).toHaveTextContent(
      '18 Mar 2026, 09:15 UTC',
    )

    const saveButton = within(dialog).getByRole('button', { name: 'Save access' })
    expect(saveButton).toBeDisabled()

    await toggleModelSelection(dialog, 'reasoning')
    await waitFor(() => expect(saveButton).toBeEnabled())
    fireEvent.click(saveButton)

    await waitFor(() => expect(updateGatewayApiKeyMock).toHaveBeenCalledTimes(1))
    expect(updateGatewayApiKeyMock).toHaveBeenCalledWith({
      data: {
        apiKeyId: 'api_key_1',
        input: {
          model_grant_mode: 'explicit',
          model_keys: ['fast', 'reasoning'],
        },
      },
    })
    expect(routerMock.invalidate).toHaveBeenCalledTimes(1)
  })

  it('reveals and copies retrievable service-account-owned API keys from the manage dialog', async () => {
    revealGatewayApiKeySecretMock.mockResolvedValue({
      data: { raw_key: 'gwk_service_account.secret-value' },
    })
    routeMock.useLoaderData.mockReturnValue({
      data: {
        ...basePayload,
        items: [
          {
            ...basePayload.items[0],
            owner_kind: 'service_account',
            owner_id: 'service_account_1',
            owner_name: 'Deploy Bot',
            owner_email: null,
            owner_team_key: 'core-platform',
            owner_service_account_key: 'deploy-bot',
            owner_service_account_team_id: 'team_1',
            owner_service_account_team_key: 'core-platform',
          },
        ],
      },
    })

    render(<ApiKeysPage />)

    fireEvent.click(screen.getAllByRole('button', { name: 'Manage' })[0])

    const dialog = screen.getByRole('dialog', { name: 'Manage API key' })
    const secret = within(dialog).getByTestId('manage-api-key-secret')
    expect(within(secret).getByText('Credential secret')).toBeInTheDocument()
    // Masked key, Reveal, and Copy share one row; Copy waits for the secret.
    expect(within(secret).getByText('gwk_prod_liv****')).toBeInTheDocument()
    expect(within(secret).getByRole('button', { name: 'Copy API key' })).toBeDisabled()

    fireEvent.click(within(dialog).getByRole('button', { name: 'Reveal API key' }))

    await waitFor(() => expect(revealGatewayApiKeySecretMock).toHaveBeenCalledTimes(1))
    expect(revealGatewayApiKeySecretMock).toHaveBeenCalledWith({
      data: { apiKeyId: 'api_key_1' },
    })
    const rawKey = await within(dialog).findByTestId('manage-api-key-raw-key')
    expect(rawKey).toHaveTextContent('gwk_service_account.secret-value')
    // The revealed key wraps so it stays fully readable; only the masked prefix truncates.
    expect(rawKey).toHaveClass('break-all')
    expect(rawKey).not.toHaveClass('truncate')

    fireEvent.click(within(dialog).getByRole('button', { name: 'Copy API key' }))

    await waitFor(() =>
      expect(writeClipboardTextMock).toHaveBeenCalledWith('gwk_service_account.secret-value'),
    )

    // Hide masks the secret again without another fetch, and Copy still works.
    fireEvent.click(within(dialog).getByRole('button', { name: 'Hide API key' }))
    expect(within(dialog).queryByTestId('manage-api-key-raw-key')).toBeNull()
    expect(within(secret).getByText('gwk_prod_liv****')).toBeInTheDocument()
    expect(within(secret).getByRole('button', { name: 'Copy API key' })).toBeEnabled()
    fireEvent.click(within(dialog).getByRole('button', { name: 'Reveal API key' }))
    expect(within(dialog).getByTestId('manage-api-key-raw-key')).toBeInTheDocument()
    expect(revealGatewayApiKeySecretMock).toHaveBeenCalledTimes(1)
  })

  it('revokes from the manage dialog lifecycle section', async () => {
    revokeGatewayApiKeyMock.mockResolvedValue({
      data: {
        api_key: {
          ...basePayload.items[0],
          status: 'revoked',
          revoked_at: '2026-03-19T10:00:00Z',
        },
      },
    })

    render(<ApiKeysPage />)

    fireEvent.click(screen.getAllByRole('button', { name: 'Manage' })[0])

    const dialog = screen.getByRole('dialog', { name: 'Manage API key' })
    const lifecycle = within(dialog).getByTestId('manage-api-key-lifecycle')
    // Scopes take the right column; the revoke row spans both columns below them.
    const scopesColumn = within(dialog).getByTestId('api-key-dialog-scopes')
    expect(within(scopesColumn).getByRole('radiogroup', { name: 'Capabilities' })).toBeVisible()
    expect(within(scopesColumn).queryByRole('radiogroup', { name: 'Model grant mode' })).toBeNull()
    expect(scopesColumn).not.toContainElement(lifecycle)
    expect(lifecycle.parentElement).toHaveClass('lg:col-span-2')
    // One row: the description shrinks beside the button instead of wrapping it below.
    expect(lifecycle).not.toHaveClass('flex-wrap')
    expect(within(lifecycle).getByText('Revoke this key')).toBeInTheDocument()
    expect(
      within(lifecycle).getByText(/Revocation takes effect immediately and cannot be undone/),
    ).toBeInTheDocument()
    const revokeButton = within(lifecycle).getByRole('button', { name: 'Revoke key' })
    expect(revokeButton).toHaveAttribute('data-variant', 'destructive')
    expect(revokeButton).toHaveAttribute('data-size', 'sm')

    fireEvent.click(revokeButton)

    await waitFor(() => expect(revokeGatewayApiKeyMock).toHaveBeenCalledTimes(1))
    expect(revokeGatewayApiKeyMock).toHaveBeenCalledWith({
      data: { apiKeyId: 'api_key_1' },
    })
    expect(routerMock.invalidate).toHaveBeenCalledTimes(1)
  })

  it('lets regular users create and manage their own keys', () => {
    // The server only lists service accounts the session may own keys for.
    routeMock.useLoaderData.mockReturnValue({ data: { ...basePayload, service_accounts: [] } })
    routeMock.useRouteContext.mockReturnValue({
      session: {
        must_change_password: false,
        permissions: {
          group: 'users',
          pages: ['api_keys'],
          actions: ['create_api_key', 'update_api_key', 'revoke_api_key'],
          default_page: 'api_keys',
        },
        user: {
          id: 'user_1',
          name: 'Jane User',
          email: 'jane@example.com',
          global_role: 'user',
        },
      },
    })

    render(<ApiKeysPage />)

    expect(screen.getAllByText('gwk_prod_liv****').length).toBeGreaterThan(0)
    expect(
      screen.getByText('Create and manage API keys within your access scope.'),
    ).toBeInTheDocument()
    expect(screen.getByRole('button', { name: 'Create API key' })).toBeInTheDocument()
    expect(screen.getAllByRole('button', { name: 'Manage' }).length).toBeGreaterThan(0)

    fireEvent.click(screen.getByRole('button', { name: 'Create API key' }))
    const createDialog = screen.getByRole('dialog', { name: 'Create API key' })
    expect(within(createDialog).getByRole('combobox', { name: 'Owner user' })).toHaveTextContent(
      'Jane Admin',
    )
    // Without service accounts in scope, the owner type has only one answer and is hidden.
    expect(within(createDialog).queryByRole('radiogroup', { name: 'Owner type' })).toBeNull()
    expect(within(createDialog).queryByRole('radio', { name: 'Service account' })).toBeNull()

    fireEvent.click(within(createDialog).getByRole('button', { name: 'Cancel' }))
    fireEvent.click(screen.getAllByRole('button', { name: 'Manage' })[0])
    const manageDialog = screen.getByRole('dialog', { name: 'Manage API key' })
    expect(within(manageDialog).getByRole('button', { name: 'Save access' })).toBeInTheDocument()
    expect(within(manageDialog).getByRole('button', { name: 'Revoke key' })).toBeInTheDocument()
    expect(within(manageDialog).queryByRole('button', { name: 'Reveal API key' })).toBeNull()
  })
})

async function toggleModelSelection(dialog: HTMLElement, modelKey: string) {
  fireEvent.click(
    within(dialog).getByRole('button', { name: /Select models|models selected|fast|reasoning/i }),
  )
  fireEvent.click(await screen.findByRole('option', { name: new RegExp(modelKey, 'i') }))
}
