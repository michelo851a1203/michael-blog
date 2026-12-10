// Automated WCAG 2.2 A/AA checks with axe-core across themes and font sizes.
import { test, expect } from '@playwright/test'
import AxeBuilder from '@axe-core/playwright'
import { PAGES, setPrefs } from './helpers.js'

for (const theme of ['light', 'dark']) {
  for (const font of ['m', 'xl']) {
    test(`axe WCAG 2.2 AA · ${theme} · font ${font}`, async ({ page }) => {
      await setPrefs(page, { theme, font })
      for (const path of PAGES) {
        await page.goto(path)
        const r = await new AxeBuilder({ page })
          .withTags(['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa', 'wcag22aa', 'best-practice'])
          .exclude('.sky')
          .analyze()
        const v = r.violations.map((x) => `${x.id} (${x.impact}): ${x.nodes.slice(0, 3).map((n) => n.target.join(' ')).join(' | ')}`)
        expect.soft(v, `${path}`).toEqual([])
      }
    })
  }
}

test('settings panel open state is also accessible', async ({ page }) => {
  await setPrefs(page, { theme: 'dark' })
  await page.goto('/')
  await expect(page.locator('#settings input[name="theme"][value="dark"]')).toBeChecked() // app.js booted
  await page.locator('summary.settings-toggle').click()
  // Opening the panel can start the labels' colour transitions (Firefox) from the unchecked colours;
  // even the 0.01ms reduced-motion duration only ends on the next frame, so let them finish first.
  await page.waitForFunction(() => document.querySelector('#settings').getAnimations({ subtree: true }).every((a) => a.playState !== 'running'))
  const r = await new AxeBuilder({ page }).withTags(['wcag2a', 'wcag2aa', 'wcag22aa']).include('#settings').analyze()
  expect(r.violations.map((x) => x.id)).toEqual([])
})
