import { createFileRoute } from '@tanstack/react-router'
import { NoAccessPage } from './-no-access-page'

export const Route = createFileRoute('/no-access')({
  component: NoAccessPage,
})
