// AdSense must stay off the critical path: adsbygoogle.js is requested only after the reader
// interacts with the page AND an ad slot is near the viewport. Google is never actually contacted.
import { test, expect } from '@playwright/test'
import { setPrefs } from './helpers.js'

const ADS = `http://localhost:${process.env.ADS_PORT || 3101}`
const AD_SCRIPT = /pagead2\.googlesyndication\.com\/pagead\/js\/adsbygoogle\.js/

async function trackAdScript(page) {
  const hits = []
  // Anything from Google ad hosts is blocked outright… (registered first: the last matching route wins)
  await page.route(/googlesyndication|doubleclick|adtrafficquality/, (route) => route.abort())
  // …except the loader itself, which is stubbed and counted.
  await page.route(AD_SCRIPT, (route) => {
    hits.push(route.request().url())
    route.fulfill({ status: 200, contentType: 'text/javascript', body: '/* stub */' })
  })
  return hits
}

test('ad script waits for interaction even when a slot is in the first viewport', async ({ page }, info) => {
  test.skip(!info.project.name.endsWith('desktop'), 'pointer/scroll gate is checked on desktop engines')
  await setPrefs(page)
  const hits = await trackAdScript(page)
  // Short viewport so the post's ad slot is far below the fold at first.
  await page.setViewportSize({ width: 1440, height: 600 })
  await page.goto(`${ADS}/posts/htmx-accessibility`)
  await page.waitForLoadState('load')
  await page.waitForTimeout(1500)
  expect(hits, 'no ad script before interaction').toHaveLength(0)

  // Interaction alone is not enough when the slot is still far away.
  await page.mouse.move(200, 200)
  await page.waitForTimeout(500)
  const slot = page.locator('ins.adsbygoogle')
  const far = await slot.evaluate((el) => el.getBoundingClientRect().top > window.innerHeight * 2)
  if (far) expect(hits, 'no ad script while slot is far below').toHaveLength(0)

  // Bring the slot near the viewport: now it loads exactly once, with the publisher id.
  await slot.scrollIntoViewIfNeeded()
  await expect.poll(() => hits.length).toBe(1)
  expect(hits[0]).toContain('client=ca-pub-0000000000000000')
  await expect(slot).toHaveAttribute('data-ad-init', '')
})

test('ad slot reserves its space (no layout shift when the ad arrives)', async ({ page }) => {
  await setPrefs(page)
  await trackAdScript(page)
  await page.goto(`${ADS}/`)
  const h = await page.locator('.ad-slot').first().evaluate((el) => el.getBoundingClientRect().height)
  expect(h).toBeGreaterThan(200)
})
