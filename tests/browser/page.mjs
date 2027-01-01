// What the tests of every editor share: a TMA Cloud of their own, and waiting for a page.
import { expect, test as base } from '@playwright/test';
import { Cloud } from './cloud.mjs';

export { expect };

export const test = base.extend({
  cloud: async ({}, use) => {
    const cloud = await new Cloud().start();
    await use(cloud);
    cloud.stop();
    expect(cloud.mistakes, 'TMA Cloud refuses what is not allowed').toEqual([]);
  },
});

/** Waits until the editor has drawn its document. */
export async function ready(page) {
  await expect(page.locator('#editor')).toBeAttached();
  await expect(page.locator('#status')).toBeHidden({ timeout: 90_000 });
  await page.waitForTimeout(1500);
}

/** Waits until the editor has drawn what the last step did: half a second, and longer where a frame takes that long. */
export async function drawn(page) {
  await page.waitForTimeout(500);
  await page.evaluate(async () => {
    for (let frame = 0; frame < 10; frame += 1) await new Promise(requestAnimationFrame);
  });
}

/** Turns AutoSave off for a test that is only about saving by hand: on a slow machine it may come first. */
export const noAutosave = (page) =>
  page.addInitScript(() => {
    if (location.protocol.startsWith('http')) localStorage.setItem('tma-office.autosave', 'off');
  });

const AGENTS = { mac: 'Macintosh; Intel Mac OS X 10_15_7', windows: 'Windows NT 10.0; Win64; x64' };
/** Makes the page take the computer for a Mac or one with Windows; each test browser names another one. */
export const runsOn = (page, system) =>
  page.addInitScript((agent) => {
    Object.defineProperty(Navigator.prototype, 'userAgent', { get: () => agent });
  }, `Mozilla/5.0 (${AGENTS[system]})`);

/** Longer than AutoSave ever waits here: up to half a minute after the one before. */
export const AUTOSAVE = { timeout: 60_000 };

/** Expects that every save named the version the one before it made. */
export const inOrder = (cloud) =>
  expect(cloud.saves.map(({ baseVersion }) => baseVersion)).toEqual(cloud.saves.map((_, before) => before + 1));

/** Saves by hand. */
export const save = (page) => page.keyboard.press('ControlOrMeta+s');

/** Draws nothing until `act` is done, as on a page too slow to draw between two keys. */
export async function inOneFrame(page, act) {
  await page.evaluate(() => {
    const draw = window.requestAnimationFrame;
    const waiting = [];
    window.requestAnimationFrame = (frame) => waiting.push(frame);
    window.drawAgain = () => {
      window.requestAnimationFrame = draw;
      for (const frame of waiting) draw.call(window, frame);
    };
  });
  await page.waitForTimeout(100);
  await act();
  await page.evaluate(() => window.drawAgain());
  await drawn(page);
}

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
  await page.waitForTimeout(500);
  await drawn(page);
}

/** Keeps what the page makes for the computer, for [`downloaded`]. Not every browser finishes a download here. */
export const watchDownloads = (page) =>
  page.addInitScript(() => {
    const make = URL.createObjectURL;
    URL.createObjectURL = (blob) => {
      window.lastMade = blob;
      return make.call(URL, blob);
    };
  });

/** What `act` makes the page download: its name and bytes. */
export async function downloaded(page, act) {
  const download = page.waitForEvent('download');
  await act();
  const name = (await download).suggestedFilename();
  const bytes = await page.evaluate(async () => [...new Uint8Array(await window.lastMade.arrayBuffer())]);
  return { name, bytes: Buffer.from(bytes) };
}

/** Letters of both kinds, in turns. */
export const MIXED = 'Zoë 😀 was 日本 here';
