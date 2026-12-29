# obstacles.py - remove obstacles (trees, bushes, rocks, ...) on the home village (Pro feature).
#
# MyBot PHMOD CleanBBYard / CheckTombs: image-search obstacles, tap one, tap "Remove" in the info
# bar, repeat. Here each obstacle kind is a template in templates/obstacles/ (cut from the village at
# the zoomed-out home view). Tapping an obstacle selects it and shows its info bar with a
# "Remove" button (templates/obstacles/obstacle_remove_button.png: the word, in the game's font; when
# the bar is not recognised, the screen is saved to logs/obstacle_bar_*.png for cutting it).
# FIX (23 Dec, issue 20): the pictures were never shipped, so this never removed anything. Now: tree,
# tree with several crowns, pine, bush and trunk. Event obstacles (Christmas trees, cakes, ...) are left
# alone, players collect them.
# FIX (24 Dec, issue 20 again): from December the game draws the same trees, bushes and trunks with snow on
# them, and none of the pictures matched any more. Added: pine, trunk, stump (two looks), flower bush, bush
# and the two big trees with snow, and the stump without. The pictures are now cut out along the edge (transparent ground), so
# they are found on every scenery, and the colours of a hit are checked as well as its shape.
# Removing costs a little gold or elixir. FIX (23 Dec, issue 20): it needs no builder since the game's
# 2025 updates, so the pass no longer waits for one.
import glob
import os
import time

import cv2
import numpy as np

from account_state import AccountState
from adb import tap

TEMPLATE_DIR = os.path.join('templates', 'obstacles')
MATCH_THRESHOLD = 0.8
# The pine is all fine needles, which never line up exactly: 65 of 70 real ones score 0.45 to 0.7, and the
# best thing of its colour that is not a pine 0.31 (420 screens).
# Large, mostly plain pictures: smooth walls, clouds and menus reach 0.8 too, the real ones score 0.93+
KIND_THRESHOLD = {'obstacle_pine': 0.45, 'obstacle_stump': 0.83, 'obstacle_stump2': 0.83,
                  'obstacle_tree': 0.9, 'obstacle_tree2': 0.88, 'obstacle_snow_tree': 0.9, 'obstacle_snow_tree2': 0.85,
                  'obstacle_snow_stump': 0.87, 'obstacle_snow_stump2': 0.87}
MAX_COLOR_DIFF = 30.0         # mean difference per colour value; other things with a similar shape: 31 and more
HUD = ((0, 0, 360, 320), (1230, 0, 1600, 330), (0, 380, 160, 660), (0, 700, 340, 900),
       (340, 780, 820, 900), (1270, 380, 1600, 900))
REMOVE_REGION = (300, 600, 1300, 800)
SAFE_TAP = (1544, 578)
INTERVAL_SECONDS = 1800
MORE_LEFT_SECONDS = 300       # when this run could not take everything it saw
MAX_PER_RUN = 10              # FIX (29 Dec, issue 20): 3, so a village full of trees took days
MAX_TRIES = 16                # taps per run on things that turn out to have no Remove button
REMOVE_THRESHOLD = 0.75       # 300 other screens scored less than 0.65
WORD_SCALES = (0.9, 0.95, 1.0, 1.05, 1.1, 1.15)

_state = AccountState({'next_run': 0.0, 'no_button': {}})     # no_button: {account: places that had no Remove button}


def _log(msg):
    print(f'[OBSTACLE] {msg}')


def due(cfg):
    return bool(cfg.get('REMOVE_OBSTACLES', False)) and time.time() >= _state['next_run']


def _templates():
    """{name: (picture, mask or None)}; the mask is the picture's own transparency."""
    out = {}
    for path in glob.glob(os.path.join(TEMPLATE_DIR, 'obstacle_*.png')):
        name = os.path.splitext(os.path.basename(path))[0]
        if name == 'obstacle_remove_button':
            continue
        img = cv2.imread(path, cv2.IMREAD_UNCHANGED)
        if img is None or img.ndim != 3:
            continue
        mask = None
        if img.shape[2] == 4:
            mask = np.where(img[..., 3] > 127, 255, 0).astype(np.uint8)
            # nearby colour under the transparent part: resizing would mix its black into the edges
            img = cv2.inpaint(img[..., :3].copy(), 255 - mask, 3, cv2.INPAINT_TELEA)
        out[name] = (img[..., :3].copy(), mask)
    return out


def _match(search, tpl, mask):
    if mask is None:
        return cv2.matchTemplate(search, tpl, cv2.TM_CCOEFF_NORMED)
    res = cv2.matchTemplate(search, tpl, cv2.TM_CCOEFF_NORMED, mask=cv2.merge([mask] * 3))
    res[~np.isfinite(res) | (res > 1.001)] = -1      # plain areas divide by zero there
    return res


def _color_diff(search, tpl, mask, loc):
    h, w = tpl.shape[:2]
    part = search[loc[1]:loc[1] + h, loc[0]:loc[0] + w]
    diff = cv2.absdiff(part, tpl).mean(axis=2)
    return float(diff[mask > 0].mean() if mask is not None else diff.mean())


def _find_kind(search, tpl, mask, threshold):
    """[(score, (x, y)), ...] of one picture."""
    res = _match(search, tpl, mask)
    h, w = tpl.shape[:2]
    hits = []
    for _ in range(40):
        _mn, score, _ml, loc = cv2.minMaxLoc(res)
        if score < threshold:
            break
        if _color_diff(search, tpl, mask, loc) <= MAX_COLOR_DIFF:
            hits.append((score, (loc[0] + w // 2, loc[1] + h // 2)))
        res[max(0, loc[1] - h // 2):loc[1] + h // 2 + 1, max(0, loc[0] - w // 2):loc[0] + w // 2 + 1] = -1
    return hits


def find_obstacles(screen):
    """[(name, (x, y)), ...] of obstacle templates found on the village, the surest first."""
    import zoomnorm                       # scenery that zooms out less than the reference
    search = screen.copy()
    for x1, y1, x2, y2 in HUD:
        search[y1:y2, x1:x2] = 0
    ws = zoomnorm.world_scale()
    found = []
    for name, (tpl, mask) in _templates().items():
        threshold = KIND_THRESHOLD.get(name, MATCH_THRESHOLD)
        hits = _find_kind(search, tpl, mask, threshold)
        if not hits and abs(ws - 1.0) > zoomnorm.TOLERANCE:
            t2 = cv2.resize(tpl, None, fx=ws, fy=ws, interpolation=cv2.INTER_AREA if ws < 1 else cv2.INTER_LINEAR)
            m2 = None if mask is None else cv2.resize(mask, (t2.shape[1], t2.shape[0]), interpolation=cv2.INTER_NEAREST)
            hits = _find_kind(search, t2, m2, threshold)
        found += [(score, name, pos) for score, pos in hits]
    out = []
    for _score, name, pos in sorted(found, reverse=True):
        if all(abs(pos[0] - q[0]) + abs(pos[1] - q[1]) > 20 for _n, q in out):   # one thing, two pictures
            out.append((name, pos))
    return out


def _find_word(vision, screen, key, threshold):
    """Centre of a word on the info bar. The game writes it a little smaller when there are many buttons."""
    entry = vision.templates.get(key)
    if not entry:
        return None
    x1, y1, x2, y2 = REMOVE_REGION
    roi = cv2.cvtColor(screen[y1:y2, x1:x2], cv2.COLOR_BGR2GRAY)
    word = entry['img'] if entry['img'].ndim == 2 else cv2.cvtColor(entry['img'], cv2.COLOR_BGR2GRAY)
    best, pos = threshold, None
    for scale in WORD_SCALES:
        t = cv2.resize(word, None, fx=scale, fy=scale, interpolation=cv2.INTER_CUBIC)
        _mn, score, _ml, loc = cv2.minMaxLoc(cv2.matchTemplate(roi, t, cv2.TM_CCOEFF_NORMED))
        if score >= best:
            best, pos = score, (x1 + loc[0] + t.shape[1] // 2, y1 + loc[1] + t.shape[0] // 2)
    return pos


def _village():
    try:
        from smart.economy import _account
        return _account()[0]
    except Exception:
        return None


def _remove_selected(vision, save=True):
    screen = vision.grab()
    button = _find_word(vision, screen, 'obstacle_remove_button', REMOVE_THRESHOLD)
    if _find_word(vision, screen, 'info_upgrade_text', 0.8):
        return False                        # a building or a wall was tapped
    if _find_word(vision, screen, 'info_add_wall_text', 0.75):
        return False                        # several walls selected: there "Remove Wall" is a button too
    if not button and not save:
        return False
    if not button:
        os.makedirs('logs', exist_ok=True)
        path = os.path.join('logs', f"obstacle_bar_{time.strftime('%H-%M-%S')}.png")
        cv2.imwrite(path, screen)
        _log(f'Remove button not recognised, saved {path}')
        return False
    tap(*button)
    time.sleep(1.0)
    return True


def run(vision, cfg):
    _state['next_run'] = time.time() + INTERVAL_SECONDS
    if not _templates():
        _log('No obstacle templates in templates/obstacles yet')
        return 0
    removed, pictures = 0, 0
    found = find_obstacles(vision.grab())       # once: nothing on the village moves while this runs
    # Trees that belong to the scenery cannot be removed: what had no Remove button before comes last.
    barren = _state['no_button'].setdefault(_village(), [])
    found.sort(key=lambda f: any(abs(f[1][0] - x) + abs(f[1][1] - y) <= 30 for x, y in barren))
    for name, pos in found[:MAX_TRIES]:
        if removed >= MAX_PER_RUN:
            break
        tap(*pos)
        time.sleep(1.0)
        if _remove_selected(vision, save=not pictures):
            removed += 1
            _log(f'Removing {name[len("obstacle_"):]}')
        else:
            pictures += 1
            barren.append(pos)
            del barren[:-60]
        tap(*SAFE_TAP)
        time.sleep(0.8)
    if removed:
        left = len(found) - removed - pictures
        if left > 0:
            _state['next_run'] = time.time() + MORE_LEFT_SECONDS
        _log(f'{removed} obstacle(s) removed' + (f', {left} more next time' if left > 0 else ''))
    elif not found:
        _log('No trees, bushes, trunks or stumps found')
    return removed
