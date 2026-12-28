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

/** Types all of `text` between two frames, as on a page too slow to draw in between. What is not on an English
 * keyboard comes from an input method, like that of Japanese, an accent key or an emoji panel. */
export async function typeAtOnce(page, text) {
  await page.evaluate(
    (letters) => {
      const field = document.querySelector('canvas + input');
      const tell = (Kind, name, more) => field.dispatchEvent(new Kind(name, { bubbles: true, ...more }));
      for (const data of letters) {
        const composed = data > '~';
        if (composed) tell(CompositionEvent, 'compositionstart');
        field.value += data;
        if (composed) tell(CompositionEvent, 'compositionend', { data });
        tell(InputEvent, 'input', { data, inputType: composed ? 'insertCompositionText' : 'insertText' });
      }
    },
    [...text],
  );
  await page.waitForTimeout(1000);
}

/** Letters of both kinds, in turns. */
export const MIXED = 'Zoë 😀 was 日本 here';
