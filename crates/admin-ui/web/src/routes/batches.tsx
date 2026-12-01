import { createFileRoute } from '@tanstack/react-router'
import { isPlatformAdminSession } from '@/routes/-auth-routing'
import { getBatches, getServiceAccounts, getUsers } from '@/server/admin-data.functions'
import { normalizeBatchSearch } from './batches/-search'
import { BatchesPage } from './batches/-page'

export const Route = createFileRoute('/batches')({
  validateSearch: (search: Record<string, unknown>) => normalizeBatchSearch(search),
  loaderDeps: ({ search }) => search,
  loader: async ({ context, deps }) => {
    const canFilterAcrossUsers = isPlatformAdminSession(context.session)
    const [batchPage, users, serviceAccounts] = await Promise.all([
      getBatches({ data: deps }),
      canFilterAcrossUsers ? getUsers() : null,
      canFilterAcrossUsers ? getServiceAccounts() : null,
    ])
    return {
      batchPage,
      users: users?.data.users ?? [],
      serviceAccounts: serviceAccounts?.data.service_accounts ?? [],
    }
  },
  component: BatchesPage,
})
