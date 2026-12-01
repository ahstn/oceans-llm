import type { ComponentProps, ComponentType, ReactNode } from 'react'
import { cleanup, fireEvent, render, screen, within } from '@testing-library/react'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { McpWorkspacePage } from '@/routes/mcp/-page'
import '@/routes/mcp/index'
import '@/routes/mcp/toolsets'

type Search = Record<string, unknown>
type RouteOptions = {
  validateSearch: (search: Search) => Search
  beforeLoad?: (context: { search: Search }) => void
  component: ComponentType
}
type NavigationOptions = {
  to: string
  search: Search | ((previous: Search) => Search)
  replace?: boolean
}
type ToolsetsProps = {
  renderHeader: (action: ReactNode) => ReactNode
  selectedToolsetId: string | null
  seedToolIds: string[]
  onSelectToolset: (toolsetId: string | null) => void
  onSeedConsumed: () => void
}

// Hoisted with the mocks: each route module registers its options as it loads.
const { routeOptions, workspaceRoute, toolsetsRoute } = vi.hoisted(() => ({
  routeOptions: new Map<string, RouteOptions>(),
  workspaceRoute: { useLoaderData: vi.fn(), useSearch: vi.fn() },
  toolsetsRoute: { useLoaderData: vi.fn(), useSearch: vi.fn() },
}))
const navigateMock = vi.fn()
const redirectMock = vi.fn()
const toolsetsPropsMock = vi.fn<(props: ToolsetsProps) => void>()

vi.mock('@tanstack/react-router', () => ({
  createFileRoute: (path: string) => (options: RouteOptions) => {
    routeOptions.set(path, options)
    return path === '/mcp/toolsets' ? toolsetsRoute : workspaceRoute
  },
  getRouteApi: (id: string) => (id === '/mcp/toolsets' ? toolsetsRoute : workspaceRoute),
  redirect: (options: unknown) => redirectMock(options),
  useRouter: () => ({ navigate: navigateMock }),
  Link: ({
    to,
    search,
    children,
    ...props
  }: ComponentProps<'a'> & { to: string; search?: Record<string, string> }) => {
    const query = new URLSearchParams(search).toString()
    return (
      <a href={query ? `${to}?${query}` : to} {...props}>
        {children}
      </a>
    )
  },
}))

vi.mock('@/server/admin-data.functions', () => ({
  getApiKeys: vi.fn(),
  getMcpGrants: vi.fn(),
  getMcpServers: vi.fn(),
  getMcpToolsets: vi.fn(),
  getRecommendedMcpServers: vi.fn(),
  getUsers: vi.fn(),
}))

vi.mock('@/routes/mcp/-servers-tab', () => ({
  // The route draws the page header through the tab, so the mock renders it too.
  ServersTab: ({
    onAddToToolset,
    renderHeader,
  }: {
    onAddToToolset: (toolIds: string[]) => void
    renderHeader: (actions: ReactNode) => ReactNode
  }) => (
    <>
      {renderHeader(null)}
      <button type="button" onClick={() => onAddToToolset(['tool_1', 'tool_2'])}>
        Add to toolset
      </button>
    </>
  ),
}))

vi.mock('@/routes/mcp/-toolsets-tab', () => ({
  ToolsetsTab: (props: ToolsetsProps) => {
    toolsetsPropsMock(props)
    return <>{props.renderHeader(null)}</>
  },
}))

vi.mock('@/routes/mcp/-access-tab', () => ({ AccessTab: () => null }))

describe('MCP navigation', () => {
  afterEach(cleanup)

  beforeEach(() => {
    navigateMock.mockReset()
    redirectMock.mockReset()
    redirectMock.mockReturnValue(new Error('MCP redirect'))
    toolsetsPropsMock.mockClear()
    workspaceRoute.useSearch.mockReturnValue({ tab: 'servers' })
    workspaceRoute.useLoaderData.mockReturnValue({ servers: [], recommended: [] })
    toolsetsRoute.useSearch.mockReturnValue({})
    toolsetsRoute.useLoaderData.mockReturnValue({ servers: [], toolsets: [] })
  })

  it('deduplicates imported IDs and removes values that cannot be tool IDs', () => {
    const route = routeOptions.get('/mcp/toolsets')!

    expect(
      route.validateSearch({
        toolset_id: 'toolset_1',
        tool_ids: ['tool_1', 7, '', ' \t ', null, 'tool_1', 'tool_2', {}],
        tab: 'servers',
      }),
    ).toEqual({ toolset_id: 'toolset_1', tool_ids: ['tool_1', 'tool_2'] })
    expect(route.validateSearch({ toolset_id: 7, tool_ids: 'tool_1' })).toEqual({
      toolset_id: undefined,
      tool_ids: undefined,
    })
  })

  it('redirects the legacy Toolsets tab while preserving the selected set and carried tools', () => {
    const route = routeOptions.get('/mcp/')!
    const search = route.validateSearch({
      tab: 'toolsets',
      toolset_id: 'toolset_1',
      server_id: 'server_1',
      tool_ids: ['tool_1', '', 7, 'tool_1', 'tool_2'],
    })

    expect(() => route.beforeLoad?.({ search })).toThrow('MCP redirect')
    expect(redirectMock).toHaveBeenCalledWith({
      to: '/mcp/toolsets',
      search: { toolset_id: 'toolset_1', tool_ids: ['tool_1', 'tool_2'] },
    })
  })

  it.each(['servers', 'access'])('keeps the %s section in the existing workspace', (tab) => {
    const route = routeOptions.get('/mcp/')!

    route.beforeLoad?.({ search: route.validateSearch({ tab }) })

    expect(redirectMock).not.toHaveBeenCalled()
  })

  it('shows sibling section links and forwards the selected set and imported tools', () => {
    toolsetsRoute.useSearch.mockReturnValue({ toolset_id: 'toolset_1', tool_ids: ['tool_1'] })
    const Page = routeOptions.get('/mcp/toolsets')!.component
    render(<Page />)

    const navigation = within(screen.getByRole('navigation', { name: 'MCP sections' }))
    expect(navigation.getByRole('link', { name: 'Servers' })).toHaveAttribute(
      'href',
      '/mcp?tab=servers',
    )
    expect(navigation.getByRole('link', { name: 'Tool Sets' })).toHaveAttribute(
      'href',
      '/mcp/toolsets',
    )
    expect(navigation.getByRole('link', { name: 'Tool Sets' })).toHaveAttribute(
      'aria-current',
      'page',
    )
    expect(navigation.getByRole('link', { name: 'Access' })).toHaveAttribute(
      'href',
      '/mcp?tab=access',
    )
    expect(toolsetsPropsMock).toHaveBeenLastCalledWith(
      expect.objectContaining({ selectedToolsetId: 'toolset_1', seedToolIds: ['tool_1'] }),
    )
  })

  it('heads the servers tab with the shared MCP page header above the section nav', () => {
    render(<McpWorkspacePage />)

    expect(screen.getByRole('heading', { name: 'MCP Servers', level: 1 })).toBeInTheDocument()
    expect(
      screen.getByText('Manage the connections that bring tools into your gateway.'),
    ).toBeInTheDocument()
    expect(screen.getByRole('navigation', { name: 'MCP sections' })).toBeInTheDocument()
  })

  it('sends a server tool selection to the dedicated Tool Sets page', () => {
    render(<McpWorkspacePage />)

    fireEvent.click(screen.getByRole('button', { name: 'Add to toolset' }))

    expect(navigateMock).toHaveBeenCalledWith({
      to: '/mcp/toolsets',
      search: { tool_ids: ['tool_1', 'tool_2'] },
    })
  })

  it('does not restore consumed tools or lose a target when callbacks share an old render', () => {
    let currentSearch: Search = { tool_ids: ['tool_1'] }
    toolsetsRoute.useSearch.mockReturnValue(currentSearch)
    navigateMock.mockImplementation(({ search }: NavigationOptions) => {
      currentSearch = typeof search === 'function' ? search(currentSearch) : search
    })
    const Page = routeOptions.get('/mcp/toolsets')!.component
    render(<Page />)
    const props = toolsetsPropsMock.mock.lastCall![0]

    props.onSeedConsumed()
    props.onSelectToolset('toolset_2')

    expect(currentSearch).toEqual({ toolset_id: 'toolset_2', tool_ids: undefined })
    props.onSeedConsumed()
    expect(currentSearch).toEqual({ toolset_id: 'toolset_2', tool_ids: undefined })
  })
})
