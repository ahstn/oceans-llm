import { createFileRoute, type SearchSchemaInput } from '@tanstack/react-router'
import { isPlatformAdminSession } from '@/routes/-auth-routing'
import { getUserDirectory, getUsers } from '@/server/admin-data.functions'
import { normalizeUserSearch, type UserDetailsSection } from '@/routes/identity/-users/users-search'
import { UsersPage } from './-users/page'

export const Route = createFileRoute('/identity/users')({
  validateSearch: (
    search: { user_id?: string; user_section?: UserDetailsSection } & SearchSchemaInput,
  ) => normalizeUserSearch(search),
  loader: ({ context }) =>
    isPlatformAdminSession(context.session) ? getUsers() : getUserDirectory(),
  component: UsersPage,
})
