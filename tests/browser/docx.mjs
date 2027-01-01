// Word files for the tests: made with one paragraph per line, and read back after a save.
import { escaped, office, rels, types, unzip, xml, zip } from './package.mjs';

export const docx = (...lines) => written('en-US', ...lines);

/** A document in one language, such as `es-ES`. */
export function written(language, ...lines) {
  const body = lines
    .map(
      (l) =>
        `<w:p><w:r><w:rPr><w:lang w:val="${language}"/></w:rPr><w:t xml:space="preserve">${escaped(l)}</w:t></w:r></w:p>`,
    )
    .join('');
  return zip({
    '[Content_Types].xml': types({ 'word/document.xml': 'wordprocessingml.document.main' }),
    '_rels/.rels': rels({ rId1: ['officeDocument', 'word/document.xml'] }),
    'word/document.xml': `${xml}<w:document xmlns:w="${office}/wordprocessingml/2006/main"><w:body>${body}<w:sectPr><w:pgSz w:w="11906" w:h="16838"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440" w:header="708" w:footer="708" w:gutter="0"/></w:sectPr></w:body></w:document>`,
  });
}

const run = (text) => `<w:r><w:t xml:space="preserve">${escaped(text)}</w:t></w:r>`;

/** A document with a numbered caption that has a footnote, and a table of one row whose two cells fill pages. */
export function rich() {
  const w = `xmlns:w="${office}/wordprocessingml/2006/main"`;
  const words = (word) => Array.from({ length: 900 }, (_, i) => word + i).join(' ');
  const cell = (word) => `<w:tc><w:tcPr><w:tcW w:w="4000" w:type="dxa"/></w:tcPr><w:p>${run(words(word))}</w:p></w:tc>`;
  const number = `<w:fldSimple w:instr=" SEQ Figure ">${run('1')}</w:fldSimple>`;
  const note = '<w:r><w:footnoteReference w:id="2"/></w:r>';
  const caption = `<w:p>${run('Figure ')}${number}${run(': it’s “cooperative” costs')}${note}${run(' rise')}</w:p>`;
  const body = `${caption}<w:tbl><w:tr>${cell('left')}${cell('right')}</w:tr></w:tbl><w:p/>`;
  return zip({
    '[Content_Types].xml': types({
      'word/document.xml': 'wordprocessingml.document.main',
      'word/footnotes.xml': 'wordprocessingml.footnotes',
    }),
    '_rels/.rels': rels({ rId1: ['officeDocument', 'word/document.xml'] }),
    'word/_rels/document.xml.rels': rels({ rId1: ['footnotes', 'footnotes.xml'] }),
    'word/footnotes.xml': `${xml}<w:footnotes ${w}><w:footnote w:id="2"><w:p>${run('A reason')}</w:p></w:footnote></w:footnotes>`,
    'word/document.xml': `${xml}<w:document ${w}><w:body>${body}</w:body></w:document>`,
  });
}

/** The text of a saved document, one line per paragraph. */
export function textOf(file) {
  const document = unzip(file, 'word/document.xml').toString('utf8');
  const paragraphs = document.split('</w:p>').slice(0, -1);
  return paragraphs.map((p) => [...p.matchAll(/<w:t(?: [^>]*)?>([^<]*)<\/w:t>/g)].map((m) => m[1]).join(''));
}

/** The bold text of a saved document. */
export function boldOf(file) {
  const runs = unzip(file, 'word/document.xml').toString('utf8').split('</w:r>');
  const bold = runs.filter((r) => /<w:b(?: w:val="(?:1|true|on)")?\/>/.test(r.slice(r.lastIndexOf('<w:r>'))));
  return bold.map((r) => /<w:t(?: [^>]*)?>([^<]*)<\/w:t>/.exec(r)?.[1] ?? '').join('');
}
