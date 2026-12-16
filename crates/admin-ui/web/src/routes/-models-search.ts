const DEFAULT_PAGE = 1
const DEFAULT_PAGE_SIZE = 30

export function normalizeModelsSearch(search: Record<string, unknown>) {
  const page = Number(search.page)
  const pageSize = Number(search.page_size)

  return {
    page: Number.isFinite(page) && page >= 1 ? Math.floor(page) : DEFAULT_PAGE,
    page_size:
      Number.isFinite(pageSize) && pageSize >= 1
        ? Math.min(100, Math.floor(pageSize))
        : DEFAULT_PAGE_SIZE,
    q: typeof search.q === 'string' && search.q.length > 0 ? search.q : undefined,
  }
}
