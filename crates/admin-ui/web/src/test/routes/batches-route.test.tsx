import { act, cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'

// A static import: `vi.mock` is hoisted above it, and loading the route here,
// at collection, keeps the cold module transform out of the first test's
// timeout, which it overran under parallel CI load.
import { BatchesPage } from '@/routes/batches/-page'
import { platformAdminSession, regularUserSession } from '@/test/auth-session'
import type { BatchResultsView, BatchView } from '@/types/api'

const cancelGatewayBatchMock = vi.fn()
const getBatchResultPageMock = vi.fn()
const invalidateMock = vi.fn()
const navigateMock = vi.fn()
const getUsersMock = vi.fn()
const getServiceAccountsMock = vi.fn()

// Hoisted with the mocks: the page module calls `getRouteApi` as it loads.
const routeMock = vi.hoisted(() => ({
  id: '/batches',
  useLoaderData: vi.fn(),
  useRouteContext: vi.fn(),
  useSearch: vi.fn(),
}))

vi.mock('@tanstack/react-router', () => ({
  getRouteApi: (id: string) => {
    if (id !== '/batches') throw new Error(`Unexpected route ${id}`)
    return routeMock
  },
  useRouter: () => ({
    invalidate: invalidateMock,
    navigate: navigateMock,
  }),
}))

vi.mock('@/server/admin-data.functions', () => ({
  cancelGatewayBatch: (...args: unknown[]) => cancelGatewayBatchMock(...args),
  getBatchResultPage: (...args: unknown[]) => getBatchResultPageMock(...args),
  getBatches: vi.fn(),
  getServiceAccounts: (...args: unknown[]) => getServiceAccountsMock(...args),
  getUsers: (...args: unknown[]) => getUsersMock(...args),
}))

const completedBatch: BatchView = {
  batch_id: 'batch_completed',
  status: 'completed',
  endpoint: 'responses',
  model: 'openai-fast',
  resolved_model: 'gpt-5.6-sol',
  upstream_model: 'gpt-5.6-sol',
  provider: 'openai-prod',
  route_id: 'route_openai',
  provider_batch_id: 'provider_batch_completed',
  caller: {
    api_key_id: 'api_key_alice',
    api_key_name: 'Alice Personal Key',
    user_id: 'user_alice',
    user_name: 'Alice Platform Lead',
    team_id: 'team_platform',
    service_account_id: null,
    service_account_name: null,
  },
  request_count: 2,
  completed_count: 2,
  failed_count: 0,
  cost_usd: 0.0184,
  pricing_status: 'provider_reported',
  provider_usage: { total_tokens: 2584 },
  error: null,
  created_at: '2026-08-16T09:00:00Z',
  submitted_at: '2026-08-16T09:01:00Z',
  completed_at: '2026-08-16T09:18:00Z',
  updated_at: '2026-08-16T09:18:00Z',
}

const queuedBatch: BatchView = {
  ...completedBatch,
  batch_id: 'batch_queued',
  status: 'queued',
  provider_batch_id: null,
  caller: {
    api_key_id: 'api_key_ci',
    api_key_name: 'Local CI Runner Key',
    user_id: null,
    user_name: null,
    team_id: 'team_platform',
    service_account_id: 'service_account_ci',
    service_account_name: 'Local CI Runner',
  },
  request_count: 3,
  completed_count: 0,
  cost_usd: null,
  pricing_status: 'pending',
  created_at: '2026-08-16T10:48:00Z',
  submitted_at: null,
  completed_at: null,
  updated_at: '2026-08-16T10:48:00Z',
}

const completedDetail: BatchResultsView = {
  batch: completedBatch,
  items: [
    {
      custom_id: 'retention-summary',
      status: 'succeeded',
      request: { input: 'Summarize retention signals.' },
      response: { output_text: 'Activation and repeat use are the strongest signals.' },
      error: null,
      provider_request_id: 'req_retention',
      provider_usage: { input_tokens: 920, output_tokens: 338 },
      cost_usd: 0.0089,
      completed_at: '2026-08-16T09:16:00Z',
    },
  ],
  page: 1,
  page_size: 1_000,
  total: 1,
}

function deferred<T>() {
  let resolve!: (value: T) => void
  const promise = new Promise<T>((resolvePromise) => {
    resolve = resolvePromise
  })
  return { promise, resolve }
}

describe('BatchesPage', () => {
  afterEach(() => {
    cleanup()
    vi.unstubAllGlobals()
  })

  beforeEach(() => {
    routeMock.useLoaderData.mockReset()
    routeMock.useRouteContext.mockReset()
    routeMock.useSearch.mockReset()
    cancelGatewayBatchMock.mockReset()
    getBatchResultPageMock.mockReset()
    invalidateMock.mockReset()
    navigateMock.mockReset()
    routeMock.useSearch.mockReturnValue({ page: 1, page_size: 30 })
    // The filter value picker's command list measures itself.
    vi.stubGlobal(
      'ResizeObserver',
      class {
        observe() {}
        unobserve() {}
        disconnect() {}
      },
    )
    routeMock.useRouteContext.mockReturnValue({ session: platformAdminSession() })
    routeMock.useLoaderData.mockReturnValue({
      items: [completedBatch, queuedBatch],
      page: 1,
      page_size: 30,
      total: 2,
    })
    getUsersMock.mockReset().mockResolvedValue({
      data: {
        users: [{ id: 'user_alice', name: 'Alice Platform Lead', email: 'alice@platform.local' }],
      },
    })
    getServiceAccountsMock.mockReset().mockResolvedValue({
      data: { service_accounts: [{ id: 'service_account_ci', name: 'Local CI Runner' }] },
    })
  })

  it('renders mobile and desktop batch operations with gateway-backed filters', async () => {
    render(<BatchesPage />)

    expect(screen.getByRole('heading', { level: 1, name: 'Batch requests' })).toBeInTheDocument()
    expect(screen.getByTestId('batch-mobile-list')).toBeInTheDocument()
    expect(screen.getByTestId('batch-mobile-list')).toHaveClass('grid-cols-1')
    expect(screen.getByTestId('batch-desktop-table')).toHaveClass('overflow-x-auto')
    expect(screen.getAllByText('Alice Platform Lead').length).toBeGreaterThan(0)
    expect(screen.getAllByText('Local CI Runner').length).toBeGreaterThan(0)
    expect(screen.getAllByText('2 of 2').length).toBeGreaterThan(0)
    expect(screen.getAllByText('0 of 3').length).toBeGreaterThan(0)
    expect(screen.queryByRole('button', { name: 'Apply filters' })).not.toBeInTheDocument()
    expect(screen.queryByLabelText('Created from')).not.toBeInTheDocument()

    openFilterMenu()
    for (const label of ['Status', 'User', 'Service account', 'Created after', 'Created before']) {
      expect(await screen.findByRole('menuitem', { name: label })).toBeInTheDocument()
    }
    fireEvent.click(screen.getByRole('menuitem', { name: 'Created after' }))
    fireEvent.change(await screen.findByPlaceholderText('Search or type YYYY-MM-DD…'), {
      target: { value: '2026-08-01' },
    })
    fireEvent.click(await screen.findByRole('option', { name: 'Filter by “1 Aug 2026”' }))

    await waitFor(() => expect(navigateMock).toHaveBeenCalledTimes(1))
    const call = navigateMock.mock.calls[0][0]
    expect(call.to).toBe('/batches')
    // Any filter change returns to the first page.
    expect(call.search({ page: 3, page_size: 30 })).toEqual({
      page: 1,
      page_size: 30,
      created_at_start: '2026-08-01T00:00:00.000Z',
    })
  })

  it('loads only the owner list used by a URL filter', async () => {
    routeMock.useSearch.mockReturnValue({
      page: 1,
      page_size: 30,
      status: 'in_progress',
      user_id: 'user_alice',
    })

    render(<BatchesPage />)

    const chips = within(screen.getByTestId('batch-filter-chips'))
    expect(chips.getByTestId('batch-filter-status')).toHaveTextContent('In Progress')
    await waitFor(() =>
      expect(chips.getByTestId('batch-filter-user-id')).toHaveTextContent('Alice Platform Lead'),
    )
    expect(getUsersMock).toHaveBeenCalledTimes(1)
    expect(getServiceAccountsMock).not.toHaveBeenCalled()
  })

  it('does not offer cross-user filters to a non-platform session', async () => {
    routeMock.useRouteContext.mockReturnValue({ session: regularUserSession() })

    render(<BatchesPage />)

    openFilterMenu()
    expect(await screen.findByRole('menuitem', { name: 'Status' })).toBeInTheDocument()
    expect(screen.getByRole('menuitem', { name: 'Created after' })).toBeInTheDocument()
    expect(screen.queryByRole('menuitem', { name: 'User' })).not.toBeInTheDocument()
    expect(screen.queryByRole('menuitem', { name: 'Service account' })).not.toBeInTheDocument()
  })

  it('refreshes only batches on demand and while active work is visible', () => {
    vi.useFakeTimers()
    try {
      render(<BatchesPage />)
      fireEvent.click(screen.getByRole('button', { name: 'Refresh' }))
      act(() => {
        vi.advanceTimersByTime(5000)
      })
      expect(invalidateMock).toHaveBeenCalledTimes(2)
      for (const [{ filter }] of invalidateMock.mock.calls) {
        expect(filter({ routeId: '/batches' })).toBe(true)
        expect(filter({ routeId: '/models' })).toBe(false)
      }
      expect(getUsersMock).not.toHaveBeenCalled()
      expect(getServiceAccountsMock).not.toHaveBeenCalled()
    } finally {
      vi.useRealTimers()
    }
  })

  it('loads normalized response details in the batch sheet', async () => {
    getBatchResultPageMock.mockResolvedValue(completedDetail)

    render(<BatchesPage />)
    fireEvent.click(screen.getAllByRole('button', { name: 'View' })[0])

    await waitFor(() => {
      expect(getBatchResultPageMock).toHaveBeenCalledWith({
        data: { batchId: 'batch_completed', page: 1, pageSize: 100 },
      })
    })
    expect(await screen.findByRole('heading', { name: 'Batch responses' })).toBeInTheDocument()
    expect(screen.getByText('retention-summary')).toBeInTheDocument()
    expect(
      screen.getByText(/Activation and repeat use are the strongest signals/),
    ).toBeInTheDocument()
    expect(screen.queryByText('req_retention')).not.toBeInTheDocument()

    const sheet = screen.getByRole('dialog')
    // The sheet widens past SheetContent's default sm:max-w-sm cap.
    expect(sheet).toHaveClass('sm:max-w-3xl')
    expect(sheet).not.toHaveClass('sm:max-w-sm')
    expect(within(sheet).getAllByText('Completed')[0]).toHaveAttribute('data-slot', 'badge')

    const payload = within(sheet).getByRole('button', { name: 'Request payload' })
    expect(payload).toHaveAttribute('aria-expanded', 'false')
    expect(sheet.querySelector('details')).toBeNull()
    fireEvent.click(payload)
    expect(payload).toHaveAttribute('aria-expanded', 'true')
  })

  it('shows a result still waiting on the provider as pending, not failed', async () => {
    getBatchResultPageMock.mockResolvedValue({
      ...completedDetail,
      items: [{ ...completedDetail.items[0], status: 'pending', response: null }],
    })

    render(<BatchesPage />)
    fireEvent.click(screen.getAllByRole('button', { name: 'View' })[0])

    const sheet = await screen.findByRole('dialog')
    expect(await within(sheet).findByText('Pending')).toHaveAttribute('data-variant', 'warning')
  })

  it('loads later result pages from the gateway', async () => {
    getBatchResultPageMock
      .mockResolvedValueOnce({ ...completedDetail, page_size: 100, total: 201 })
      .mockResolvedValueOnce({
        ...completedDetail,
        items: [{ ...completedDetail.items[0], custom_id: 'page-two-result' }],
        page: 2,
        page_size: 100,
        total: 201,
      })

    render(<BatchesPage />)
    fireEvent.click(screen.getAllByRole('button', { name: 'View' })[0])
    fireEvent.click(await screen.findByRole('button', { name: 'Next' }))

    await waitFor(() => {
      expect(getBatchResultPageMock).toHaveBeenLastCalledWith({
        data: { batchId: 'batch_completed', page: 2, pageSize: 100 },
      })
    })
    expect(await screen.findByText('page-two-result')).toBeInTheDocument()
  })

  it('ignores a stale detail response after selecting another batch', async () => {
    const firstRequest = deferred<BatchResultsView>()
    const secondRequest = deferred<BatchResultsView>()
    getBatchResultPageMock
      .mockReturnValueOnce(firstRequest.promise)
      .mockReturnValueOnce(secondRequest.promise)

    render(<BatchesPage />)
    const viewButtons = screen.getAllByRole('button', { name: 'View' })
    fireEvent.click(viewButtons[0])
    fireEvent.click(viewButtons[1])

    await act(async () => {
      secondRequest.resolve({
        ...completedDetail,
        batch: queuedBatch,
        items: [{ ...completedDetail.items[0], custom_id: 'current-batch-result' }],
      })
    })
    expect(await screen.findByText('current-batch-result')).toBeInTheDocument()

    await act(async () => {
      firstRequest.resolve({
        ...completedDetail,
        items: [{ ...completedDetail.items[0], custom_id: 'stale-batch-result' }],
      })
    })
    expect(screen.queryByText('stale-batch-result')).not.toBeInTheDocument()
    expect(screen.getByText('current-batch-result')).toBeInTheDocument()
  })

  it('confirms cancellation before invalidating the list', async () => {
    cancelGatewayBatchMock.mockResolvedValue({ ...queuedBatch, status: 'cancelled' })
    invalidateMock.mockResolvedValue(undefined)

    render(<BatchesPage />)
    fireEvent.click(screen.getAllByRole('button', { name: 'Cancel' })[0])

    expect(screen.getByRole('heading', { name: 'Cancel this batch?' })).toBeInTheDocument()
    fireEvent.click(screen.getByRole('button', { name: 'Cancel batch' }))

    await waitFor(() => {
      expect(cancelGatewayBatchMock).toHaveBeenCalledWith({ data: { batchId: 'batch_queued' } })
      expect(invalidateMock).toHaveBeenCalled()
    })
  })
})

function openFilterMenu() {
  fireEvent.keyDown(
    within(screen.getByTestId('batch-toolbar')).getByRole('button', { name: /^Filters/ }),
    { key: 'Enter' },
  )
}
