"""Writes crates/core/data/settings.json and src/points.rs from the Python version, so both versions share one catalogue."""
import json, sys
from pathlib import Path
ROOT = Path(__file__).resolve().parents[2]; sys.path[:0] = [str(ROOT / 'source'), str(ROOT / 'source/ui')]
import defaults, fixed_points as fp
from crb import schema, settings_catalog as sc

def dep(d):
    if isinstance(d, tuple): return {'key': d[0], 'is': d[1]}
    if isinstance(d, dict): return {'any': [dep(x) for x in d['any']]}
    if isinstance(d, list): return {'all': [dep(x) for x in d]}
    return d
keep = ('key', 'label', 'kind', 'default', 'min', 'max', 'step', 'choices', 'choices_source', 'scope', 'help')
settings = [{**{k: s.get(k) for k in keep}, 'title': schema.TITLES.get(s['key'], s['label']), 'depends_on': dep(s.get('depends_on'))} for s in schema.SETTINGS]
from profiles import config_manager as cm
out = {'settings': settings, 'defaults': {k: getattr(defaults, k) for k in dir(defaults) if k.isupper()},
       'pages': [{'id': p, 'title': t, 'hint': h, 'cards': [{'title': a, 'hint': b, 'icon': i, 'keys': k} for a, b, i, k in cards]} for p, t, h, cards in schema.PAGES],
       'account_keys': schema.ACCOUNT_KEYS, 'quick_keys': schema.QUICK_KEYS, 'global_keys': cm.GLOBAL_KEYS,
       'learned_keys': list(cm.LEARNED_KEYS), 'strategy_help': schema.STRATEGY_HELP}
(ROOT / 'v3/crates/core/data/settings.json').write_text(json.dumps(out, indent=1, ensure_ascii=False, default=str) + '\n', encoding='utf-8', newline='\n')
lines = ['//! Places on the 1600x900 screen: (x, y) to tap, (x1, y1, x2, y2) an area, (x1, y1, x2, y2, ms) a swipe.', '#![allow(dead_code)]', '']
def lit(v): return '(' + ', '.join(map(str, v)) + ')' if isinstance(v, (tuple, list)) else str(v)
for k, v in vars(fp).items():
    if not k.isupper() or k == 'NEW_UI_INTRO_STEPS': continue
    if isinstance(v, bool): t = 'bool'; x = str(v).lower()
    elif isinstance(v, int): t, x = 'i32', str(v)
    elif isinstance(v, float): t, x = 'f32', str(v)
    elif isinstance(v, list): t, x = f'[(i32, i32); {len(v)}]', '[' + ', '.join(map(lit, v)) + ']'
    else: t, x = '(' + ', '.join(['i32'] * len(v)) + ')', lit(v)
    lines.append(f'pub const {k}: {t} = {x};')
lines += ['', '/// Taps and swipes through the first-start tour: (wait in ms, points of the tap or swipe).', f'pub const NEW_UI_INTRO_STEPS: [(i32, &[i32]); {len(fp.NEW_UI_INTRO_STEPS)}] = [']
lines += [f'    ({s[0]}, &[{", ".join(map(str, s[2:]))}]),' for s in fp.NEW_UI_INTRO_STEPS] + ['];', '']
(ROOT / 'v3/crates/core/src/points.rs').write_text('\n'.join(lines), encoding='utf-8', newline='\n')
print(len(settings), 'settings', len(out['defaults']), 'defaults', len(lines), 'lines of points')
