import type { IconSvgElement } from '@hugeicons/react'
import {
  Audit01Icon,
  DashboardSpeed01Icon,
  GitCommitIcon,
  GitPullRequestIcon,
  HomeIcon,
  McpServerIcon,
  Notification03Icon,
  PuzzleIcon,
  SaveMoneyDollarIcon,
  SearchIcon,
  RoboticIcon,
  SecurityCheckIcon,
  TaskDaily01Icon,
  UserCircleIcon,
  UserIcon,
  UserGroupIcon,
  WaterfallUp02Icon,
} from '@hugeicons/core-free-icons'

import type { AdminPage, AuthSessionView } from '@/types/api'

export type AdminRouteId = AdminPage | 'batches'

export interface AdminNavItem {
  page?: AdminRouteId
  requiredPage?: AdminPage
  platformAdminOnly?: boolean
  label: string
  to: string
  icon: IconSvgElement
  /**
   * `false` for pages whose loader aggregates the request or usage history. Hover preloading
   * would start that work for every link the pointer crosses, competing with the page the
   * user opens, so these load only on click.
   */
  preload?: false
}

export interface AdminNavSection {
  label: string
  icon: IconSvgElement
  items: AdminNavItem[]
}

export const adminNavSections: AdminNavSection[] = [
  {
    label: 'Control Plane',
    icon: SearchIcon,
    items: [
      // Self-scoped, so every signed-in user can open it.
      { label: 'Profile', to: '/profile', preload: false, icon: UserCircleIcon },
      {
        page: 'api_keys',
        requiredPage: 'api_keys',
        label: 'API Keys',
        to: '/api-keys',
        icon: SearchIcon,
      },
      { page: 'models', requiredPage: 'models', label: 'Models', to: '/models', icon: HomeIcon },
      {
        page: 'review_agent',
        requiredPage: 'review_agent',
        label: 'Review Agent',
        to: '/review-agent',
        icon: GitPullRequestIcon,
      },
      {
        requiredPage: 'mcp_invocations',
        platformAdminOnly: true,
        label: 'Guardrail Settings',
        to: '/guardrails',
        icon: SecurityCheckIcon,
      },
      {
        page: 'rate_limits',
        requiredPage: 'rate_limits',
        platformAdminOnly: true,
        label: 'Rate Limits',
        to: '/rate-limits',
        icon: DashboardSpeed01Icon,
      },
    ],
  },
  {
    label: 'Agent Extensions',
    icon: PuzzleIcon,
    items: [
      { page: 'mcp', requiredPage: 'mcp', label: 'MCP Servers', to: '/mcp', icon: McpServerIcon },
      { label: 'Agent Skills', to: '/skills', icon: TaskDaily01Icon },
      { label: 'Agent Plugins', to: '/agent-plugins', icon: PuzzleIcon },
    ],
  },
  {
    label: 'Budget & Spending',
    icon: SaveMoneyDollarIcon,
    items: [
      {
        page: 'usage_costs',
        requiredPage: 'usage_costs',
        label: 'Usage Costs',
        to: '/observability/usage-costs',
        preload: false,
        icon: SaveMoneyDollarIcon,
      },
      {
        page: 'spend_controls',
        requiredPage: 'spend_controls',
        label: 'Spend Controls',
        to: '/spend-controls',
        preload: false,
        icon: Notification03Icon,
      },
      {
        page: 'leaderboard',
        requiredPage: 'leaderboard',
        label: 'Leaderboard',
        to: '/observability/leaderboard',
        preload: false,
        icon: WaterfallUp02Icon,
      },
    ],
  },
  {
    label: 'Observability',
    icon: Notification03Icon,
    items: [
      {
        page: 'agent_harnesses',
        requiredPage: 'agent_harnesses',
        label: 'Agent Harnesses',
        to: '/observability/agent-harnesses',
        preload: false,
        icon: RoboticIcon,
      },
      {
        page: 'agent_sessions',
        requiredPage: 'agent_sessions',
        label: 'Agent Sessions',
        to: '/observability/agent-sessions',
        preload: false,
        icon: RoboticIcon,
      },
      // Shares Usage Costs' page: platform admins see everyone, other users only their own work.
      {
        requiredPage: 'usage_costs',
        label: 'Attribution',
        to: '/observability/attribution',
        preload: false,
        icon: GitCommitIcon,
      },
      {
        page: 'request_logs',
        requiredPage: 'request_logs',
        label: 'Request Logs',
        to: '/observability/request-logs',
        preload: false,
        icon: SearchIcon,
      },
      {
        page: 'batches',
        requiredPage: 'request_logs',
        label: 'Batch Requests',
        to: '/batches',
        icon: TaskDaily01Icon,
      },
      {
        page: 'mcp_invocations',
        requiredPage: 'mcp_invocations',
        label: 'MCP Invocations',
        to: '/observability/mcp-invocations',
        preload: false,
        icon: McpServerIcon,
      },
      {
        requiredPage: 'mcp_invocations',
        platformAdminOnly: true,
        label: 'Guardrails',
        to: '/observability/guardrails',
        preload: false,
        icon: Notification03Icon,
      },
      // Gated on the platform-admin role alone, matching the audit log API.
      {
        platformAdminOnly: true,
        label: 'Audit Log',
        to: '/observability/audit-log',
        icon: Audit01Icon,
      },
    ],
  },
  {
    label: 'Identity',
    icon: UserIcon,
    items: [
      {
        page: 'teams',
        requiredPage: 'teams',
        label: 'Teams',
        to: '/identity/teams',
        icon: UserGroupIcon,
      },
      {
        page: 'users',
        requiredPage: 'users',
        label: 'Users',
        to: '/identity/users',
        icon: UserIcon,
      },
      {
        page: 'service_accounts',
        requiredPage: 'service_accounts',
        label: 'Service Accounts',
        to: '/identity/service-accounts',
        icon: RoboticIcon,
      },
    ],
  },
]

export function normalizeAdminPath(pathname: string) {
  return pathname.replace(/^\/admin(?=\/|$)/, '') || '/'
}

export function getAdminNavSections(pages: AdminPage[], platformAdmin = false) {
  const allowedPages = new Set(pages)
  return adminNavSections
    .map((section) => ({
      ...section,
      items: section.items.filter(
        (item) =>
          (!item.requiredPage || allowedPages.has(item.requiredPage)) &&
          (!item.platformAdminOnly || platformAdmin),
      ),
    }))
    .filter((section) => section.items.length > 0)
}

export function getAdminPagePath(page: AdminPage) {
  return adminNavItems().find((item) => item.page === page)?.to
}

export function getAdminPageForPath(path: string) {
  const currentPath = normalizeAdminPath(path.split(/[?#]/, 1)[0])
  return adminNavItems().find((item) => matchesAdminPath(currentPath, item.to))?.requiredPage
}

export function isPlatformAdminOnlyPath(path: string) {
  const currentPath = normalizeAdminPath(path.split(/[?#]/, 1)[0])
  return adminNavItems().find((item) => matchesAdminPath(currentPath, item.to))?.platformAdminOnly
}

export function canAccessPage(session: AuthSessionView, page: AdminPage) {
  return session.permissions.pages.includes(page)
}

export function getActiveNavSection(
  currentPath: string,
  sections: AdminNavSection[] = adminNavSections,
) {
  return sections.find((section) =>
    section.items.some((item) => matchesAdminPath(currentPath, item.to)),
  )
}

export function getActiveNavItem(
  currentPath: string,
  sections: AdminNavSection[] = adminNavSections,
) {
  return sections
    .flatMap((section) => section.items)
    .find((item) => matchesAdminPath(currentPath, item.to))
}

export function matchesAdminPath(currentPath: string, to: string) {
  const current = stripTrailingSlash(currentPath)
  const target = stripTrailingSlash(to)
  // Exact match, or a deeper subpath (e.g. /mcp stays active on /mcp/servers).
  return current === target || current.startsWith(`${target}/`)
}

export function stripTrailingSlash(path: string) {
  return path.length > 1 ? path.replace(/\/+$/, '') : path
}

function adminNavItems() {
  return adminNavSections.flatMap((section) => section.items)
}
