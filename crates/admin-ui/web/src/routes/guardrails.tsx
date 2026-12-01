import { createFileRoute } from '@tanstack/react-router'
import { getGuardrailPolicyView } from '@/server/admin-data.functions'
import { GuardrailSettingsPage } from './-guardrails-page'

export const Route = createFileRoute('/guardrails')({
  loader: async () => ({ policies: (await getGuardrailPolicyView()).data }),
  component: GuardrailSettingsPage,
})
