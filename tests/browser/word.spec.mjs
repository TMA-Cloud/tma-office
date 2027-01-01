import { readFileSync } from 'node:fs';
import { boldOf, docx, rich, textOf } from './docx.mjs';
import {
  AUTOSAVE,
  drawn,
  expect,
  inOneFrame,
  MIXED,
  noAutosave,
  ready,
  runsOn,
  save,
  test,
  typeAtOnce,
} from './page.mjs';

test.beforeEach(({ cloud }) => {
  cloud.add('letter', 'Letter.docx', docx('The first line of the letter', 'and the second one'));
});

/** Opens the editor and puts the cursor in the first line. */
async function edit(page, cloud, id = 'letter') {
  await page.goto(`${cloud.url}/office/word/edit/?file=${id}`);
  await ready(page);
  // The document is drawn on a canvas, so the click goes to where the text is.
  const { width, height } = page.viewportSize();
  await page.mouse.click(width / 2, height * 0.6);
}

const lastText = (cloud) => (cloud.saves.length ? textOf(cloud.saves.at(-1).bytes).join('\n') : '');

test('a document can be read and searched, but not changed @phone', async ({ page, cloud }) => {
  await page.goto(`${cloud.url}/office/word/view/?file=letter`);
  const line = page.getByText('The first line of the letter');
  await expect(line).toBeAttached({ timeout: 90_000 });
  await expect(page.locator('#name')).toHaveText('Letter.docx');
  const drawn = await page
    .locator('#pages canvas')
    .first()
    .evaluate((canvas) => {
      const { width, height } = canvas;
      const copy = Object.assign(document.createElement('canvas'), { width, height }).getContext('2d');
      copy.drawImage(canvas, 0, 0);
      return copy.getImageData(0, 0, width, height).data.some((v, i) => i % 4 === 0 && v < 100);
    });
  expect(drawn, 'the page has dark letters on it').toBe(true);

  await page.locator('#find').click();
  await page.locator('#words').fill('LINE of');
  await expect(page.locator('#count')).toHaveText('1 of 1');
  expect(cloud.saves).toEqual([]);
  expect(cloud.files.get('letter').lock, 'reading locks nothing').toBeNull();
});

test('a doc file, which nothing here writes, is shown by the viewer', async ({ page, cloud }) => {
  cloud.add('old', 'Old.doc', readFileSync('old/old.doc'));
  await page.goto(`${cloud.url}/office/word/edit/?file=old`);
  await expect(page).toHaveURL(/word\/view/, { timeout: 90_000 });
  await expect(page.getByText('An old letter')).toBeAttached({ timeout: 90_000 });
  expect(cloud.files.get('old').lock).toBeNull();
});

test('a document with a password says so', async ({ page, cloud }) => {
  cloud.add('locked', 'Locked.docx', readFileSync('old/password.docx'));
  await page.goto(`${cloud.url}/office/word/edit/?file=locked`);
  await expect(page.locator('#status')).toHaveText(
    'This document has a password. Download it to open it on your computer.',
    { timeout: 90_000 },
  );
});

test('pages are as sharp as the screen', async ({ page, cloud, browserName }) => {
  test.skip(browserName !== 'chromium', 'only its tests can change the screen of an open page');
  await page.addInitScript(() => {
    const ask = window.matchMedia;
    window.matchMedia = (query) => (window.asked = ask.call(window, query));
  });
  await page.goto(`${cloud.url}/office/word/view/?file=letter`);
  const canvas = page.locator('#pages canvas').first();
  await expect(canvas).toBeAttached({ timeout: 90_000 });
  const sharpness = () => canvas.evaluate((c) => c.width / c.clientWidth);
  expect(await sharpness()).toBeCloseTo(1, 1);
  const { width, height } = page.viewportSize();
  const session = await page.context().newCDPSession(page);
  for (const deviceScaleFactor of [2, 3]) {
    await session.send('Emulation.setDeviceMetricsOverride', { width, height, deviceScaleFactor, mobile: false });
    // With a real screen the browser tells of it by itself.
    await page.evaluate(() => window.asked.dispatchEvent(new Event('change')));
    await expect.poll(sharpness).toBeCloseTo(deviceScaleFactor, 1);
  }
});

test('copied and found text is what the page shows', async ({ page, cloud }) => {
  cloud.add('rich', 'Rich.docx', rich());
  await page.addInitScript(() => {
    document.addEventListener('copy', (event) => {
      window.copied = event.clipboardData.getData('text/plain');
    });
  });
  await page.goto(`${cloud.url}/office/word/view/?file=rich`);
  await expect(page.locator('#pages canvas').first()).toBeAttached({ timeout: 90_000 });
  await page.locator('#find').click();
  await page.locator('#words').fill('figure 1: it\'s "cooperative"');
  await expect(page.locator('#count')).toHaveText('1 of 1');
  await page.keyboard.press('Escape');

  await page.evaluate(() => getSelection().selectAllChildren(document.querySelector('#pages')));
  await page.keyboard.press('ControlOrMeta+c');
  const copied = await page.evaluate(() => window.copied);
  expect(copied).toContain('Figure 1: it’s “cooperative” costs1 rise');
  // Each cell in one piece, though its lines take turns with the other's on every page.
  const cells = copied.split(/[\n\t]/).filter((line) => /^(left|right)0 /.test(line));
  expect(cells.map((line) => line.trim().split(' ').length)).toEqual([900, 900]);
});

test('typed words are saved over the version that was opened', async ({ page, cloud }) => {
  await noAutosave(page);
  await edit(page, cloud);
  await page.keyboard.type('Typed here. ');
  await save(page);
  await expect(page.locator('#notice')).toContainText('Saved to TMA Cloud');
  expect(cloud.saves).toHaveLength(1);
  expect(cloud.saves[0].baseVersion).toBe(1);
  expect(lastText(cloud)).toContain('Typed here.');
  expect(lastText(cloud), 'nothing else changed').toContain('and the second one');

  // The next save names the version this one made.
  await page.keyboard.type('More. ');
  await save(page);
  await expect.poll(() => cloud.saves.length).toBe(2);
  expect(cloud.saves[1].baseVersion).toBe(2);
});

test('letters that come faster than the page draws keep their order', async ({ page, cloud }) => {
  await edit(page, cloud);
  await typeAtOnce(page, MIXED);
  await expect.poll(() => lastText(cloud), AUTOSAVE).toContain(MIXED);
});

test('a shortcut acts before the keys pressed after it', async ({ page, cloud }) => {
  await edit(page, cloud);
  await inOneFrame(page, async () => {
    await page.keyboard.type('plain ');
    await page.keyboard.press('ControlOrMeta+b');
    await page.keyboard.type('strong');
    await page.keyboard.press('ControlOrMeta+b');
    await page.keyboard.type(' again');
  });
  await save(page);
  await expect.poll(() => lastText(cloud)).toContain('plain strong again');
  expect(boldOf(cloud.saves.at(-1).bytes)).toBe('strong');
});

test('so does one with Alt or an F-key', async ({ page, cloud }) => {
  // On a Mac, Option with a letter types.
  await runsOn(page, 'windows');
  await edit(page, cloud);
  await inOneFrame(page, async () => {
    // Alt+X turns the code before it into its character, and F8 selects the word.
    await page.keyboard.type(' 2014');
    await page.keyboard.press('Alt+x');
    await page.keyboard.type(' one two');
    await page.keyboard.press('Alt+Backspace');
    await page.keyboard.type('six');
    await page.keyboard.press('F8');
    await page.keyboard.type('ten');
  });
  await save(page);
  await expect.poll(() => lastText(cloud)).toContain('— one ten');
});

test('what is typed after Alt+Q goes to the search box', async ({ page, cloud }) => {
  await runsOn(page, 'windows');
  await noAutosave(page);
  await edit(page, cloud);
  await inOneFrame(page, async () => {
    await page.keyboard.press('Alt+q');
    await page.keyboard.type('bold');
  });
  await page.keyboard.press('Enter');
  await drawn(page);
  await page.keyboard.type('strong');
  await drawn(page);
  await save(page);
  await expect.poll(() => cloud.saves.length).toBe(1);
  expect(boldOf(cloud.saves[0].bytes)).toBe('strong');
});

test('the browser leaves the shortcuts of the editor to it', async ({ page, cloud }) => {
  await edit(page, cloud);
  await page.evaluate(() => {
    window.pressed = [];
    window.addEventListener('keydown', (e) => window.pressed.push(e), true);
  });
  for (const key of ['l', 'e', 'u', 'd', 'f', 'c', 'v', 'r']) await page.keyboard.press(`ControlOrMeta+${key}`);
  const kept = await page.evaluate(() => window.pressed.filter((e) => e.defaultPrevented).map((e) => e.key));
  expect(kept.join('')).toBe('leudf');
});

test.describe('on a Mac', () => {
  test.beforeEach(({ page }) => runsOn(page, 'mac'));
  /** Sends one key as a Mac does; Safari says nothing of a key that goes up while Cmd is down. */
  const tell = (page, kind, key, code, held = {}) =>
    page.evaluate(
      ([name, init]) => document.querySelector('canvas + input').dispatchEvent(new KeyboardEvent(name, init)),
      [kind, { key, code, keyCode: code.charCodeAt(3), bubbles: true, cancelable: true, ...held }],
    );

  test('Option types its characters', async ({ page, cloud }) => {
    await edit(page, cloud);
    for (const [character, code] of [
      ['©', 'KeyG'],
      ['œ', 'KeyQ'],
      ['@', 'KeyL'],
    ]) {
      await tell(page, 'keydown', 'Alt', 'AltLeft', { altKey: true });
      await tell(page, 'keydown', character, code, { altKey: true });
      await drawn(page);
      await page.evaluate((data) => {
        const field = document.querySelector('canvas + input');
        field.value += data;
        field.dispatchEvent(new InputEvent('input', { data, inputType: 'insertText', bubbles: true }));
      }, character);
      await tell(page, 'keyup', character, code, { altKey: true });
      await tell(page, 'keyup', 'Alt', 'AltLeft');
      await drawn(page);
    }
    await save(page);
    await expect.poll(() => lastText(cloud)).toContain('©œ@');
  });

  test('a shortcut pressed twice at once works twice', async ({ page, cloud }) => {
    await edit(page, cloud);
    const bold = async () => {
      await tell(page, 'keydown', 'Meta', 'MetaLeft', { metaKey: true });
      await tell(page, 'keydown', 'b', 'KeyB', { metaKey: true });
      await tell(page, 'keyup', 'Meta', 'MetaLeft');
    };
    await inOneFrame(page, async () => {
      await bold();
      await page.keyboard.type('strong');
      await bold();
      await page.keyboard.type(' again');
    });
    await tell(page, 'keydown', 's', 'KeyS', { metaKey: true });
    await expect.poll(() => lastText(cloud)).toContain('strong again');
    expect(boldOf(cloud.saves.at(-1).bytes)).toBe('strong');
  });
});

test('copied and cut words keep their formatting', async ({ page, context, browserName, cloud }) => {
  // Only Chromium lets a test read the clipboard.
  test.skip(browserName !== 'chromium', 'the clipboard can only be read in Chromium');
  await context.grantPermissions(['clipboard-read', 'clipboard-write'], { origin: cloud.url });
  await edit(page, cloud);
  const clipboard = () =>
    page.evaluate(async () => {
      const [item] = await navigator.clipboard.read();
      const read = async (type) => (item.types.includes(type) ? (await item.getType(type)).text() : '');
      return { text: await read('text/plain'), html: await read('text/html') };
    });
  await page.keyboard.press('ControlOrMeta+b');
  await page.keyboard.type('Strong');
  await drawn(page);
  for (let letter = 0; letter < 'Strong'.length; letter += 1) await page.keyboard.press('Shift+ArrowLeft');
  for (const key of ['c', 'x']) {
    await page.evaluate(() => navigator.clipboard.writeText(''));
    await drawn(page);
    await page.keyboard.press(`ControlOrMeta+${key}`);
    // A read fails while the browser is still writing.
    await expect(async () => {
      const { text, html } = await clipboard();
      expect(text.trim()).toBe('Strong');
      expect(html).toMatch(/<(b|strong)>Strong</);
    }).toPass({ timeout: 15_000 });
  }
});

test('a pause in typing saves by itself', async ({ page, cloud }) => {
  await edit(page, cloud);
  await page.keyboard.type('Nobody asked. ');
  await expect.poll(() => lastText(cloud), AUTOSAVE).toContain('Nobody asked.');
});

test('a second window of the same person can only read', async ({ page, context, cloud }) => {
  await edit(page, cloud);
  const second = await context.newPage();
  await second.goto(`${cloud.url}/office/word/edit/?file=letter`);
  await expect(second).toHaveURL(/word\/view/, { timeout: 90_000 });
  await expect(second.locator('#reason')).toContainText('You are editing this document in another window');
  await second.close();
  await page.waitForTimeout(1000);
  expect(cloud.files.get('letter').lock, 'and leaves the first its lock').not.toBeNull();
});

test('someone who lost the lock keeps the changes in a new file', async ({ page, cloud }) => {
  await edit(page, cloud);
  const letter = cloud.files.get('letter');
  cloud.takeOver('letter');
  await page.keyboard.type('Mine. ');
  await save(page);
  await expect(page.locator('#notice')).toContainText('Not saved. Sam is editing this file.');
  expect(cloud.saves).toEqual([]);
  await page.getByRole('button', { name: 'Save as a new file' }).click();
  const name = page.getByRole('dialog').getByRole('textbox');
  await name.fill('My letter');
  await name.press('Enter');
  await expect(page.locator('#notice')).toContainText('Saved to TMA Cloud as My letter.docx');
  expect(lastText(cloud)).toContain('Mine.');
  expect(textOf(letter.bytes)[0], 'the document itself is as it was').toBe('The first line of the letter');
  expect(letter.lock.name, "and Sam's lock too").toBe('Sam');
});

test('a phone types into the document @phone', async ({ page, cloud, isMobile }) => {
  test.skip(!isMobile, 'typing with a keyboard has its own tests');
  await edit(page, cloud);
  const { width, height } = page.viewportSize();
  await page.touchscreen.tap(width / 2, height * 0.6);
  // The keyboard takes a moment to come up; nobody types before it has.
  await page.waitForTimeout(1000);
  await page.keyboard.type('From a phone. ');
  await expect.poll(() => lastText(cloud), AUTOSAVE).toContain('From a phone.');
});
