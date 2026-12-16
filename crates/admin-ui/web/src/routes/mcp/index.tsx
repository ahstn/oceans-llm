import { createFileRoute, redirect } from '@tanstack/react-router'
import { isPlatformAdminSession } from '@/routes/-auth-routing'
import {
  getApiKeys,
  getMcpGrants,
  getMcpServers,
  getMcpToolsets,
  getRecommendedMcpServers,
  getTeamDirectory,
  getUsers,
} from '@/server/admin-data.functions'
import type { AdminTeamOption, ApiKeyOwnerUserView, AuthSessionView } from '@/types/api'
import { getMcpTagRules } from '@/server/mcp-policy-data.functions'
import { normalizeToolsetsSearch } from './-search'
import { normalizeMcpSearch } from './-workspace-search'
import { McpWorkspacePage } from './-page'

export const Route = createFileRoute('/mcp/')({
  validateSearch: (search: Record<string, unknown>) => normalizeMcpSearch(search),
  beforeLoad: ({ search }) => {
    if (search.tab === 'toolsets') {
      throw redirect({ to: '/mcp/toolsets', search: normalizeToolsetsSearch(search) })
    }
  },
  loader: async ({ context }) => {
    const platformAdmin = isPlatformAdminSession(context.session)
    // Users who are not admins see, read-only, the servers they can connect to.
    if (!platformAdmin && context.session?.permissions.group !== 'team_admins') {
      const servers = await getMcpServers({ data: { include_disabled: false } })
      return {
        platformAdmin,
        readOnly: true,
        canPublish: false,
        teamId: context.session?.team_id ?? null,
        servers: servers.data.items,
        recommended: [],
        toolsets: [],
        grants: [],
        tagRules: [],
        apiKeys: [],
        users: [],
        serviceAccounts: [],
        teams: [],
      }
    }
    const [servers, recommended, toolsets, grants, tagRules, apiKeys, directory] =
      await Promise.all([
        getMcpServers({ data: { include_disabled: true } }),
        getRecommendedMcpServers(),
        // Tool sets, tag rules and the full identity list are platform-admin only.
        platformAdmin ? getMcpToolsets({ data: { include_disabled: true } }) : null,
        getMcpGrants(),
        platformAdmin ? getMcpTagRules() : null,
        getApiKeys(),
        platformAdmin ? getUsers().then(toPlatformDirectory) : loadTeamDirectory(context.session),
      ])
    return {
      platformAdmin,
      readOnly: false,
      canPublish: servers.data.can_publish_to_organisation,
      teamId: platformAdmin ? null : (context.session?.team_id ?? null),
      servers: servers.data.items,
      recommended: recommended.data.items,
      toolsets: toolsets?.data.items ?? [],
      grants: grants.data.items,
      tagRules: tagRules?.data.items ?? [],
      apiKeys: apiKeys.data.items,
      users: directory.users ?? apiKeys.data.users,
      serviceAccounts: apiKeys.data.service_accounts,
      teams: directory.teams,
    }
  },
  component: McpWorkspacePage,
})

type McpSubjectDirectory = {
  teams: AdminTeamOption[]
  /** `undefined` falls back to the owners the API keys payload lists. */
  users?: ApiKeyOwnerUserView[]
}

function toPlatformDirectory(identity: Awaited<ReturnType<typeof getUsers>>): McpSubjectDirectory {
  return { teams: identity.data.teams }
}

/** A team admin grants only to their own team and its members. */
async function loadTeamDirectory(
  session: AuthSessionView | null | undefined,
): Promise<McpSubjectDirectory> {
  const response = await getTeamDirectory()
  const team = response.data.teams.find((entry) => entry.id === session?.team_id)
  if (!team) return { teams: [], users: [] }
  return {
    teams: [{ id: team.id, name: team.name }],
    users: team.members.map((member) => ({
      id: member.id,
      name: member.name,
      email: member.email,
    })),
  }
}
