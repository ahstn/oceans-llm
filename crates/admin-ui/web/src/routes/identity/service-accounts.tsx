import { createFileRoute } from '@tanstack/react-router'
import { getApiKeys, getServiceAccounts } from '@/server/admin-data.functions'
import { ServiceAccountsPage } from './-service-accounts-page'

export const Route = createFileRoute('/identity/service-accounts')({
  loader: async ({ context }) => {
    const [serviceAccounts, apiKeys] = await Promise.all([
      getServiceAccounts(),
      context.session?.permissions.group === 'users' ? null : getApiKeys(),
    ])

    return {
      serviceAccounts: serviceAccounts.data.service_accounts,
      apiKeys: apiKeys?.data.items ?? [],
    }
  },
  component: ServiceAccountsPage,
})
