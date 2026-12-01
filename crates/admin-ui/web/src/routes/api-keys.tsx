import { createFileRoute } from '@tanstack/react-router'
import { getApiKeys } from '@/server/admin-data.functions'
import { validateApiKeysSearch } from './api-keys/-use-api-keys-page'
import { ApiKeysPage } from './api-keys/-page'

export const Route = createFileRoute('/api-keys')({
  validateSearch: validateApiKeysSearch,
  loader: () => getApiKeys(),
  component: ApiKeysPage,
})
