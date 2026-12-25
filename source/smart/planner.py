# smart/planner.py - upgrade planning helpers used by upgrades.py.
#
#   never idle        look for a free builder / lab every few minutes instead of every 30
#   upgrade order     start the cheapest (or the most expensive) affordable upgrade on screen first, or
#                     heroes / the Town Hall before everything else
#   war-aware heroes  while a clan war is on, do not start King / Queen / Warden / Champion / Prince / Duke
#                     upgrades (an upgrading hero cannot fight)
import re

from smart import upgrade_names

HERO_WORDS = ('king', 'queen', 'warden', 'champion', 'prince', 'duke')
WAR_BUTTON_REGION = (0, 500, 220, 660)        # home screen war button with its countdown
WINDOW_TITLE_REGION = (300, 20, 1300, 200)    # upgrade window: the building / hero name
COST_X = (1400, 1570)
NEVER_IDLE_SECONDS = 300


def _log(msg):
    print(f'[SMART] {msg}')


def _ocr(image, config='--psm 6'):
    import cv2
    import pytesseract
    big = cv2.resize(image, None, fx=2, fy=2, interpolation=cv2.INTER_CUBIC)
    try:
        return pytesseract.image_to_string(big, config=config)
    except pytesseract.TesseractNotFoundError:     # no Tesseract (a zip install): read nothing
        return ''


def interval(cfg, default):
    """Seconds between upgrade checks."""
    return NEVER_IDLE_SECONDS if (cfg or {}).get('SMART_NEVER_IDLE') else default


# FIX (12 Dec 2026): Tesseract read the whole row (time and cost together) and got most costs wrong
# or nothing (checked on 4 saved Build menus: 6 of 34 right). The cost line is now cut out and each
# white (or red) digit is matched against samples of the game's own digits (runtime/templates/digits/
# cost, taken from Build menus with known prices): 34 of 34 right on those menus.
COST_LINE_X = (1380, 1562)                    # cost digits; the resource icon starts at ~1562
_cost_digits = {}


def _cost_samples():
    if not _cost_digits:
        import os
        import cv2
        from utils.runtime_paths import resolve_resource_path
        folder = None
        for cand in (os.path.join('templates', 'digits', 'cost'),
                     resolve_resource_path(os.path.join('templates', 'digits', 'cost'))):
            if cand and os.path.isdir(cand):
                folder = cand
                break
        if folder:
            for name in sorted(os.listdir(folder)):
                img = cv2.imread(os.path.join(folder, name), cv2.IMREAD_GRAYSCALE)
                if img is not None and name[:1].isdigit():
                    _cost_digits.setdefault(name[0], []).append(cv2.resize(img, (20, 28)))
    return _cost_digits


def _cost_glyphs(screen, card):
    import cv2
    import numpy as np
    y1, y2 = card
    h = y2 - y1
    roi = screen[y1 + h // 2 - 3:y2 - 1, COST_LINE_X[0]:COST_LINE_X[1]]
    if roi.size == 0:
        return []
    hsv = cv2.cvtColor(roi, cv2.COLOR_BGR2HSV)
    r, g = roi[..., 2].astype(int), roi[..., 1].astype(int)
    mask = (((hsv[..., 2] > 200) & (hsv[..., 1] < 70)) | ((r > 200) & (r - g > 70))).astype(np.uint8) * 255
    mask = cv2.resize(mask, None, fx=2, fy=2, interpolation=cv2.INTER_LINEAR)
    _, mask = cv2.threshold(mask, 180, 255, cv2.THRESH_BINARY)
    contours, _ = cv2.findContours(mask, cv2.RETR_EXTERNAL, cv2.CHAIN_APPROX_SIMPLE)
    boxes = sorted((cv2.boundingRect(c) for c in contours), key=lambda b: b[0])
    return [mask[y:y + bh, x:x + bw] for x, y, bw, bh in boxes if bh > 14 and bw > 3]


def read_cost(screen, card):
    """Cost shown on a Build-menu row, or None when it cannot be read."""
    import cv2
    samples = _cost_samples()
    if not samples:
        return None
    text = ''
    for glyph in _cost_glyphs(screen, card):
        g = cv2.resize(glyph, (20, 28)).astype('float32')
        best, best_score = None, 0.0
        for digit, imgs in samples.items():
            for s in imgs:
                score = float(cv2.matchTemplate(g, s.astype('float32'), cv2.TM_CCOEFF_NORMED).max())
                if score > best_score:
                    best, best_score = digit, score
        if best_score < 0.6:
            return None
        text += best
    return int(text) if text else None


def order_cards(cfg, screen, cards):
    mode = str((cfg or {}).get('SMART_UPGRADE_ORDER', 'list'))
    if mode not in ('cheapest', 'priciest') or len(cards) < 2:
        return cards
    cards = [tuple(c) for c in cards]
    costs = {card: read_cost(screen, card) for card in cards}
    known = [c for c in cards if costs[c] is not None]
    unknown = [c for c in cards if costs[c] is None]
    known.sort(key=lambda c: costs[c], reverse=(mode == 'priciest'))
    return known + unknown


def war_active(vision, screen=None):
    """True when the home screen's war button shows a countdown (preparation or battle day)."""
    screen = vision.grab() if screen is None else screen
    x1, y1, x2, y2 = WAR_BUTTON_REGION
    text = _ocr(screen[y1:y2, x1:x2], '--psm 11').lower()
    return bool(re.search(r'\d+\s*[dhm]\b', text))


_war = {'active': False}


def note_home_screen(cfg, vision):
    """Call on the home village before the Build menu opens."""
    if (cfg or {}).get('SMART_WAR_AWARE_HEROES'):
        _war['active'] = war_active(vision)


def block_hero_upgrade(cfg, vision, window):
    """True when the open upgrade window is a hero and a war is on."""
    if not (cfg or {}).get('SMART_WAR_AWARE_HEROES') or not _war['active']:
        return False
    x1, y1, x2, y2 = WINDOW_TITLE_REGION
    title = _ocr(window[y1:y2, x1:x2]).lower()
    if any(word in title for word in HERO_WORDS):
        _log('War is on: leaving this hero upgrade for after the war')
        return True
    return False


# NEW (12 Dec 2026, GitHub issue 6: "only focus on certain heroes or certain upgrades above this amount
# of gold"). Two filters for the Buildings & Heroes tab of the Build menu:
#   AUTO_UPGRADE_ONLY      names, comma separated ("king, queen, eagle"): only rows whose name holds
#                          one of them. Names are read with Tesseract (row names read right on 25 of 25
#                          saved rows, upper/lower case aside).
#   AUTO_UPGRADE_MIN_COST  gold/elixir rows cheaper than this are left alone. Dark elixir rows (heroes,
#                          dark buildings) cost far less and are never held back by it.
FILTER_KINDS = ('builders', 'bb_builders')
TITLE_X = (1238, 1470)
_said = set()


def first_names(cfg, kind):
    """NEW (25 Dec, issue 24): the names that "Which upgrade first" puts ahead of all others on this tab,
    never one that the user did not choose. Empty: no such order."""
    mode = str((cfg or {}).get('SMART_UPGRADE_ORDER', 'list'))
    if mode not in ('heroes', 'townhall') or upgrade_names.SETTING.get(kind) != 'UPGRADE_PICK_BUILDINGS':
        return []
    first = dict(upgrade_names.BUILDINGS)['Heroes'] if mode == 'heroes' else ('Town Hall',)
    ticked, typed = _wanted(cfg, kind)
    if not ticked and not typed:
        return list(first)
    chosen = upgrade_names.wanted('UPGRADE_PICK_BUILDINGS', ','.join(ticked + typed))
    return [n for n in first if n in chosen]


def _say_once(key, msg):
    if key not in _said:
        _said.add(key)
        _log(msg)


def read_title(screen, card):
    import cv2
    import numpy as np
    y1, y2 = card
    h = y2 - y1
    roi = screen[y1 + 2:y1 + h // 2 + 4, TITLE_X[0]:TITLE_X[1]]
    if roi.size == 0:
        return ''
    hsv = cv2.cvtColor(roi, cv2.COLOR_BGR2HSV)
    mask = ((hsv[..., 2] > 200) & (hsv[..., 1] < 80)).astype(np.uint8) * 255
    img = cv2.resize(255 - mask, None, fx=3, fy=3, interpolation=cv2.INTER_LINEAR)
    img = cv2.copyMakeBorder(img, 12, 12, 12, 12, cv2.BORDER_CONSTANT, value=255)
    import pytesseract
    try:
        # as one line; that finds nothing in some short names (Golem, Minion): then as one word
        return (pytesseract.image_to_string(img, config='--psm 7').strip()
                or (pytesseract.image_to_string(img, config='--psm 8').strip() if (mask > 0).sum() > 200 else ''))
    except pytesseract.TesseractNotFoundError:
        return ''


def _letters(text):
    return re.sub(r'[^a-z]', '', str(text).lower())


def name_matches(title, wanted):
    """True when one of the wanted names is in the row name (OCR slips like "TOoWeR" allowed)."""
    import difflib
    t = _letters(title)
    for word in wanted:
        w = _letters(word)
        if not w:
            continue
        if w in t:
            return True
        if len(w) >= 4 and len(t) >= len(w):
            for i in range(len(t) - len(w) + 1):
                if difflib.SequenceMatcher(None, w, t[i:i + len(w) + 1]).ratio() >= 0.8:
                    return True
    return False


def cost_resource(screen, card):
    """'gold', 'elixir' or 'dark' from the icon after the cost (None when unclear)."""
    y1, y2 = card
    h = y2 - y1
    roi = screen[y1 + h // 2:y2 - 2, COST_LINE_X[1]:COST_LINE_X[1] + 30].astype(int)
    if roi.size == 0:
        return None
    b, g, r = roi[..., 0], roi[..., 1], roi[..., 2]
    gold = int(((r > 180) & (g > 150) & (b < 100)).sum())
    elixir = int(((r > 150) & (b > 150) & (g < 120)).sum())
    dark = int(((r < 90) & (g < 90) & (b < 110) & (abs(r - b) < 50)).sum())
    best = max(gold, elixir, dark)
    if best < 20:
        return None
    return 'gold' if best == gold else 'elixir' if best == elixir else 'dark'


def _wanted(cfg, kind):
    """(the ticked names, the words typed under "Only upgrade these") for a tab of the Build menu."""
    cfg = cfg or {}
    ticked = upgrade_names.chosen(cfg.get(upgrade_names.SETTING.get(kind), ''))
    return ticked, upgrade_names.chosen(cfg.get('AUTO_UPGRADE_ONLY', '')) if kind in FILTER_KINDS else []


def card_allowed(cfg, kind, screen, card):
    """False when the upgrade filters leave this Build-menu row alone."""
    cfg = cfg or {}
    ticked, typed = _wanted(cfg, kind)
    if ticked or typed:
        title = read_title(screen, card)
        if not title:
            _say_once('no-title', 'The name of an upgrade cannot be read (Tesseract missing?): with only some '
                                  'upgrades chosen, such a row is left alone')
            return False
        chosen, name = upgrade_names.pick(cfg, kind, title) if ticked else (False, None)
        if not chosen and not name_matches(title, typed):
            letters = re.sub('[^a-z]', '', title.lower())
            if ticked and not name and len(letters) > 2 and not letters.startswith('wall'):      # walls: walls.py
                _say_once(f'unknown:{letters}', f'"{title}" is not a name I know, so it is left alone. To have it '
                                              'upgraded, type its name under "Other names" of the list')
            return False
    if kind not in FILTER_KINDS:
        return True
    min_cost = int(cfg.get('AUTO_UPGRADE_MIN_COST', 0) or 0)
    if min_cost > 0 and cost_resource(screen, card) != 'dark':
        cost = read_cost(screen, card)
        if cost is None or cost < min_cost:
            return False
    return True


def filtered(cfg, kind):
    """Only some upgrades of this tab are wanted."""
    return any(_wanted(cfg, kind))


def window_allowed(cfg, kind, window, screen, card):
    """Does the upgrade window that opened belong to a chosen upgrade? The list can still be moving when a row
    is tapped, so the title of the window decides: True, False, or None when it says neither."""
    ticked, typed = _wanted(cfg, kind)
    if not ticked:
        return True
    row = upgrade_names.pick(cfg, kind, read_title(screen, card))[1]
    x1, y1, x2, y2 = WINDOW_TITLE_REGION
    for line in _ocr(window[y1:y2, x1:x2]).splitlines():
        chosen, name = upgrade_names.pick(cfg, kind, line)
        if chosen or name_matches(line, typed):
            return True
        if name:
            _log(f'The window that opened is for {name}, which is not chosen: closing it')
            return False
        if row and name_matches(line, [row]):
            return True
    # The Crafting Station shows the name of a crafted defense ("Hot Candle"), and a name the user typed in
    # may be written differently in the window: these go by their row.
    if row is None or row == 'Crafting Station' or row not in upgrade_names.names(upgrade_names.SETTING[kind]):
        return True
    return None
