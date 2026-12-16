// Compare seeded production builds. Each sample gets a fresh HTTP cache.
// Run with mise run //ui:measure-loading -- <gateway-origin> [comparison-origin].
import { chromium } from 'playwright'

const origins = process.argv.slice(2).map((value) => {
  const url = new URL(value)
  if (
    !['http:', 'https:'].includes(url.protocol) ||
    !['localhost', '127.0.0.1', '[::1]'].includes(url.hostname) ||
    url.href !== url.origin + '/'
  ) {
    throw new Error('Supply a loopback HTTP or HTTPS origin for each seeded gateway')
  }
  return url.origin
})
if (!origins.length) throw new Error('Supply at least one gateway origin')

const chartPath = '/admin/observability/usage-costs'
const contextOptions = { viewport: { width: 1440, height: 900 }, ignoreHTTPSErrors: true }
const browser = await chromium.launch()

async function signIn(origin) {
  const context = await browser.newContext(contextOptions)
  try {
    const page = await context.newPage()
    await page.goto(origin + '/admin/login', { waitUntil: 'networkidle' })
    await page.getByLabel('Email').fill('admin@local')
    await page.getByLabel('Password', { exact: true }).fill('admin')
    await page.getByRole('button', { name: 'Sign in', exact: true }).click()
    await page.waitForURL('**/admin/profile')
    return await context.storageState()
  } finally {
    await context.close()
  }
}

async function measure(origin, storageState, entry) {
  const context = await browser.newContext({ ...contextOptions, storageState })
  try {
    const page = await context.newPage()
    const cdp = await context.newCDPSession(page)
    await cdp.send('Network.enable')
    await cdp.send('Network.emulateNetworkConditions', {
      offline: false,
      latency: 150,
      downloadThroughput: 1_310_720,
      uploadThroughput: 655_360,
    })
    await page.addInitScript((path) => {
      function sample() {
        if (
          location.pathname === path &&
          document.querySelector('.recharts-surface')?.getBoundingClientRect().width
        ) {
          performance.mark('usage-chart-visible')
        } else {
          requestAnimationFrame(sample)
        }
      }
      requestAnimationFrame(sample)
    }, chartPath)
    let start = 0
    if (entry === 'navigation') {
      await page.goto(origin + '/admin/models', { waitUntil: 'networkidle' })
      // Record the actual click. Playwright may wait for the link to become actionable.
      await page.evaluate(() =>
        document.addEventListener('click', () => performance.mark('sidebar-click'), {
          capture: true,
          once: true,
        }),
      )
      await page.locator(`a[href="${chartPath}"]`).first().click()
      start = await page.evaluate(() => performance.getEntriesByName('sidebar-click')[0].startTime)
    } else {
      await page.goto(origin + chartPath, { waitUntil: 'load' })
    }
    await page.waitForFunction(() => performance.getEntriesByName('usage-chart-visible').length > 0)
    return await page.evaluate(
      ({ start, entry }) => {
        const navigation = performance.getEntriesByType('navigation')[0]
        const chart = performance.getEntriesByName('usage-chart-visible')[0].startTime
        const end = entry === 'cold' ? navigation.loadEventEnd : chart
        const js = performance
          .getEntriesByType('resource')
          .filter(
            (resource) =>
              new URL(resource.name).pathname.endsWith('.js') &&
              resource.startTime >= start &&
              resource.responseEnd <= end,
          )
        return {
          protocol: navigation.nextHopProtocol,
          ...(entry === 'cold' && { loadMs: Math.round(navigation.loadEventEnd) }),
          chartMs: Math.round(chart - start),
          completedJsRequests: js.length,
          jsTransferKiB: Math.round(
            js.reduce((sum, resource) => sum + resource.transferSize, 0) / 1024,
          ),
        }
      },
      { start, entry },
    )
  } finally {
    await context.close()
  }
}

try {
  const sessions = new Map(
    await Promise.all(origins.map(async (origin) => [origin, await signIn(origin)])),
  )
  for (let round = 1; round <= 3; round++) {
    for (const origin of round % 2 ? origins : origins.toReversed()) {
      // Concurrent samples would compete for the same CPU and invalidate the comparison.
      // oxlint-disable-next-line eslint/no-await-in-loop
      await measureRound(origin, sessions.get(origin), round)
    }
  }
} finally {
  await browser.close()
}

async function measureRound(origin, session, round) {
  const cold = await measure(origin, session, 'cold')
  console.log(JSON.stringify({ origin, round, entry: 'cold', ...cold }))
  const navigation = await measure(origin, session, 'navigation')
  console.log(JSON.stringify({ origin, round, entry: 'navigation', ...navigation }))
}
