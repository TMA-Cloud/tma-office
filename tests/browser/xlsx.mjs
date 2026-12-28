// Excel files for the tests: made from rows of texts, numbers and formulas (`=A1+B1`), and read back.
import { escaped, office, rels, types, unzip, xml, zip } from './package.mjs';

const main = `xmlns="${office}/spreadsheetml/2006/main" xmlns:r="${office}/officeDocument/2006/relationships"`;

/** `extra` adds parts of its own to the package. */
export function xlsx(rows, extra = {}) {
  const cell = (value, column, row) => {
    const at = `${String.fromCharCode(65 + column)}${row + 1}`;
    if (typeof value === 'number') return `<c r="${at}"><v>${value}</v></c>`;
    if (value.startsWith('=')) return `<c r="${at}"><f>${escaped(value.slice(1))}</f></c>`;
    return `<c r="${at}" t="inlineStr"><is><t>${escaped(value)}</t></is></c>`;
  };
  const data = rows.map((row, i) => `<row r="${i + 1}">${row.map((v, j) => cell(v, j, i)).join('')}</row>`).join('');
  return zip({
    '[Content_Types].xml': types({
      'xl/workbook.xml': 'spreadsheetml.sheet.main',
      'xl/worksheets/sheet1.xml': 'spreadsheetml.worksheet',
    }),
    '_rels/.rels': rels({ rId1: ['officeDocument', 'xl/workbook.xml'] }),
    'xl/workbook.xml': `${xml}<workbook ${main}><sheets><sheet name="Costs" sheetId="1" r:id="rId1"/></sheets></workbook>`,
    'xl/_rels/workbook.xml.rels': rels({ rId1: ['worksheet', 'worksheets/sheet1.xml'] }),
    'xl/worksheets/sheet1.xml': `${xml}<worksheet ${main}><sheetData>${data}</sheetData></worksheet>`,
    ...extra,
  });
}

/** The cells of the first sheet: a formula as `=…`, or as what it came to if `results`, anything else as its value. */
export function cellsOf(file, results = false) {
  const texts = [];
  try {
    const shared = unzip(file, 'xl/sharedStrings.xml').toString('utf8');
    for (const [, text] of shared.matchAll(/<si>(.*?)<\/si>/gs)) texts.push(text.replace(/<[^>]*>/g, ''));
  } catch {
    // A workbook without texts has none.
  }
  const sheet = unzip(file, 'xl/worksheets/sheet1.xml').toString('utf8');
  const cells = {};
  for (const [, attributes, inside] of sheet.matchAll(/<c ([^>]*[^/])>(.*?)<\/c>/gs)) {
    const at = attributes.match(/r="(\w+)"/)[1];
    const formula = inside.match(/<f[^>]*>([^<]*)<\/f>/)?.[1];
    const value = inside.match(/<v>([^<]*)<\/v>/)?.[1];
    cells[at] = formula && !results ? `=${formula}` : / t="s"/.test(` ${attributes}`) ? texts[value] : value;
  }
  return cells;
}
