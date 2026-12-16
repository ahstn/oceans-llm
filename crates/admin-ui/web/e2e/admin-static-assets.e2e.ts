import { expect, test } from 'playwright/test'

import { requireEnv } from './env'

test('bare root redirects into the admin app', async ({ request, baseURL }) => {
  const root = baseURL ?? requireEnv('E2E_BASE_URL')
  const response = await request.get(root, { maxRedirects: 0 })

  expect(response.status()).toBe(302)
  expect(response.headers().location).toBe('/admin/')
})

test('bare base path redirects to the admin app with a trailing slash', async ({
  request,
  baseURL,
}) => {
  const root = baseURL ?? requireEnv('E2E_BASE_URL')
  const response = await request.get(new URL('/admin?redirect=%2Fapi-keys', root).toString(), {
    maxRedirects: 0,
  })

  expect(response.status()).toBe(302)
  expect(response.headers().location).toBe('/admin/?redirect=%2Fapi-keys')
})

function extractAttribute(tag: string, name: string): string | null {
  const match = tag.match(new RegExp(`\\s${name}=(['"])(.*?)\\1`, 'i'))
  return match?.[2] ?? null
}

function assetUrlsFromHtml(
  html: string,
  root: string,
  selector: 'stylesheet' | 'script',
): Array<URL> {
  const tags =
    selector === 'stylesheet'
      ? Array.from(html.matchAll(/<link\b[^>]*>/gi), (match) => match[0]).filter((tag) =>
          extractAttribute(tag, 'rel')?.toLowerCase().split(/\s+/).includes('stylesheet'),
        )
      : Array.from(html.matchAll(/<script\b[^>]*>/gi), (match) => match[0])

  return tags
    .map((tag) => extractAttribute(tag, selector === 'stylesheet' ? 'href' : 'src'))
    .filter((asset): asset is string => Boolean(asset))
    .map((asset) => new URL(asset, root))
}

test('admin shell serves linked CSS and JavaScript assets through the gateway', async ({
  request,
  baseURL,
}) => {
  const root = baseURL ?? requireEnv('E2E_BASE_URL')
  const shellResponse = await request.get(`${root}/admin`)

  expect(shellResponse.status()).toBe(200)
  expect(shellResponse.headers()['content-type']).toMatch(/^text\/html\b/i)

  const shellHtml = await shellResponse.text()
  const stylesheetUrls = assetUrlsFromHtml(shellHtml, root, 'stylesheet')
  const scriptUrls = assetUrlsFromHtml(shellHtml, root, 'script')

  const stylesheetUrl = stylesheetUrls.find((url) =>
    /^\/admin\/assets\/.*\.css$/.test(url.pathname),
  )
  const scriptUrl = scriptUrls.find((url) => /^\/admin\/assets\/.*\.js$/.test(url.pathname))

  if (!stylesheetUrl || !scriptUrl) {
    throw new Error('expected the admin shell to link built CSS and JavaScript assets')
  }

  const stylesheetResponse = await request.get(stylesheetUrl.href)
  expect(stylesheetResponse.status()).toBe(200)
  expect(stylesheetResponse.headers()['content-type']).toMatch(/^text\/css\b/i)

  const stylesheetBody = await stylesheetResponse.text()
  expect(stylesheetBody).toMatch(/\{[^}]+\}/)
  expect(stylesheetBody).not.toMatch(/<!doctype html|<html\b|Admin sign in/i)

  const scriptResponse = await request.get(scriptUrl.href)
  expect(scriptResponse.status()).toBe(200)
  expect(scriptResponse.headers()['content-type']).toMatch(/^(?:application|text)\/javascript\b/i)

  const scriptBody = await scriptResponse.text()
  expect(scriptBody.trimStart()).not.toMatch(/^(?:<!doctype html|<html\b)/i)
})

test('the UI and gateway serve the same negotiated JavaScript representation', async ({
  request,
  baseURL,
}) => {
  const root = baseURL ?? requireEnv('E2E_BASE_URL')
  const shell = await request.get(`${root}/admin/login`)
  const entry = assetUrlsFromHtml(await shell.text(), root, 'script').find((url) =>
    /^\/admin\/assets\/.*\.js$/.test(url.pathname),
  )
  if (!entry) throw new Error('expected the sign-in page to link the client entry')

  const plain = await request.get(entry.href, { headers: { 'Accept-Encoding': 'identity' } })
  const original = await plain.body()
  for (const origin of [root, `http://127.0.0.1:${requireEnv('E2E_UI_PORT')}`]) {
    const url = new URL(entry.pathname, origin).href
    for (const [accept, encoding] of [
      ['gzip, br', 'br'],
      ['br;q=0.4, gzip;q=0.8', 'gzip'],
      ['br;q=0, gzip;q=0', undefined],
    ] as const) {
      const response = await request.get(url, { headers: { 'Accept-Encoding': accept } })
      expect(response.status()).toBe(200)
      expect(response.headers()['content-encoding']).toBe(encoding)
      expect(response.headers().vary.toLowerCase()).toContain('accept-encoding')
      expect(response.headers()['cache-control']).toContain('immutable')
      expect(response.headers()['content-type']).toMatch(/^(?:application|text)\/javascript\b/i)
      expect((await response.body()).equals(original)).toBe(true)
      if (encoding)
        expect(Number(response.headers()['content-length'])).toBeLessThan(original.length)
    }
    const refused = await request.get(url, { headers: { 'Accept-Encoding': '*;q=0' } })
    expect(refused.status()).toBe(406)
  }
})

test.describe('server-rendered theme', () => {
  test.use({ javaScriptEnabled: false })

  test('the sign-in page has its theme before hydration', async ({ page }) => {
    await page.goto('/admin/login')
    await expect(page.getByRole('heading', { name: 'Sign in' })).toBeVisible()
    await expect(page.locator('body')).toHaveCSS('font-family', /Geist/)
  })
})

test('unauthenticated protected admin routes still require login', async ({ page }) => {
  await page.goto('/admin/api-keys')

  await expect(page).toHaveURL(/\/admin\/login\?redirect=%2Fapi-keys$/)
  await expect(page.getByRole('heading', { name: 'Sign in' })).toBeVisible()
})
