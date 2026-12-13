import {
  Frame,
  FrameDescription,
  FrameHeader,
  FramePanel,
  FrameTitle,
} from '@/components/reui/frame'
import { AdminTableHeader } from '@/components/shared/admin-table-header'
import { INNER_PANEL } from '@/components/shared/inner-panel'
import { Badge } from '@/components/ui/badge'
import { Table, TableBody, TableCell, TableRow } from '@/components/ui/table'
import { cn } from '@/lib/utils'

import type { PolicyScope } from '../decision-meta'
import { scopeLabel, streamRelease } from './model'

/**
 * When each model scope's streamed output reaches the client, as the gateway reports it for the
 * deployed gateway.yaml. Drafts never change it, so it says what clients see right now.
 */
export function StreamReleaseTable({ scopes }: { scopes: PolicyScope[] }) {
  // MCP servers do not stream model output, so the gateway reports no release for them.
  const rows = scopes.flatMap((scope) =>
    scope.policy.stream_release
      ? [{ scope, release: streamRelease(scope.policy.stream_release) }]
      : [],
  )
  return (
    <Frame spacing="default" className="min-w-0">
      <FrameHeader className="flex flex-col gap-0.5">
        <FrameTitle>Streamed output</FrameTitle>
        <FrameDescription>
          When clients receive streamed responses under the deployed gateway.yaml. Drafts on this
          page do not change it.
        </FrameDescription>
      </FrameHeader>
      <FramePanel className={cn(INNER_PANEL, 'min-w-0 p-0')}>
        <Table aria-label="Streamed output by scope">
          <AdminTableHeader columns={['Scope', 'Release', 'What clients see']} />
          <TableBody>
            {rows.map(({ scope, release }) => (
              <TableRow key={scope.key}>
                <TableCell className="px-3 py-2">
                  <div className="flex flex-col">
                    <span className={cn(scope.kind === 'model' && 'font-mono text-xs')}>
                      {scopeLabel(scope)}
                    </span>
                    {scope.kind === 'global' ? (
                      <span className="text-muted-foreground text-xs">
                        Model routes without an override
                      </span>
                    ) : null}
                  </div>
                </TableCell>
                <TableCell className="px-3 py-2">
                  <Badge variant={release.variant}>{release.label}</Badge>
                </TableCell>
                <TableCell className="text-muted-foreground px-3 py-2 text-xs whitespace-normal">
                  {release.description}
                </TableCell>
              </TableRow>
            ))}
          </TableBody>
        </Table>
      </FramePanel>
    </Frame>
  )
}
