import { useRouterState } from '@tanstack/react-router'

/**
 * A thin indeterminate bar along the bottom edge of the app header while a navigation loads.
 * The router reports `pending` from the moment a navigation starts until the new page commits,
 * and hover preloads and background reloads leave it alone. The bar fades in only after 150ms,
 * so quick navigations never flash it, and fades out at once when the page arrives.
 */
export function NavigationProgress() {
  const pending = useRouterState({ select: (state) => state.status === 'pending' })

  return (
    <div
      role="progressbar"
      aria-label="Loading page"
      aria-hidden={!pending}
      data-pending={pending}
      className="group pointer-events-none absolute inset-x-0 -bottom-px h-0.5 overflow-hidden opacity-0 transition-opacity duration-(--duration-fast) data-[pending=true]:opacity-100 data-[pending=true]:delay-150"
    >
      {/* Under reduced motion there is no sweep: the bar holds full width instead. */}
      <div className="bg-primary motion-safe:group-data-[pending=true]:animate-progress-sweep h-full w-1/3 motion-reduce:w-full" />
    </div>
  )
}
