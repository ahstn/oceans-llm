import { createFileRoute } from '@tanstack/react-router'

import { isPlatformAdminSession } from './-auth-routing'
import { loadSpendControls } from './spend-controls/-budget-model'
import { SpendControlsPage } from './spend-controls/-page'

export const Route = createFileRoute('/spend-controls')({
  loader: ({ context }) => loadSpendControls(isPlatformAdminSession(context.session)),
  component: SpendControlsPage,
})
