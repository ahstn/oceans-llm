import { useEffect, useTransition, type ReactNode } from 'react'
import { Link, useMatches, useRouterState } from '@tanstack/react-router'
import { toast } from 'sonner'

import { AppSidebar } from '@/components/app-sidebar'
import {
  getActiveNavItem,
  getActiveNavSection,
  getAdminNavSections,
  normalizeAdminPath,
} from '@/components/layout/admin-nav'
import { NavigationProgress } from '@/components/layout/navigation-progress'
import {
  Breadcrumb,
  BreadcrumbItem,
  BreadcrumbLink,
  BreadcrumbList,
  BreadcrumbPage,
  BreadcrumbSeparator,
} from '@/components/ui/breadcrumb'
import { Separator } from '@/components/ui/separator'
import { SidebarInset, SidebarProvider, SidebarTrigger } from '@/components/ui/sidebar'
import { useWarmRouteChunks } from '@/hooks/use-warm-route-chunks'
import { announceSignOut, onSignOutElsewhere } from '@/lib/session-broadcast'
import { getAuthSession, logoutAdminSession } from '@/server/admin-data.functions'
import type { AuthSessionView } from '@/types/api'

interface AppShellProps {
  children: ReactNode
  session: AuthSessionView
  oceansVersion: string | null
}

export function AppShell({ children, session, oceansVersion }: AppShellProps) {
  const pathname = useRouterState({ select: (state) => state.location.pathname })
  // The page wrapper replays its entrance when the rendered page changes. `location` moves as soon as
  // a navigation starts, while the old page is still on screen, so the key follows the presented match.
  const presentedPathname = useMatches({ select: (matches) => matches.at(-1)?.pathname })
  const [isSigningOut, startSignOut] = useTransition()
  const currentPath = normalizeAdminPath(pathname)
  const navSections = getAdminNavSections(
    session.permissions.pages,
    session.capabilities.platform_admin,
  )
  // Pages are code-split, so download the sidebar's pages after this one loads: the first
  // visit to each then waits only for its data.
  useWarmRouteChunks(navSections.flatMap((section) => section.items.map((item) => item.to)))
  const activeSection = getActiveNavSection(currentPath, navSections)
  const activeItem = getActiveNavItem(currentPath, navSections)

  // A sign-out in another tab reloads this one. The reload reads the session on the server, which
  // sends it to sign-in, and drops the cached session and page data along with the page.
  useEffect(() => onSignOutElsewhere(() => window.location.reload()), [])

  function handleSignOut() {
    startSignOut(async () => {
      try {
        await logoutAdminSession()
      } catch (error) {
        // The request can fail after the gateway has ended the session, for example when the
        // response is lost. Only a session read that finds no session counts as signed out.
        const signedOut = await getAuthSession().then(
          (response) => !response.data,
          () => false,
        )
        if (!signedOut) {
          toast.error(error instanceof Error ? error.message : 'Unable to sign out')
          return
        }
      }
      announceSignOut()
      window.location.replace('/admin/login')
    })
  }

  return (
    <SidebarProvider>
      <AppSidebar
        currentPath={currentPath}
        session={session}
        oceansVersion={oceansVersion}
        signOutPending={isSigningOut}
        onSignOut={handleSignOut}
      />

      <SidebarInset>
        <header className="border-border/70 bg-background/80 sticky top-0 z-20 flex h-16 shrink-0 items-center gap-3 border-b px-4 backdrop-blur-xl sm:px-6">
          <SidebarTrigger className="-ml-1" />
          <Separator orientation="vertical" className="self-stretch" />

          <Breadcrumb>
            <BreadcrumbList>
              {activeSection ? (
                <>
                  <BreadcrumbItem className="hidden md:block">
                    <BreadcrumbLink asChild>
                      <Link to={activeSection.items[0].to}>{activeSection.label}</Link>
                    </BreadcrumbLink>
                  </BreadcrumbItem>
                  <BreadcrumbSeparator className="hidden md:block" />
                </>
              ) : null}
              <BreadcrumbItem>
                <BreadcrumbPage>{activeItem?.label ?? 'Operations Console'}</BreadcrumbPage>
              </BreadcrumbItem>
            </BreadcrumbList>
          </Breadcrumb>
          <NavigationProgress />
        </header>

        <main className="min-h-0 min-w-0 flex-1 overflow-auto">
          <div
            key={presentedPathname}
            className="animate-page-in mx-auto flex min-h-full w-full max-w-[1600px] min-w-0 flex-col gap-6 p-4 sm:p-6"
          >
            {children}
          </div>
        </main>
      </SidebarInset>
    </SidebarProvider>
  )
}
