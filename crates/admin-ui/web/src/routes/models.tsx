import { createFileRoute } from '@tanstack/react-router'
import { getModels } from '@/server/admin-data.functions'
import { normalizeModelsSearch } from './-models-search'
import { ModelsPage } from './-models-page'

export const Route = createFileRoute('/models')({
  validateSearch: (search: Record<string, unknown>) => normalizeModelsSearch(search),
  loaderDeps: ({ search }) => search,
  loader: ({ deps }) => getModels({ data: { ...deps, include_aliases: false } }),
  component: ModelsPage,
})
