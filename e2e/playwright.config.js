import { defineConfig, devices } from '@playwright/test'

const PORT = process.env.PORT || 3100
export const ADS_PORT = process.env.ADS_PORT || 3101
export default defineConfig({
  testDir: './tests',
  timeout: 60_000,
  fullyParallel: true,
  // WebKit on the Linux CI runners occasionally never gets a response to a navigation (the request just
  // hangs until the test timeout). Retry there; a test that only passes on retry is reported as flaky.
  retries: process.env.CI ? 2 : 0,
  reporter: [['list'], ['html', { open: 'never', outputFolder: 'report' }]],
  use: { baseURL: `http://localhost:${PORT}`, trace: 'retain-on-failure' },
  webServer: [
    {
      command: `cargo run --release --quiet`,
      cwd: '..',
      url: `http://localhost:${PORT}/healthz`,
      env: {
        PORT: String(PORT), CONTENT_DIR: 'content', CACHE_TTL_SECS: '5', RUST_LOG: 'warn',
        // Example values so /support and the post-footer call to action are covered by axe / layout tests.
        SPONSOR_LINKS: 'Buy Me a Coffee=https://buymeacoffee.com/example,Portaly=https://portaly.cc/example',
        CONTACT_EMAIL: 'hello@example.com', CONTACT_URL: 'https://example.com/contact',
      },
      reuseExistingServer: true,
      timeout: 300_000,
    },
    // Same binary with AdSense configured (fake publisher id), used only by ads.spec.js.
    {
      command: `cargo run --release --quiet`,
      cwd: '..',
      url: `http://localhost:${ADS_PORT}/healthz`,
      env: {
        PORT: String(ADS_PORT), CONTENT_DIR: 'content', CACHE_TTL_SECS: '5', RUST_LOG: 'warn',
        ADSENSE_CLIENT: 'ca-pub-0000000000000000', ADSENSE_SLOT_ARTICLE: '1111111111', ADSENSE_SLOT_LIST: '2222222222',
      },
      reuseExistingServer: true,
      timeout: 300_000,
    },
  ],
  projects: [
    { name: 'chrome-desktop', use: { ...devices['Desktop Chrome'], channel: 'chrome', viewport: { width: 1440, height: 900 } } },
    { name: 'firefox-desktop', use: { ...devices['Desktop Firefox'], viewport: { width: 1440, height: 900 } } },
    { name: 'safari-desktop', use: { ...devices['Desktop Safari'], viewport: { width: 1440, height: 900 } } },
    { name: 'iphone', use: { ...devices['iPhone 15'] } },
    { name: 'ipad', use: { ...devices['iPad Pro 11'] } },
    { name: 'android', use: { ...devices['Pixel 7'] } },
  ],
})
