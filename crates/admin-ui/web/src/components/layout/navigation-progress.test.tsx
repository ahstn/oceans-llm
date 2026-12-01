import { cleanup, render, screen } from '@testing-library/react'
import { afterEach, describe, expect, it, vi } from 'vitest'

import { NavigationProgress } from '@/components/layout/navigation-progress'
import { RoutePendingSkeleton } from '@/components/layout/route-pending'

let routerStatus: 'idle' | 'pending' = 'idle'

vi.mock('@tanstack/react-router', () => ({
  useRouterState: ({ select }: { select: (state: { status: string }) => unknown }) =>
    select({ status: routerStatus }),
}))

describe('NavigationProgress', () => {
  afterEach(() => {
    cleanup()
    routerStatus = 'idle'
  })

  it('shows an indeterminate progress bar while a navigation loads', () => {
    routerStatus = 'pending'
    render(<NavigationProgress />)

    const bar = screen.getByRole('progressbar', { name: 'Loading page' })
    expect(bar).toHaveAttribute('data-pending', 'true')
    // No value: assistive tech reads it as indeterminate.
    expect(bar).not.toHaveAttribute('aria-valuenow')
    // The fade-in waits, so quick navigations don't flash the bar.
    expect(bar.className).toContain('data-[pending=true]:delay-150')
  })

  it('hides the bar from assistive tech once the page has loaded', () => {
    render(<NavigationProgress />)

    expect(screen.queryByRole('progressbar')).not.toBeInTheDocument()
    expect(screen.getByRole('progressbar', { hidden: true })).toHaveAttribute(
      'data-pending',
      'false',
    )
  })
})

describe('RoutePendingSkeleton', () => {
  afterEach(cleanup)

  it('announces the page as loading', () => {
    render(<RoutePendingSkeleton />)

    expect(screen.getByRole('status', { name: 'Loading page' })).toBeInTheDocument()
  })
})
