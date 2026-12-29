# trader.py - buy with Raid Medals at the Trader (NEW, 29 Dec 2026, issue 28).
#
# From pictures of the shop at 1600x900: the Trader's tent stands beside the Super Troop barrel, outside the
# village. A tap opens "Weekly Deals" (or "Event Deals") with tabs on the left; the Raid Medals tab lists cards in
# three columns: name, how many are left ("2/2"), picture, price. Bottom left: your medals. A card that is used up
# carries a "Sold Out!" board, one you cannot use now (full storages) is grey, a price you cannot pay is red.
# A tap on a card asks "Buy Deal?" with one green button: the price and a medal.
#
# Medals are only spent on what is ticked, only while enough of them stay, and only on a button that shows the
# medal and the price of the card. After each purchase the medals must be lower by exactly that price; if
# anything looks different, the bot stops buying, saves a picture and leaves the shop.
import os
import time

import cv2
import numpy as np

from account_state import AccountState
from adb import swipe, tap

# (picture, from its middle to the tent); the look depends on the scenery
LANDMARKS = (('trader_tent_1', (0, 0)), ('trader_tent_2', (0, 0)),
             ('trader_barrel_1', (62, -52)), ('trader_barrel_2', (60, -60)))
LANDMARK_SCALES = (1.0, 0.92, 0.86, 1.08, 1.16)
LANDMARK_THRESHOLD = 0.78            # the right ones 0.78 to 1.0, 500 other screens at most 0.72
VILLAGE = (90, 90, 1240, 620)
TITLE_REGION = (560, 50, 1060, 130)
TABS_REGION = (170, 190, 440, 480)
CLOSE = (1385, 95)
BALANCE_REGION = (195, 798, 372, 838)
LIST = (440, 137, 1415, 848)
CARDS_X = (478, 792, 1107)           # left edges; a card is 266 x 330
NAME_AT = (38, 10)                   # the name pictures were cut here
NAME_THRESHOLD = 0.8
PRICE_AT = (62, 266, 172, 306)       # inside the card
MEDAL_AT = (164, 256, 236, 324)
CARD_HEIGHT = 330
SCROLL = (766, 700, 766, 420)        # between two columns, so that it never ends as a tap on a card
SAFE_TAP = (1544, 578)
QUESTION_REGION = (560, 225, 1040, 325)      # "Buy Deal?", the window after a tap on a card
QUESTION_CLOSE = (1126, 272)
BUTTON_REGION = (560, 470, 1040, 670)
BUTTON_MEDAL = (1.6, 1.55, 1.65, 1.5, 1.7)   # the medal on its button is that much larger than on a card
MAX_BUYS = 24
CHECK_SECONDS = 6 * 3600
RETRY_SECONDS = 1800
MISSES = 3                           # the Trader was not found this often: look again after CHECK_SECONDS only

_state = AccountState({'next_run': 0.0, 'missed': 0}, own=('next_run', 'missed'))


def _log(msg):
    print(f'[TRADER] {msg}')


def wanted(cfg):
    """What may be bought, spelled as in the list. Nothing ticked buys nothing."""
    from smart import upgrade_names
    known = set(upgrade_names.names('RAID_MEDALS_PICK'))
    return [n for n in upgrade_names.wanted('RAID_MEDALS_PICK', cfg.get('RAID_MEDALS_PICK')) if n in known]


def due(cfg):
    return bool(cfg.get('RAID_MEDALS_BUY', False)) and bool(wanted(cfg)) and time.time() >= _state['next_run']


def _save(screen, tag):
    os.makedirs('logs', exist_ok=True)
    path = os.path.join('logs', f"trader_{tag}_{time.strftime('%H-%M-%S')}.png")
    cv2.imwrite(path, screen)
    return path


def key_of(name):
    return 'deal_' + name.lower().replace(' ', '_')


def _gray(vision, key):
    tpl = vision.templates.get(key)
    if not tpl:
        return None
    img = tpl['img']
    return cv2.cvtColor(img, cv2.COLOR_BGR2GRAY) if img.ndim == 3 else img


def find_tent(vision, screen):
    """Where to tap for the Trader, best first."""
    x1, y1, x2, y2 = VILLAGE
    gray = cv2.cvtColor(screen[y1:y2, x1:x2], cv2.COLOR_BGR2GRAY)
    found = []
    for key, (dx, dy) in LANDMARKS:
        tpl = _gray(vision, key)
        if tpl is None:
            continue
        for s in LANDMARK_SCALES:
            t = tpl if s == 1.0 else cv2.resize(tpl, None, fx=s, fy=s, interpolation=cv2.INTER_AREA)
            _mn, score, _ml, loc = cv2.minMaxLoc(cv2.matchTemplate(gray, t, cv2.TM_CCOEFF_NORMED))
            if score >= LANDMARK_THRESHOLD:
                found.append((score, (int(x1 + loc[0] + t.shape[1] / 2 + dx * s),
                                      int(y1 + loc[1] + t.shape[0] / 2 + dy * s))))
    out = []
    for _score, place in sorted(found, reverse=True):
        if all(abs(place[0] - x) > 20 or abs(place[1] - y) > 20 for x, y in out):
            out.append(place)
    return out[:3]


def is_open(vision, screen):
    return bool(vision.match_template(screen, 'trader_title', 0.85, region=TITLE_REGION))


def raid_tab(vision, screen):
    """(place, chosen) of the Raid Medals tab, None when it does not show."""
    tab = vision.match_template(screen, 'trader_tab', 0.8, region=TABS_REGION)
    if not tab:
        return None
    x, y = tab
    b, g, r = (int(v) for v in np.median(screen[y - 26:y - 20, x - 60:x + 60].reshape(-1, 3), axis=0))
    return tab, g > r + 25 and g > b + 60


def _number(vision, roi):
    """The white or red number in a cut-out of the shop, None when a digit cannot be read."""
    p = roi.astype(int)
    white = p.min(axis=2) > 205
    red = ((p[..., 2] > 225) & (p[..., 1] > 110) & (p[..., 1] < 170) & (p[..., 0] > 100) & (p[..., 0] < 160))
    mask = cv2.resize((white | red).astype(np.uint8) * 255, None, fx=2.0, fy=2.0)
    _, mask = cv2.threshold(mask, 128, 255, cv2.THRESH_BINARY)
    contours, _ = cv2.findContours(mask, cv2.RETR_EXTERNAL, cv2.CHAIN_APPROX_SIMPLE)
    text = ''
    for x, y, w, h in sorted(cv2.boundingRect(c) for c in contours):
        if h < 30 or w < 8:
            continue
        glyph = cv2.copyMakeBorder(mask[y:y + h, x:x + w], 4, 4, 4, 4, cv2.BORDER_CONSTANT)
        text += str(vision.match_digit(glyph) or '?')
    return int(text) if text.isdigit() else None


def balance(vision, screen):
    x1, y1, x2, y2 = BALANCE_REGION
    return _number(vision, screen[y1:y2, x1:x2])


def _is_red(roi):
    p = roi.astype(int)
    red = (p[..., 2] > 225) & (p[..., 1] > 110) & (p[..., 1] < 170) & (p[..., 0] > 100) & (p[..., 0] < 160)
    return red.sum() > 60


def _sold_out(card):
    """The brown "Sold Out!" board lies across the middle of the card."""
    hsv = cv2.cvtColor(card[150:240, 6:260], cv2.COLOR_BGR2HSV)
    board = (hsv[..., 0] >= 8) & (hsv[..., 0] <= 16) & (hsv[..., 1] > 190) & (hsv[..., 2] > 110)
    return board.mean() > 0.35


def cards(vision, screen, names):
    """The cards of `names` whose name and price are both in view: a list of dicts."""
    lx1, ly1, lx2, ly2 = LIST
    gray = cv2.cvtColor(screen, cv2.COLOR_BGR2GRAY)
    hits = []
    for name in names:
        tpl = _gray(vision, key_of(name))
        if tpl is None:
            continue
        h, w = tpl.shape[:2]
        for left in CARDS_X:
            x = left + NAME_AT[0] - 6
            res = cv2.matchTemplate(gray[ly1:ly2, x:x + w + 12], tpl, cv2.TM_CCOEFF_NORMED)
            _mn, score, _ml, loc = cv2.minMaxLoc(res)
            if score >= NAME_THRESHOLD:
                hits.append((score, name, x + loc[0] - NAME_AT[0], ly1 + loc[1] - NAME_AT[1]))
    out = []
    for _score, name, left, top in sorted(hits, reverse=True):
        if any(abs(left - c['left']) < 60 and abs(top - c['top']) < 60 for c in out):
            continue                                            # another name fits this card better
        if top + PRICE_AT[3] + 14 > ly2 or any(c['name'] == name for c in out):
            continue
        card = screen[top:top + CARD_HEIGHT, left:left + 266]
        x1, y1, x2, y2 = PRICE_AT
        price = card[y1:y2, x1:x2]
        b, _g, r = (float(v) for v in np.median(card[80:240, 8:20].reshape(-1, 3), axis=0))
        out.append({'name': name, 'left': left, 'top': top, 'tap': (left + 133, top + 160),
                    'price': _number(vision, price), 'red': _is_red(price), 'sold_out': _sold_out(card),
                    'grey': r - b < 12,
                    'medal': bool(vision.match_template(card, 'trader_medal', 0.8, region=MEDAL_AT))})
    return sorted(out, key=lambda c: (c['top'] // 40, c['left']))         # the order of the shop


def asks(vision, screen):
    return bool(vision.match_template(screen, 'trader_question', 0.85, region=QUESTION_REGION))


def _leave_question(vision):
    if asks(vision, vision.grab()):
        tap(*QUESTION_CLOSE)
        time.sleep(0.8)


def medal_button(vision, screen, price):
    """The green button of "Buy Deal?": it must show the medal and this very price."""
    if not asks(vision, screen):
        return None
    bx1, by1, bx2, by2 = BUTTON_REGION
    screen = screen[by1:by2, bx1:bx2]
    hsv = cv2.cvtColor(screen, cv2.COLOR_BGR2HSV)
    green = cv2.inRange(hsv, np.array([35, 70, 110]), np.array([85, 255, 255]))     # with its light stripe
    green = cv2.morphologyEx(green, cv2.MORPH_CLOSE, np.ones((25, 25), np.uint8))
    n, _labels, stats, _c = cv2.connectedComponentsWithStats(green)
    medal = _gray(vision, 'trader_medal')
    if medal is None:
        return None
    medal = medal[10:44, 10:42]                                 # without the corners, which show the card
    for x, y, w, h, area in stats[1:n]:
        if not (220 <= w <= 400 and 90 <= h <= 170 and area > 0.6 * w * h):
            continue
        roi = screen[y:y + h, x:x + w]
        gray, best = cv2.cvtColor(roi, cv2.COLOR_BGR2GRAY), (0.0, 0, 0)
        for s in BUTTON_MEDAL:
            t = cv2.resize(medal, None, fx=s, fy=s, interpolation=cv2.INTER_CUBIC)
            if t.shape[0] > h or t.shape[1] > w:
                continue
            _mn, score, _ml, loc = cv2.minMaxLoc(cv2.matchTemplate(gray, t, cv2.TM_CCOEFF_NORMED))
            best = max(best, (score, loc[0], t.shape[1]))
        score, mx, _mw = best
        left = roi[:, :max(1, mx - 6)]
        if score >= 0.8 and left.shape[1] > 20 and _number(vision, left) == price:
            return int(bx1 + x + w / 2), int(by1 + y + h / 2)
    return None


def _wait(vision, test, seconds=4.0):
    """The first picture for which `test` holds, or None."""
    until = time.time() + seconds
    while True:
        screen = vision.grab()
        if test(screen):
            return screen
        if time.time() >= until:
            return None
        time.sleep(0.4)


def _open(vision):
    """Open the shop on its Raid Medals tab. The picture of it, or None."""
    places = find_tent(vision, vision.grab())
    for place in places:
        tap(*place)
        if _wait(vision, lambda s: is_open(vision, s)) is not None:
            break
        tap(*SAFE_TAP)
        time.sleep(0.7)
    else:
        if not places:
            _log(f'The Trader was not found on this scenery, saved {_save(vision.grab(), "not_found")}')
        else:
            _log(f'The shop did not open, saved {_save(vision.grab(), "not_open")}')
        return None
    time.sleep(0.5)
    for _ in range(3):
        screen = vision.grab()
        tab = raid_tab(vision, screen)
        if tab and tab[1]:
            return screen
        if tab:
            tap(*tab[0])
        time.sleep(1.0)
    _log(f'The Raid Medals tab was not found, saved {_save(vision.grab(), "tab")}')
    return None


def _close(vision):
    for _ in range(4):
        screen = vision.grab()
        if not is_open(vision, screen):
            break
        tap(*CLOSE)
        time.sleep(0.9)
    tap(*SAFE_TAP)
    time.sleep(0.4)


def _buy(vision, card, before):
    """Buy one. The medals left, or None when it did not go as expected (nothing more is bought then)."""
    name, price = card['name'], card['price']
    tap(*card['tap'])
    time.sleep(0.8)
    button = []

    def answered(screen):                                      # bought at once, or the game asks first
        button[:] = [medal_button(vision, screen, price)]
        return bool(button[0]) or balance(vision, screen) == before - price

    if _wait(vision, answered) is None:
        _log(f'{name}: no button with {price} medals on it, stopping, saved {_save(vision.grab(), "question")}')
        _leave_question(vision)
        return None
    if button[0]:
        tap(*button[0])
    after = _wait(vision, lambda s: is_open(vision, s) and balance(vision, s) == before - price)
    if after is None:
        _log(f'{name}: the medals did not go down by {price}, stopping, saved {_save(vision.grab(), "bought")}')
        _leave_question(vision)
        return None
    _log(f'Bought {name} for {price} medals, {before - price} left')
    return before - price


def shop(vision, names, keep, screen):
    """Go down the list once and buy. How many were bought."""
    bought, seen, last = 0, set(), None
    medals = balance(vision, screen)
    if medals is None:
        _log(f'Your medals could not be read, nothing bought, saved {_save(screen, "medals")}')
        return 0
    for _page in range(10):
        for card in cards(vision, screen, [n for n in names if n not in seen]):
            name = card['name']
            seen.add(name)
            while not (card['sold_out'] or card['grey'] or card['red']):
                if not card['price'] or not card['medal']:
                    _log(f'{name}: the price could not be read, left alone')
                    break
                if medals - card['price'] < keep:
                    _log(f'{name} costs {card["price"]}: {medals} medals, {keep} stay')
                    break
                if bought >= MAX_BUYS:
                    return bought
                left = _buy(vision, card, medals)
                if left is None:
                    return bought
                medals, bought = left, bought + 1
                time.sleep(0.6)
                again = [c for c in cards(vision, vision.grab(), [name]) if abs(c['top'] - card['top']) < 40]
                if not again:
                    break
                card = again[0]
        if len(seen) == len(names):
            break
        swipe(*SCROLL, duration=900)
        time.sleep(1.1)
        screen = vision.grab()
        view = cv2.resize(screen[LIST[1]:LIST[3], LIST[0]:LIST[2]], (120, 90), interpolation=cv2.INTER_AREA)
        if last is not None and np.abs(view.astype(int) - last.astype(int)).mean() < 1.5:
            break                                               # the end of the list
        last = view
    missing = [n for n in names if n not in seen]
    if missing:
        _log(f'Not in the shop now: {", ".join(missing)}')
    return bought


def run(vision, cfg):
    """Open the shop and buy what is ticked. How many were bought."""
    _state['next_run'] = time.time() + CHECK_SECONDS
    names, keep = wanted(cfg), max(0, int(cfg.get('RAID_MEDALS_KEEP', 0) or 0))
    try:
        screen = _open(vision)
        if screen is None:
            _state['missed'] = _state['missed'] + 1
            if _state['missed'] < MISSES:
                _state['next_run'] = time.time() + RETRY_SECONDS
            return 0
        _state['missed'] = 0
        bought = shop(vision, names, keep, screen)
        if not bought:
            _log('Nothing bought this time')
        return bought
    finally:
        _close(vision)
