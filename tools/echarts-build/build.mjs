import { build } from 'esbuild';
import { readFile, writeFile } from 'node:fs/promises';
import { fileURLToPath } from 'node:url';
import { gzipSync } from 'node:zlib';

const folder = fileURLToPath(new URL('.', import.meta.url));
const asset = new URL('../../engine/assets/reader/echarts.charts.min.js', import.meta.url);
const { outputFiles } = await build({
  absWorkingDir: folder,
  entryPoints: ['entry-svg.mjs'],
  bundle: true,
  minify: true,
  format: 'iife',
  legalComments: 'none',
  target: 'es2020',
  write: false,
});
const licenses = [
  'echarts/NOTICE', 'echarts/LICENSE', 'echarts/licenses/LICENSE-d3',
  'zrender/LICENSE', 'tslib/LICENSE.txt',
];
const texts = await Promise.all(licenses.map(name =>
  readFile(new URL('node_modules/' + name, import.meta.url), 'utf8')));
const notice = texts.map((text, index) =>
  licenses[index] + '\n' + text.trim().replaceAll('\r\n', '\n')).join('\n\n');
const header = '/*! Distill reduced bundle of Apache ECharts 6.1.0\n\n' + notice.replaceAll('*/', '* /') + '\n*/\n';
const bundled = header + outputFiles[0].text;
const inline = bundled.replace(/<\/script/gi, match => '<\\/' + match.slice(2));
await writeFile(asset, inline);
console.log('ECharts SVG asset: ' + Buffer.byteLength(inline) + ' bytes (' +
  gzipSync(inline, { level: 9 }).length + ' gzip)');
