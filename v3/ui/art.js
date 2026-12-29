'use strict';
// Drawn for this program: line icons, the four resources and the village on the first page.
const ICON = {
  home: 'M4 11 12 4l8 7v8a1 1 0 0 1-1 1h-4v-6H9v6H5a1 1 0 0 1-1-1z', list: 'M9 6h11M9 12h11M9 18h11M4 6l1 1 1.6-2M4 12l1 1 1.6-2M4 18l1 1 1.6-2',
  people: 'M9 11a3.5 3.5 0 1 0 0-7 3.5 3.5 0 0 0 0 7zM2.5 20c.4-3.6 2.8-5.5 6.500-5.500s6.100 1.900 6.500 5.500M16 4.500a3.500 3.500 0 0 1 0 6.200M18 14.800c2 .7 3.200 2.500 3.500 5.200',
  pulse: 'M3 12h4l2.500-7 5 14 2.500-7h4', gear: 'M12 15.200a3.200 3.200 0 1 0 0-6.400 3.200 3.200 0 0 0 0 6.400zM12 3v2.500M12 18.500V21M3 12h2.500M18.500 12H21M5.600 5.600l1.800 1.800M16.600 16.600l1.800 1.800M5.600 18.400l1.800-1.800M16.600 7.400l1.800-1.800',
  play: 'M7 4.500v15l12-7.500z', pause: 'M8 5v14M16 5v14', stop: 'M6 6h12v12H6z', swords: 'M4 4l10.500 10.500M20 4 9.500 14.500M12.500 16.500l4-4M7.500 12.500l4 4M15 15l4.500 4.500M9 15l-4.500 4.500',
  flag: 'M6 21V4M6 5c4-2 7 2 12 0v8c-5 2-8-2-12 0', boat: 'M4 15h16l-2.500 5h-11zM12 15V3l6 9h-6M12 6l-5 6h5', trophy: 'M8 4h8v6a4 4 0 0 1-8 0zM8 6H4.500c0 3 1.200 4.500 3.700 4.800M16 6h3.500c0 3-1.200 4.500-3.700 4.800M12 14v4M8 20h8',
  banner: 'M6 3h12v15l-6-4-6 4zM12 6.500v4M10 8.500h4', mine: 'M3 20h18M5 20l3-9h8l3 9M10 20v-4h4v4M9 7.500 12 4l3 3.500', hammer: 'M13 7 5 15a2 2 0 0 0 3 3l8-8M11 5l3-2 7 7-2.500 3z',
  wall: 'M3 6h18v13H3zM3 10.300h18M3 14.700h18M9 6v4.300M15 6v4.300M6 10.300v4.400M12 10.300v4.400M18 10.300v4.400M9 14.700V19M15 14.700V19', flask: 'M9 3h6M10 3v6l-5 9a2 2 0 0 0 1.800 3h10.400A2 2 0 0 0 19 18l-5-9V3M7.500 15h9',
  paw: 'M12 12c-3 0-5 2.500-5 5 0 2 1.500 2.500 5 2.500s5-.5 5-2.500c0-2.500-2-5-5-5zM5.500 11.500v-1M9 8V6.500M15 8V6.500M18.500 11.500v-1', anvil: 'M3 7h4v3c0-1 1-1 2-1h12c0 3-2.500 4.500-6 4.500V17h2v3H8v-3h2v-3.500C6 13.500 3 11 3 7z',
  bolt: 'M13 3 5 14h6l-1 7 8-11h-6z', chest: 'M4 10a4 4 0 0 1 4-4h8a4 4 0 0 1 4 4v8H4zM4 11.500h16M10.500 11.500v3h3v-3', gift: 'M4 9h16v4H4zM5.500 13v7h13v-7M12 9v11M12 9c-5 0-5.500-5-2.500-5C11.500 4 12 9 12 9zM12 9c5 0 5.500-5 2.500-5C12.500 4 12 9 12 9z',
  tree: 'M12 21v-6M12 3 6.500 10h3L5 15.500h14L14.500 10h3z', hands: 'M12 20c-5-3-8-6-8-9.500A3.800 3.800 0 0 1 12 8a3.800 3.800 0 0 1 8 2.500c0 3.500-3 6.500-8 9.500z', mail: 'M3.500 6h17v12h-17zM4 6.500l8 6.500 8-6.500',
  target: 'M12 20a8 8 0 1 0 0-16 8 8 0 0 0 0 16zM12 15.500a3.500 3.500 0 1 0 0-7 3.500 3.500 0 0 0 0 7zM12 12h.01', airship: 'M3 9c0-3 4-5 9-5s9 2 9 5-4 5-9 5-9-2-9-5zM8 13.500l1.500 5h5l1.500-5M12 4v10', coin: 'M12 20a8 8 0 1 0 0-16 8 8 0 0 0 0 16zM14.500 9.500c-.5-1-1.400-1.500-2.500-1.500-1.500 0-2.600.8-2.600 2 0 2.700 5.200 1.300 5.200 4 0 1.200-1.100 2-2.600 2-1.200 0-2.200-.6-2.600-1.600M12 6.500V8M12 16v1.500',
  medal: 'M8 3l4 6 4-6M12 21a6 6 0 1 0 0-12 6 6 0 0 0 0 12zM12 12.500l1 1.800 2 .3-1.500 1.400.4 2-1.900-1-1.900 1 .4-2L9 14.600l2-.3z', clock: 'M12 20.500a8.500 8.500 0 1 0 0-17 8.500 8.500 0 0 0 0 17zM12 7v5l3.500 2', cup: 'M5 8h12v6a5 5 0 0 1-5 5h-2a5 5 0 0 1-5-5zM17 10h1.500a2.500 2.500 0 0 1 0 5H17M8.500 5V3.500M12.500 5V3.500',
  finish: 'M5 21V4h14v9H5M9.700 4v9M14.300 4v9M5 8.500h14', moon: 'M19.500 14.500A8 8 0 0 1 9.500 4.500a8 8 0 1 0 10 10z', shield: 'M12 3l7.500 3v5.500c0 4.500-3 7.700-7.500 9.500-4.500-1.800-7.500-5-7.500-9.500V6zM9 12l2.200 2.200L15.500 10',
  check: 'M5 12.500l4.500 4.500L19 7.500', cross: 'M6 6l12 12M18 6 6 18', warn: 'M12 4 2.800 20h18.400zM12 10v4.500M12 17.200h.01', dots: 'M12 20a8 8 0 1 0 0-16', up: 'M6 14l6-6 6 6', down: 'M6 10l6 6 6-6', back: 'M14 6l-6 6 6 6', phone: 'M7 3h10v18H7zM11 18h2', screen: 'M3 5h18v12H3zM9 21h6M12 17v4',
  search: 'M11 18a7 7 0 1 0 0-14 7 7 0 0 0 0 14zM16 16l4.500 4.500', folder: 'M3 6h6l2 2.500h10V19H3z', copy: 'M9 9h11v11H9zM5 15H4V4h11v1', refresh: 'M19.500 9A8 8 0 1 0 20 13.500M20 4v5h-5', brush: 'M20 4 10 14M10 14c-2-1-4.500 0-5 2.500C4.700 18.500 4 19.500 3 20c4 1 8 0 8.500-3 .2-1.300-.4-2.400-1.500-3z', book: 'M4 5c3-1 6-1 8 1 2-2 5-2 8-1v14c-3-1-6-1-8 1-2-2-5-2-8-1zM12 6v14', wand: 'M4 20 15 9M17.500 3v4M15.500 5h4M20 11v3M18.500 12.500h3M10 4v2.500M8.700 5.300h2.600',
};
const icon = (n, cls = '') => `<svg class="i ${cls}" viewBox="0 0 24 24" aria-hidden="true"><path d="${ICON[n] || ICON.dots}"/></svg>`;
const RES = {
  gold: '<svg viewBox="0 0 24 24" aria-hidden="true"><ellipse cx="12" cy="14.500" rx="9" ry="6.500" fill="#b57a00"/><ellipse cx="12" cy="11.500" rx="9" ry="6.500" fill="#ffcf3a"/><ellipse cx="12" cy="11.500" rx="5.600" ry="3.700" fill="#f0a91b"/></svg>',
  elixir: '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M12 2c4 5.500 7 8.700 7 12.500a7 7 0 0 1-14 0C5 10.700 8 7.500 12 2z" fill="#d63fd0"/><path d="M8.500 14.500c0 2 1.200 3.400 3 3.900" stroke="#ffc2fb" stroke-width="1.800" fill="none" stroke-linecap="round"/></svg>',
  dark: '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M12 2c4 5.500 7 8.700 7 12.500a7 7 0 0 1-14 0C5 10.700 8 7.500 12 2z" fill="var(--drop)"/><path d="M8.500 14.500c0 2 1.200 3.400 3 3.900" stroke="var(--drop2)" stroke-width="1.800" fill="none" stroke-linecap="round"/></svg>',
  star: '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M12 2.500l2.900 6.100 6.700.9-4.900 4.600 1.200 6.600-5.900-3.200-5.900 3.200 1.200-6.600L2.400 9.500l6.700-.9z"/></svg>',
};

// A small village seen from the south, built from boxes. Light comes from the left.
function village() {
  const P = (x, y, z = 0) => [(x - y) * 24, (x + y) * 12 - z * 12];
  const poly = (pts, fill, extra = '') => `<path d="M${pts.map(p => p.map(n => +n.toFixed(1)).join(' ')).join('L')}Z" fill="${fill}" ${extra}/>`;
  const box = (x, y, w, d, h, left, right, top, z = 0) =>
    poly([P(x, y + d, z), P(x + w, y + d, z), P(x + w, y + d, z + h), P(x, y + d, z + h)], left) +
    poly([P(x + w, y, z), P(x + w, y + d, z), P(x + w, y + d, z + h), P(x + w, y, z + h)], right) +
    poly([P(x, y, z + h), P(x + w, y, z + h), P(x + w, y + d, z + h), P(x, y + d, z + h)], top);
  const roof = (x, y, w, d, z, h, a, b) => {
    const o = .22, t = P(x + w / 2, y + d / 2, z + h);
    return poly([P(x - o, y - o, z), P(x + w + o, y - o, z), t], b) + poly([P(x - o, y - o, z), P(x - o, y + d + o, z), t], a) +
      poly([P(x - o, y + d + o, z), P(x + w + o, y + d + o, z), t], a) + poly([P(x + w + o, y - o, z), P(x + w + o, y + d + o, z), t], b);
  };
  const shade = (x, y, w, d) => poly([P(x + .1, y + .1), P(x + w + .7, y - .1), P(x + w + .8, y + d), P(x + w, y + d + .1)], 'rgb(0 0 0/.16)');
  const at = [];
  const put = (x, y, s) => at.push([x + y, s]);
  const wall = (x, y) => put(x + .5, y + .5, box(x + .08, y + .08, .84, .84, .95, 'var(--stone3)', 'var(--stone2)', 'var(--stone1)'));
  const tree = (x, y, s = 1) => { const [cx, cy] = P(x, y); put(x, y, `<ellipse cx="${cx + 7 * s}" cy="${cy + 1}" rx="${13 * s}" ry="${5 * s}" fill="rgb(0 0 0/.14)"/><path d="M${cx - 2.500 * s} ${cy}h${5 * s}v${-9 * s}h${-5 * s}z" fill="#6b4a2c"/><circle cx="${cx + 4 * s}" cy="${cy - 17 * s}" r="${11 * s}" fill="var(--tree2)"/><circle cx="${cx - 4 * s}" cy="${cy - 20 * s}" r="${11 * s}" fill="var(--tree1)"/>`); };
  for (let i = 3; i < 13; i++) { wall(i, 3); wall(3, i); if (i < 7 || i > 8) { wall(i, 12); } wall(12, i); }
  put(9.5, 9.5, shade(6.500, 6.500, 3, 3) + box(6.500, 6.500, 3, 3, 1.9, '#f3dfb4', '#cfae74', '#e6cc95') +
    poly([P(7.600, 9.500), P(8.400, 9.500), P(8.400, 9.500, 1.100), P(7.600, 9.500, 1.100)], '#6b3f1d') + poly([P(9.500, 7.200, .9), P(9.500, 7.800, .9), P(9.500, 7.800, 1.500), P(9.500, 7.200, 1.500)], 'var(--glow)') + poly([P(9.500, 8.300, .9), P(9.500, 8.900, .9), P(9.500, 8.900, 1.500), P(9.500, 8.300, 1.500)], 'var(--glow)') +
    roof(6.500, 6.500, 3, 3, 1.900, 2.500, '#ef7b2e', '#c4531a') + (([x, y]) => `<path d="M${x} ${y}v-20" stroke="#6b3f1d" stroke-width="2.500"/><path d="M${x} ${y - 20}l17 5-17 6z" fill="#cf1f43"/>`)(P(8, 8, 4.300)));
  put(6, 6, shade(4.600, 4.600, 1.500, 1.500) + box(4.600, 4.600, 1.500, 1.500, .9, '#b98a4a', '#8f6530', '#a87b3f') + box(4.800, 4.800, 1.100, 1.100, .55, '#ffd34d', '#dd9d12', '#ffe58a', .9));
  put(11.500, 6, shade(10, 4.700, 1.500, 1.500) + box(10, 4.700, 1.500, 1.500, .5, '#a7a294', '#837e71', '#c4bfb3') + (([x, y]) => `<path d="M${x - 15} ${y}v-22a15 7.500 0 0 1 30 0v22a15 7.500 0 0 1-30 0z" fill="#c637c0"/><path d="M${x} ${y + 7.500}a15 7.500 0 0 0 15-7.500v-22a15 7.500 0 0 1-15 7.500z" fill="#9c2597"/><ellipse cx="${x}" cy="${y - 22}" rx="15" ry="7.500" fill="#ea85e6"/>`)(P(10.750, 5.450, .7)));
  put(6, 11.300, shade(4.700, 9.900, 1.400, 1.400) + box(4.700, 9.900, 1.400, 1.400, 3, '#c79a5c', '#96703d', '#b98a4a') + box(4.500, 9.700, 1.800, 1.800, .5, '#e0b878', '#b58a4e', '#f0d19a', 3));
  put(11.400, 11.400, shade(10, 10, 1.300, 1.300) + box(10, 10, 1.300, 1.300, .45, '#b9b4a8', '#8e897d', '#d3cec2') + (([x, y]) => `<path d="M${x - 4} ${y - 5}l-23-13" stroke="#30343a" stroke-width="13" stroke-linecap="round"/><path d="M${x - 5} ${y - 9}l-20-11" stroke="#59606a" stroke-width="3.500" stroke-linecap="round"/><circle cx="${x}" cy="${y - 3}" r="9" fill="#454b54"/>`)(P(10.650, 10.650, .45)));
  for (const [x, y, s] of [[1.200, 2, 1.100], [2, 7.500, .9], [1, 12, 1.200], [14.300, 2.500, 1.100], [14.500, 7.200, .85], [8, 1.200, 1], [14.200, 13.800, 1.200], [6, 14.400, .9], [11.300, 14.600, 1.050], [3, 15, 1.100], [15.200, 10.500, 1.100], [4.600, 1, .8]]) tree(x, y, s);
  let ground = poly([P(0, 16), P(16, 16), P(16, 16, -1.800), P(0, 16, -1.800)], 'var(--g3)') + poly([P(16, 0), P(16, 16), P(16, 16, -1.800), P(16, 0, -1.800)], 'var(--g3)', 'opacity=".8"') + poly([P(0, 0), P(16, 0), P(16, 16), P(0, 16)], 'var(--g2)');
  for (let x = 0; x < 16; x += 2) for (let y = 0; y < 16; y += 2) if ((x + y) % 4 === 0) ground += poly([P(x, y), P(x + 2, y), P(x + 2, y + 2), P(x, y + 2)], 'var(--g1)');
  ground += poly([P(7, 9.500), P(9, 9.500), P(9, 16), P(7, 16)], '#d9b97c', 'opacity=".55"');
  return `<svg class="scene" viewBox="-392 -40 784 450" preserveAspectRatio="xMidYMax meet" aria-hidden="true">${ground}${at.sort((a, b) => a[0] - b[0]).map(a => a[1]).join('')}</svg>`;
}
