// What the tests of every editor share: a TMA Cloud of their own, and waiting for a page.
import { expect, test as base } from '@playwright/test';
import { Cloud } from './cloud.mjs';

export { expect };

export const test = base.extend({
  cloud: async ({}, use) => {
    const cloud = await new Cloud().start();
    await use(cloud);
    cloud.stop();
  },
});

/** Waits until the editor has drawn its document. */
export async function ready(page) {
  await expect(page.locator('#status')).toBeHidden({ timeout: 90_000 });
  await page.waitForTimeout(1500);
}

export const save = (page) => page.keyboard.press('ControlOrMeta+s');
