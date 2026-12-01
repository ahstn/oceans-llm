import { createFileRoute, type SearchSchemaInput } from '@tanstack/react-router'
import {
  normalizeReviewAgentSearch,
  type RepoDetailsSection,
} from '@/routes/-review-agent/review-agent-meta'
import { getReviewAgentOverview } from '@/server/admin-data.functions'
import { ReviewAgentPage } from './-review-agent/page'

export const Route = createFileRoute('/review-agent')({
  validateSearch: (
    search: { repo_id?: string; repo_section?: RepoDetailsSection } & SearchSchemaInput,
  ) => normalizeReviewAgentSearch(search),
  loader: () => getReviewAgentOverview(),
  component: ReviewAgentPage,
})
