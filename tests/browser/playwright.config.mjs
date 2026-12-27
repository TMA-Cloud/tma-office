import { defineConfig, devices } from '@playwright/test';

// Emulating a dense screen tells the page its density but measures the canvas without it, which a real
// phone never does: the editor would come out several times too large.
const phone = (name) => ({ use: { ...devices[name], deviceScaleFactor: 1 }, grep: /@phone/ });

export default defineConfig({
  testMatch: '*.spec.mjs',
  // The first page of each browser compiles the whole editor.
  timeout: 120_000,
  expect: { timeout: 30_000 },
  // Each page draws on the processor here, so more at once only slow each other down.
  workers: process.env.CI ? 2 : 3,
  fullyParallel: true,
  forbidOnly: Boolean(process.env.CI),
  reporter: [['list']],
  use: { screenshot: 'only-on-failure', trace: 'retain-on-failure' },
  projects: [
    { name: 'chromium', use: devices['Desktop Chrome'] },
    // Without a window Firefox has no WebGL on Linux, so it needs a screen: `xvfb-run -a npm test`.
    { name: 'firefox', use: { ...devices['Desktop Firefox'], headless: false } },
    { name: 'webkit', use: devices['Desktop Safari'] },
    { name: 'android', ...phone('Pixel 7') },
    { name: 'iphone', ...phone('iPhone 15') },
  ],
});
