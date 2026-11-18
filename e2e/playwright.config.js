import { defineConfig, devices } from '@playwright/test'

const PORT = process.env.PORT || 3100
export default defineConfig({
  testDir: './tests',
  timeout: 60_000,
  fullyParallel: true,
  reporter: [['list'], ['html', { open: 'never', outputFolder: 'report' }]],
  use: { baseURL: `http://localhost:${PORT}`, trace: 'retain-on-failure' },
  webServer: {
    command: `cargo run --release --quiet`,
    cwd: '..',
    url: `http://localhost:${PORT}/healthz`,
    env: { PORT: String(PORT), CONTENT_DIR: 'content', CACHE_TTL_SECS: '5', RUST_LOG: 'warn' },
    reuseExistingServer: true,
    timeout: 300_000,
  },
  projects: [
    { name: 'chrome-desktop', use: { ...devices['Desktop Chrome'], channel: 'chrome', viewport: { width: 1440, height: 900 } } },
    { name: 'firefox-desktop', use: { ...devices['Desktop Firefox'], viewport: { width: 1440, height: 900 } } },
    { name: 'safari-desktop', use: { ...devices['Desktop Safari'], viewport: { width: 1440, height: 900 } } },
    { name: 'iphone', use: { ...devices['iPhone 15'] } },
    { name: 'ipad', use: { ...devices['iPad Pro 11'] } },
    { name: 'android', use: { ...devices['Pixel 7'] } },
  ],
})
