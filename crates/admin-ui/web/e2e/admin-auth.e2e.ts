import { expect, test } from 'playwright/test'

import { ensureAdminSession } from './admin-session'
import { requireEnv } from './env'

const adminEmail = process.env.E2E_ADMIN_EMAIL ?? 'admin@local'
const adminPassword = process.env.E2E_ADMIN_PASSWORD ?? 'admin'
const newPassword = process.env.E2E_ADMIN_NEW_PASSWORD ?? 's3cur3-passw0rd'

test('bootstrap admin must rotate the password before accessing the control plane', async ({
  page,
}) => {
  await page.goto('/admin/api-keys')

  await expect(page).toHaveURL(/\/admin\/login\?redirect=%2Fapi-keys$/)
  await expect(page.getByRole('heading', { name: 'Sign in' })).toBeVisible()

  await page.getByLabel('Email').fill(adminEmail)
  await page.getByLabel('Password', { exact: true }).fill(adminPassword)

  await Promise.all([
    page.waitForURL(/\/admin\/change-password(?:\?|$)/),
    page.getByRole('button', { name: 'Sign in' }).click(),
  ])

  await expect(page.getByText('Change password')).toBeVisible()
  await page.getByLabel('Current password').fill(adminPassword)
  await page.getByLabel(/^New password$/).fill(newPassword)
  await page.getByLabel(/^Confirm new password$/).fill(newPassword)

  await Promise.all([
    page.waitForURL(/\/admin\/api-keys$/),
    page.getByRole('button', { name: 'Update password' }).click(),
  ])

  await expect(page.getByText('Oceans Gateway')).toBeVisible()
  await expect(page.getByText(adminEmail).first()).toBeVisible()

  const sessionPayload = await page.evaluate(async () => {
    const response = await fetch('/api/v1/auth/session')
    return response.json()
  })

  expect(sessionPayload.data.must_change_password).toBe(false)
  expect(sessionPayload.data.user.email).toBe(adminEmail)

  await page.getByRole('button', { name: new RegExp(adminEmail) }).click()
  await Promise.all([
    page.waitForURL(/\/admin\/login$/),
    page.getByRole('menuitem', { name: 'Sign out' }).click(),
  ])

  const signedOutPayload = await page.evaluate(async () => {
    const response = await fetch('/api/v1/auth/session')
    return response.json()
  })
  expect(signedOutPayload.data).toBeNull()

  await page.goto('/admin/api-keys')
  await expect(page).toHaveURL(/\/admin\/login\?redirect=%2Fapi-keys$/)
})

test('the first protected navigation reuses the server-rendered gateway version', async ({
  page,
  request,
  baseURL,
}) => {
  const root = baseURL ?? requireEnv('E2E_BASE_URL')
  await ensureAdminSession(page, request, root)
  const { version } = await (await request.get(`${root}/api/v1/health`)).json()
  const versionLabel = `Oceans v${version}`
  const serverCalls: string[] = []
  page.on('request', (call) => {
    if (new URL(call.url()).pathname.includes('/_serverFn/')) serverCalls.push(call.method())
  })
  const response = await page.goto('/admin/api-keys', { waitUntil: 'networkidle' })
  expect(await response?.text()).toContain(versionLabel)
  await expect(page.getByText(versionLabel, { exact: true })).toBeVisible()

  // Agent Plugins has no loader. Only the session check may call a server function.
  await page.getByRole('link', { name: 'Agent Plugins', exact: true }).click()
  await expect(page.getByRole('heading', { name: 'Agent Plugins' })).toBeVisible()
  await expect(page.getByText(versionLabel, { exact: true })).toBeVisible()
  expect(serverCalls.length).toBeLessThanOrEqual(1)
})
