// PowerPoint files for the tests: one slide per line of text, and read back.
import { escaped, office, rels, types, unzip, xml, zip } from './package.mjs';

const main = `xmlns:p="${office}/presentationml/2006/main" xmlns:a="${office}/drawingml/2006/main" xmlns:r="${office}/officeDocument/2006/relationships"`;
const tree = (inside = '') =>
  `<p:cSld><p:spTree><p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr/>${inside}</p:spTree></p:cSld>`;

/** A text box over the middle of the slide. */
const box = (text) =>
  `<p:sp><p:nvSpPr><p:cNvPr id="2" name="Text"/><p:cNvSpPr txBox="1"/><p:nvPr/></p:nvSpPr><p:spPr><a:xfrm><a:off x="1000000" y="1500000"/><a:ext cx="7000000" cy="3800000"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></p:spPr><p:txBody><a:bodyPr anchor="ctr"/><a:lstStyle/><a:p><a:pPr algn="ctr"/><a:r><a:rPr lang="en-US" sz="4000"/><a:t>${escaped(text)}</a:t></a:r></a:p></p:txBody></p:sp>`;

const color = (name, value) => `<a:${name}><a:srgbClr val="${value}"/></a:${name}>`;
const colors = { dk1: '000000', lt1: 'FFFFFF', dk2: '44546A', lt2: 'E7E6E6', hlink: '0563C1', folHlink: '954F72' };
for (let i = 1; i <= 6; i += 1) colors[`accent${i}`] = '4472C4';
const order = ['dk1', 'lt1', 'dk2', 'lt2', 'accent1', 'accent2', 'accent3', 'accent4', 'accent5', 'accent6'];
const font = '<a:latin typeface="Calibri"/><a:ea typeface=""/><a:cs typeface=""/>';
const fill = '<a:solidFill><a:schemeClr val="phClr"/></a:solidFill>';
const theme = `${xml}<a:theme xmlns:a="${office}/drawingml/2006/main" name="Plain"><a:themeElements><a:clrScheme name="Plain">${[...order, 'hlink', 'folHlink'].map((n) => color(n, colors[n])).join('')}</a:clrScheme><a:fontScheme name="Plain"><a:majorFont>${font}</a:majorFont><a:minorFont>${font}</a:minorFont></a:fontScheme><a:fmtScheme name="Plain"><a:fillStyleLst>${fill.repeat(3)}</a:fillStyleLst><a:lnStyleLst>${`<a:ln>${fill}</a:ln>`.repeat(3)}</a:lnStyleLst><a:effectStyleLst>${'<a:effectStyle><a:effectLst/></a:effectStyle>'.repeat(3)}</a:effectStyleLst><a:bgFillStyleLst>${fill.repeat(3)}</a:bgFillStyleLst></a:fmtScheme></a:themeElements></a:theme>`;
const map =
  '<p:clrMap bg1="lt1" tx1="dk1" bg2="lt2" tx2="dk2" accent1="accent1" accent2="accent2" accent3="accent3" accent4="accent4" accent5="accent5" accent6="accent6" hlink="hlink" folHlink="folHlink"/>';

export function pptx(...slides) {
  const parts = {};
  const kinds = {
    'ppt/presentation.xml': 'presentationml.presentation.main',
    'ppt/slideMasters/slideMaster1.xml': 'presentationml.slideMaster',
    'ppt/slideLayouts/slideLayout1.xml': 'presentationml.slideLayout',
    'ppt/theme/theme1.xml': 'theme',
  };
  const links = { rId1: ['slideMaster', 'slideMasters/slideMaster1.xml'] };
  slides.forEach((text, i) => {
    const name = `slides/slide${i + 1}.xml`;
    kinds[`ppt/${name}`] = 'presentationml.slide';
    links[`rId${i + 2}`] = ['slide', name];
    parts[`ppt/${name}`] = `${xml}<p:sld ${main}>${tree(box(text))}</p:sld>`;
    parts[`ppt/slides/_rels/slide${i + 1}.xml.rels`] = rels({
      rId1: ['slideLayout', '../slideLayouts/slideLayout1.xml'],
    });
  });
  const ids = slides.map((_, i) => `<p:sldId id="${256 + i}" r:id="rId${i + 2}"/>`).join('');
  return zip({
    '[Content_Types].xml': types(kinds),
    '_rels/.rels': rels({ rId1: ['officeDocument', 'ppt/presentation.xml'] }),
    'ppt/presentation.xml': `${xml}<p:presentation ${main}><p:sldMasterIdLst><p:sldMasterId id="2147483648" r:id="rId1"/></p:sldMasterIdLst><p:sldIdLst>${ids}</p:sldIdLst><p:sldSz cx="9144000" cy="6858000"/><p:notesSz cx="6858000" cy="9144000"/></p:presentation>`,
    'ppt/_rels/presentation.xml.rels': rels(links),
    'ppt/slideMasters/slideMaster1.xml': `${xml}<p:sldMaster ${main}>${tree()}${map}<p:sldLayoutIdLst><p:sldLayoutId id="2147483649" r:id="rId1"/></p:sldLayoutIdLst></p:sldMaster>`,
    'ppt/slideMasters/_rels/slideMaster1.xml.rels': rels({
      rId1: ['slideLayout', '../slideLayouts/slideLayout1.xml'],
      rId2: ['theme', '../theme/theme1.xml'],
    }),
    'ppt/slideLayouts/slideLayout1.xml': `${xml}<p:sldLayout ${main} type="blank">${tree()}</p:sldLayout>`,
    'ppt/slideLayouts/_rels/slideLayout1.xml.rels': rels({ rId1: ['slideMaster', '../slideMasters/slideMaster1.xml'] }),
    'ppt/theme/theme1.xml': theme,
    ...parts,
  });
}

/** The text of a slide. */
export function slideText(file, slide = 1) {
  const text = unzip(file, `ppt/slides/slide${slide}.xml`).toString('utf8');
  return [...text.matchAll(/<a:t>([^<]*)<\/a:t>/g)].map(([, words]) => words).join('');
}
