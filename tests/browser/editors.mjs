// How a test uses each editor: open a document, change it, and look for the change in what was saved.
import { inflateSync } from 'node:zlib';
import { docx, textOf } from './docx.mjs';
import { drawn, ready, typeAtOnce } from './page.mjs';
import { pdf } from './pdf.mjs';
import { pptx, slideText } from './pptx.mjs';
import { cellsOf, xlsx } from './xlsx.mjs';

async function go(page, cloud, path, id) {
  await page.goto(`${cloud.url}/office/${path}/?file=${id}`);
  await ready(page);
}

/** The middle of the document, below the bars. */
const middle = (page, x = 0.5, y = 0.6) => {
  const { width, height } = page.viewportSize();
  return [width * x, height * y];
};

/** Puts a sticky note on the page, by PdfCraft's own search for its tools. */
export async function addNote(page, text) {
  await page.keyboard.press('ControlOrMeta+k');
  await drawn(page);
  await page.keyboard.type('sticky note');
  await drawn(page);
  await page.keyboard.press('Enter');
  await drawn(page);
  const [x, y] = middle(page, 0.5, 0.5);
  await page.mouse.click(x, y);
  await drawn(page);
  await typeAtOnce(page, text);
  await drawn(page);
  // "Post", below the text.
  await page.mouse.click(x + 37, y + 137);
  await drawn(page);
}

/** What is packed in a PDF, unpacked. */
export function streams(bytes) {
  const file = bytes.toString('latin1');
  const parts = [...file.matchAll(/stream\r?\n(.*?)endstream/gs)].map(([, inside]) => {
    try {
      return inflateSync(Buffer.from(inside, 'latin1')).toString('latin1');
    } catch {
      return inside;
    }
  });
  return parts.join('\n');
}

/** Text in a PDF is UTF-16 in hexadecimal or as bytes, or plain; and a rewritten file has it packed. */
function holds(bytes, text) {
  const all = bytes.toString('latin1') + streams(bytes);
  const utf16 = Buffer.from(text, 'utf16le').swap16();
  return (
    [utf16.toString('latin1'), text].some((form) => all.includes(form)) ||
    all.toLowerCase().includes(utf16.toString('hex'))
  );
}

/** Opens a file from this computer beside the document. */
async function openBeside(page, name, buffer) {
  const asked = page.waitForEvent('filechooser');
  await page.keyboard.press('ControlOrMeta+o');
  await (await asked).setFiles({ name, mimeType: 'application/octet-stream', buffer });
  await page.waitForTimeout(1500);
  await drawn(page);
}

/** `focus` gives the document the keyboard, `change` puts a word in it, `has` finds one in a file, `beside` shows a
 * second document, and `saveAs` is the key for that. */
export const editors = {
  word: {
    name: 'Letter.docx',
    make: (text = 'Hello') => docx(text),
    path: 'word/edit',
    saveAs: 'F12',
    focus: (page) => page.mouse.click(...middle(page)),
    change: (page, text) => page.keyboard.type(`${text} `),
    beside: openBeside,
    has: (bytes, text) => textOf(bytes).join('\n').includes(text),
  },
  excel: {
    name: 'Budget.xlsx',
    make: (text = 'Hello') => xlsx([[text]]),
    path: 'excel',
    saveAs: 'F12',
    async focus(page) {
      await page.mouse.click(...middle(page));
      await page.keyboard.press('ControlOrMeta+Home');
      await page.keyboard.press('ArrowDown');
    },
    async change(page, text) {
      await page.keyboard.type(text);
      await page.keyboard.press('Enter');
    },
    // Other workbooks open from TMA Cloud's file list, so this is a new one.
    async beside(page) {
      await page.keyboard.press('ControlOrMeta+n');
      await drawn(page);
    },
    has: (bytes, text) => Object.values(cellsOf(bytes)).includes(text),
  },
  powerpoint: {
    name: 'Kickoff.pptx',
    make: (text = 'Hello') => pptx(text),
    path: 'powerpoint',
    saveAs: 'ControlOrMeta+Shift+S',
    async focus(page) {
      await page.mouse.dblclick(...middle(page, 0.55, 0.55));
      await drawn(page);
      await page.keyboard.press('End');
    },
    async change(page, text) {
      await page.keyboard.type(` ${text}`);
      await drawn(page);
    },
    beside: openBeside,
    has: (bytes, text) => slideText(bytes).includes(text),
  },
  pdf: {
    name: 'Lease.pdf',
    make: (text = 'Hello') => pdf(text),
    path: 'pdf',
    saveAs: 'ControlOrMeta+Shift+S',
    noAutosave: true,
    focus: () => {},
    change: addNote,
    beside: openBeside,
    has: holds,
  },
};

/** Opens a document in its editor and gives it the keyboard. */
export async function open(page, cloud, editor, id = 'file') {
  await go(page, cloud, editor.path, id);
  await editor.focus(page);
  // A click hands the keyboard to the page's text field a frame later.
  await drawn(page);
}
