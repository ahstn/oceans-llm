import { createFileRoute } from '@tanstack/react-router'
import { getSkill } from '@/server/skills-data.functions'
import { SkillsErrorPage } from './-error'
import { SkillDetailPage } from './-skill-page'

export const Route = createFileRoute('/skills/$id')({
  validateSearch: (search: Record<string, unknown>): { version?: number } => ({
    version:
      typeof search.version === 'number' &&
      Number.isSafeInteger(search.version) &&
      search.version > 0
        ? search.version
        : undefined,
  }),
  loaderDeps: ({ search }) => search,
  loader: ({ params, deps }) => getSkill({ data: { id: params.id, version: deps.version } }),
  component: SkillDetailPage,
  errorComponent: SkillsErrorPage,
})
