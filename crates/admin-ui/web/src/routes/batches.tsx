import { createFileRoute } from '@tanstack/react-router'
import { getBatches } from '@/server/admin-data.functions'
import { normalizeBatchSearch } from './batches/-search'
import { BatchesPage } from './batches/-page'

export const Route = createFileRoute('/batches')({
  validateSearch: (search: Record<string, unknown>) => normalizeBatchSearch(search),
  loaderDeps: ({ search }) => search,
  loader: ({ deps }) => getBatches({ data: deps }),
  component: BatchesPage,
})
