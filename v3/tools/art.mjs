// The window draws the same icons and the same village as the page for the phone.
// This writes them from ui/art.js and the colours in ui/app.css to crates/window/ui/art. Run it after a change:  node v3/tools/art.mjs
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const v3 = path.join(path.dirname(fileURLToPath(import.meta.url)), '..'), out = path.join(v3, 'crates/window/ui/art');
const code = fs.readFileSync(path.join(v3, 'ui/art.js'), 'utf8').replace("'use strict';", '');
const { ICON, RES, village } = new Function(code + '; return { ICON, RES, village };')();
const css = fs.readFileSync(path.join(v3, 'ui/app.css'), 'utf8');
const colours = start => Object.fromEntries([...css.slice(css.indexOf(start)).split('}')[0].matchAll(/--(\w+):([^;}]+)/g)].map(m => [m[1], m[2]]));
const light = colours(':root{'), themes = { light, dark: { ...light, ...colours(':root[data-theme=dark]') }, contrast: { ...light, ...colours(':root[data-theme=contrast]') } };
const svg = (s, c) => s.replace(/var\(--(\w+)\)/g, (_, k) => c[k]).replace(/rgb\(0 0 0\/(\.\d+)\)/g, 'rgba(0,0,0,$1)').replace('<svg ', '<svg xmlns="http://www.w3.org/2000/svg" ').replace(/ class="[^"]*"| aria-hidden="true"/g, '');
fs.mkdirSync(out, { recursive: true });
fs.writeFileSync(path.join(out, 'icons.txt'), Object.entries(ICON).map(([k, d]) => `${k} ${d}\n`).join(''));
for (const [name, c] of Object.entries(themes)) {
  fs.writeFileSync(path.join(out, `village-${name}.svg`), svg(village(), c));
  fs.writeFileSync(path.join(out, `dark-${name}.svg`), svg(RES.dark, c));
}
fs.writeFileSync(path.join(out, 'gold.svg'), svg(RES.gold, light));
fs.writeFileSync(path.join(out, 'elixir.svg'), svg(RES.elixir, light));
fs.writeFileSync(path.join(out, 'star.svg'), svg(RES.star, light));
