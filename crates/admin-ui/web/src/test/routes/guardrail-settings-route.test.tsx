import { cleanup, fireEvent, render, screen, within } from '@testing-library/react'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { GuardrailSettingsPage } from '@/routes/-guardrails-page'
import {
  SecretRedactionEditor,
  IntegrationsEditor,
  DestructiveActionsEditor,
} from '@/components/guardrails/settings/editors'
import { draftFrom } from '@/components/guardrails/config-yaml'

const navigateMock = vi.fn()
// Hoisted with the mocks: the route module reads it as it loads.
const routeMock = vi.hoisted(() => ({ useLoaderData: vi.fn() }))

vi.mock('@tanstack/react-router', () => ({
  getRouteApi: (id: string) => {
    if (id !== '/guardrails') throw new Error(`Unexpected route ${id}`)
    return routeMock
  },
  useRouter: () => ({ navigate: navigateMock }),
  Link: ({ children, to }: { children: React.ReactNode; to: string }) => (
    <a href={to}>{children}</a>
  ),
}))

vi.mock('@/server/admin-data.functions', () => ({ getGuardrailPolicyView: vi.fn() }))

const base = {
  enabled: true,
  mode: 'audit',
  packs: ['core.shell'],
  managed_checks: [],
  stream_buffer_bytes: 4_194_304,
  stream_buffer_timeout_ms: 1_000,
  secret_redaction: { enabled: true, tiers: ['credentials'], disabled_rules: [] },
  stream_release: 'live_audited' as const,
  scope: 'global',
  overridden_fields: [] as string[],
}

const policies = {
  default: base,
  model_routes: {
    fast: {
      ...base,
      mode: 'deny',
      stream_release: 'buffered' as const,
      scope: 'model_route:fast',
      overridden_fields: ['mode'],
    },
    slow: { ...base, scope: 'model_route:slow' },
  },
  mcp_servers: {},
  managed_checks: [
    {
      name: 'company-bedrock',
      kind: 'amazon_bedrock',
      failure_disposition: 'fail_open',
      max_content_bytes: 262_144,
      phases: ['prompt'],
      resource: 'gr',
      timeout_ms: 2000,
    },
  ],
  built_in_packs: [
    { id: 'core.shell', version: '1.0.0' },
    { id: 'core.git', version: '1.0.0' },
  ],
}

function renderPage() {
  render(<GuardrailSettingsPage />)
}

describe('GuardrailSettingsPage', () => {
  afterEach(cleanup)
  beforeEach(() => {
    navigateMock.mockReset()
    routeMock.useLoaderData.mockReturnValue({ policies })
  })

  it('shows one card per area and links back to activity, with nothing to save', () => {
    renderPage()

    for (const label of ['Destructive actions', 'Secret redaction', 'Integrations']) {
      expect(screen.getByRole('button', { name: `Manage ${label.toLowerCase()}` })).toBeVisible()
    }
    expect(screen.getByRole('link', { name: /Activity/ })).toHaveAttribute(
      'href',
      '/observability/guardrails',
    )
    expect(screen.queryByRole('combobox', { name: 'Scope' })).not.toBeInTheDocument()
    expect(screen.queryByRole('button', { name: /^save/i })).not.toBeInTheDocument()
    expect(screen.getByText(/Merge this into the existing/)).toBeInTheDocument()
  })

  it('shows when each model scope releases streamed output, leaving MCP servers out', () => {
    routeMock.useLoaderData.mockReturnValue({
      policies: {
        ...policies,
        mcp_servers: {
          notion: { ...base, scope: 'mcp_server:notion', stream_release: null },
        },
      },
    })
    renderPage()

    const table = screen.getByRole('table', { name: 'Streamed output by scope' })
    const rows = within(table)
      .getAllByRole('row')
      .slice(1)
      .map((row) =>
        within(row)
          .getAllByRole('cell')
          .slice(0, 2)
          .map((cell) => cell.textContent),
      )
    expect(rows).toEqual([
      ['Global defaultModel routes without an override', 'Live, audited after'],
      ['fast', 'Held until checked'],
      ['slow', 'Live, audited after'],
    ])
    expect(within(table).queryByText('notion')).not.toBeInTheDocument()
  })

  it('lets inherited override fields follow the default while keeping explicit ones', async () => {
    renderPage()

    fireEvent.click(screen.getByRole('button', { name: 'Manage destructive actions' }))
    const dialog = await screen.findByRole('dialog')
    fireEvent.click(within(dialog).getByRole('radio', { name: 'Deny' }))
    fireEvent.click(within(dialog).getByRole('switch', { name: /core\.git/ }))
    fireEvent.click(within(dialog).getByRole('button', { name: 'Done' }))

    const yaml = screen.getByRole('region', { name: 'yaml code' })
    expect(yaml).toHaveTextContent('mode: deny')
    expect(yaml).toHaveTextContent('packs: [core.shell, core.git]')
    // `fast` set deny itself, `slow` inherited audit: neither needs its own mode line now.
    expect(yaml).toHaveTextContent('fast: mode: deny')
    expect(yaml).toHaveTextContent('slow: {}')
  })

  it('opens the integrations dialog on the chosen scope', async () => {
    renderPage()

    fireEvent.click(screen.getByRole('button', { name: 'Manage integrations' }))

    const dialog = await screen.findByRole('dialog')
    expect(within(dialog).getByText('company-bedrock')).toBeInTheDocument()
  })

  it('keeps an override that matches the default when the default changes', async () => {
    routeMock.useLoaderData.mockReturnValue({
      policies: {
        ...policies,
        model_routes: {
          slow: {
            ...base,
            scope: 'model_route:slow',
            overridden_fields: ['secret_redaction.enabled'],
          },
        },
      },
    })
    renderPage()

    fireEvent.click(screen.getByRole('button', { name: 'Manage secret redaction' }))
    const dialog = await screen.findByRole('dialog')
    fireEvent.click(within(dialog).getByRole('switch', { name: 'Redact secrets' }))
    fireEvent.click(within(dialog).getByRole('button', { name: 'Done' }))

    expect(screen.getByRole('region', { name: 'yaml code' })).toHaveTextContent(
      'slow: secret_redaction: enabled: true',
    )
  })

  it('says MCP redaction covers request logs only', () => {
    render(
      <SecretRedactionEditor
        draft={draftFrom(base as never)}
        scopeKind="mcp"
        policies={policies as never}
        onChange={() => {}}
      />,
    )

    expect(screen.getByText(/forwarded to this MCP server unchanged/)).toBeInTheDocument()
  })

  it('keeps the configured check order when a check is switched off and on', () => {
    const check = policies.managed_checks[0]
    const catalog = {
      ...policies,
      managed_checks: [
        { ...check, name: 'check-a' },
        { ...check, name: 'check-b' },
      ],
    }
    // Configured in the reverse of catalog order.
    let draft = draftFrom({ ...base, managed_checks: ['check-b', 'check-a'] } as never)
    const view = () => (
      <IntegrationsEditor
        draft={draft}
        scopeKind="global"
        policies={catalog as never}
        saved={{ packs: [], managed_checks: ['check-b', 'check-a'] }}
        onChange={(next) => {
          draft = next
        }}
      />
    )
    const { rerender } = render(view())

    fireEvent.click(screen.getByRole('switch', { name: /check-b/ }))
    rerender(view())
    expect(draft.managed_checks).toEqual(['check-a'])
    fireEvent.click(screen.getByRole('switch', { name: /check-b/ }))
    expect(draft.managed_checks).toEqual(['check-b', 'check-a'])
  })

  it('keeps the configured pack order when a pack is switched off and on', () => {
    // Configured in the reverse of catalog order.
    const order = ['core.git', 'core.shell']
    let draft = draftFrom({ ...base, packs: order } as never)
    const view = () => (
      <DestructiveActionsEditor
        draft={draft}
        scopeKind="global"
        policies={policies as never}
        saved={{ packs: order, managed_checks: [] }}
        onChange={(next) => {
          draft = next
        }}
      />
    )
    const { rerender } = render(view())

    fireEvent.click(screen.getByRole('switch', { name: /core\.git/ }))
    rerender(view())
    expect(draft.packs).toEqual(['core.shell'])
    fireEvent.click(screen.getByRole('switch', { name: /core\.git/ }))
    expect(draft.packs).toEqual(order)
  })
})
