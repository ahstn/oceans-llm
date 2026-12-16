import { getRouteApi, useRouter } from '@tanstack/react-router'

import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card'
import { AccessTab } from './-access-tab'
import { ServersTab } from './-servers-tab'
import { McpHeader } from './-navigation'
import type { McpWorkspaceScope } from './-scope'
import { McpSearch, normalizeMcpSearch } from './-workspace-search'

const Route = getRouteApi('/mcp/')

export function McpWorkspacePage() {
  const data = Route.useLoaderData()
  const search = Route.useSearch()
  const router = useRouter()

  const selectedServerId = search.server_id ?? null
  const scope: McpWorkspaceScope = {
    platformAdmin: data.platformAdmin,
    canPublish: data.canPublish,
    teamId: data.teamId,
    teams: data.platformAdmin ? data.teams : [],
    readOnly: data.readOnly,
  }
  // Access rules are for admins.
  const tab = data.readOnly ? 'servers' : search.tab

  function applySearch(next: Partial<McpSearch>) {
    void router.navigate({ to: '/mcp', search: normalizeMcpSearch({ ...search, ...next }) })
  }

  function handleAddToToolset(toolIds: string[]) {
    void router.navigate({ to: '/mcp/toolsets', search: { tool_ids: toolIds } })
  }

  const workspaceContent =
    tab === 'servers' ? (
      <ServersTab
        servers={data.servers}
        recommended={data.recommended}
        selectedServerId={selectedServerId}
        scope={scope}
        onSelectServer={(serverId) => applySearch({ server_id: serverId ?? undefined })}
        onAddToToolset={handleAddToToolset}
        renderHeader={(actions) => (
          <McpHeader
            current="servers"
            description={
              data.readOnly
                ? 'The MCP servers your access lets you connect to.'
                : 'Manage the connections that bring tools into your gateway.'
            }
            actions={actions}
            showToolsets={data.platformAdmin}
            showAccess={!data.readOnly}
          />
        )}
      />
    ) : (
      <Card className="min-w-0">
        <CardHeader>
          <CardTitle>Access rules</CardTitle>
          <CardDescription>
            Choose which people and accounts can use each tool or group of tools.
          </CardDescription>
        </CardHeader>
        <CardContent className="min-w-0">
          {tab === 'access' ? (
            <AccessTab
              grants={data.grants}
              tagRules={data.tagRules}
              servers={data.servers}
              toolsets={data.toolsets}
              subjects={{
                apiKeys: data.apiKeys,
                users: data.users,
                serviceAccounts: data.serviceAccounts,
                teams: data.teams,
              }}
              scope={scope}
            />
          ) : null}
        </CardContent>
      </Card>
    )

  return (
    <div className="flex min-w-0 flex-1 flex-col gap-6">
      {tab === 'access' ? (
        <McpHeader
          current="access"
          description={
            data.platformAdmin
              ? 'Manage who can use your MCP tools and tool sets.'
              : "Manage who in your team can use your team's MCP tools."
          }
          showToolsets={data.platformAdmin}
          showAccess={!data.readOnly}
        />
      ) : null}
      {workspaceContent}
    </div>
  )
}
