// Word files for the tests: made with one paragraph per line, and read back after a save.
import { escaped, office, rels, types, unzip, xml, zip } from './package.mjs';

export function docx(...lines) {
  const body = lines.map((l) => `<w:p><w:r><w:t xml:space="preserve">${escaped(l)}</w:t></w:r></w:p>`).join('');
  return zip({
    '[Content_Types].xml': types({ 'word/document.xml': 'wordprocessingml.document.main' }),
    '_rels/.rels': rels({ rId1: ['officeDocument', 'word/document.xml'] }),
    'word/document.xml': `${xml}<w:document xmlns:w="${office}/wordprocessingml/2006/main"><w:body>${body}<w:sectPr><w:pgSz w:w="11906" w:h="16838"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440" w:header="708" w:footer="708" w:gutter="0"/></w:sectPr></w:body></w:document>`,
  });
}

/** The text of a saved document, one line per paragraph. */
export function textOf(file) {
  const document = unzip(file, 'word/document.xml').toString('utf8');
  const paragraphs = document.split('</w:p>').slice(0, -1);
  return paragraphs.map((p) => [...p.matchAll(/<w:t(?: [^>]*)?>([^<]*)<\/w:t>/g)].map((m) => m[1]).join(''));
}
