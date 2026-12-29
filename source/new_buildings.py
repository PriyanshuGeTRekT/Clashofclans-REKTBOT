# new_buildings.py - place buildings the village does not have yet (NEW, 29 Dec 2026, issue 55).
#
# The Build menu lists them among the upgrades, with the name and the word "New" in light green (seen live).
# A tap on such a row closes the menu and shows the building on a free spot, with a red X and a green tick next
# to each other. Only that pair is ever answered: the tick to build, the X when the spot is not free. No other
# window is confirmed, so nothing is bought with gems.
import os
import time

import cv2
import numpy as np

from adb import swipe, tap

NAME_X = (1242, 1395)                # name and "New", right of the picture
NEW_PIXELS = 250                     # a new building 644, every other row of 149 menus at most 95
PAIR_REGION = (160, 60, 1420, 780)
SIDE = (34, 130)                     # px, width and height of the two buttons
MAX_WALLS = 10                       # after a wall the game offers the next one at once
MAX_SCROLLS = 16

_state = {'skip': set()}


def _log(msg):
    print(f'[BUILD] {msg}')


def is_new(screen, card):
    """Is this row of the Build menu a building that is not placed yet?"""
    y1, y2 = card
    h, s, v = cv2.split(cv2.cvtColor(screen[y1:y2, NAME_X[0]:NAME_X[1]], cv2.COLOR_BGR2HSV))
    return int(((h >= 33) & (h <= 52) & (s > 120) & (v > 190)).sum()) >= NEW_PIXELS


def _buttons(hsv, ranges):
    """Solid, about square buttons of one colour with a white sign on them: [(x, y, w, h)], x and y the centre."""
    x0, y0, x1, y1 = PAIR_REGION
    part = hsv[y0:y1, x0:x1]
    mask = np.zeros(part.shape[:2], np.uint8)
    for lo, hi in ranges:
        mask |= cv2.inRange(part, np.array(lo), np.array(hi))
    mask = cv2.morphologyEx(mask, cv2.MORPH_OPEN, np.ones((5, 5), np.uint8))
    out = []
    for c in cv2.findContours(mask, cv2.RETR_LIST, cv2.CHAIN_APPROX_SIMPLE)[0]:
        x, y, w, h = cv2.boundingRect(c)
        if not (SIDE[0] <= w <= SIDE[1] and SIDE[0] <= h <= SIDE[1] and 0.7 <= w / h <= 1.45):
            continue
        # its own colour has to fill it: the grass around a button leaves a hole of the same size
        if cv2.contourArea(cv2.convexHull(c)) < 0.7 * w * h or (mask[y:y + h, x:x + w] > 0).mean() < 0.4:
            continue
        inside = part[y + h // 5:y + h - h // 5, x + w // 5:x + w - w // 5]
        white = float(((inside[..., 1] < 60) & (inside[..., 2] > 200)).mean())
        if 0.08 <= white <= 0.7:
            out.append((x0 + x + w // 2, y0 + y + h // 2, w, h))
    return out


def find_pair(screen):
    """(tick, x) of a building that waits to be placed. tick is None when its spot is not free (grey tick);
    None when no such pair is on the screen."""
    hsv = cv2.cvtColor(screen, cv2.COLOR_BGR2HSV)
    red = _buttons(hsv, (((0, 130, 140), (9, 255, 255)), ((170, 130, 140), (180, 255, 255))))
    green = _buttons(hsv, (((33, 95, 165), (85, 255, 255)),))        # grass is darker, about 120
    grey = _buttons(hsv, (((0, 0, 90), (180, 40, 185)),))
    for others, free in ((green, True), (grey, False)):
        for rx, ry, rw, rh in red:
            for x, y, w, h in others:
                if (abs(y - ry) <= 0.3 * rh and 0.75 <= w / rw <= 1.35 and 0.75 <= h / rh <= 1.35
                        and 0.9 * rw <= abs(x - rx) <= 4.5 * rw):
                    return ((x, y) if free else None), (rx, ry)
    return None


def _wait_pair(vision, seconds=4.0):
    end = time.time() + seconds
    while True:
        pair = find_pair(vision.grab())
        if pair or time.time() >= end:
            return pair
        time.sleep(0.5)


def _save(screen, tag):
    os.makedirs('logs', exist_ok=True)
    path = os.path.join('logs', f"new_building_{tag}_{time.strftime('%H-%M-%S')}.png")
    cv2.imwrite(path, screen)
    return path


def _answer(vision):
    """Place what the game offers after the tap on the row. True when something was placed."""
    pair = _wait_pair(vision)
    if not pair:
        _log(f'The building did not show with a tick and an X, saved {_save(vision.grab(), "no_tick")}')
        return False
    placed = 0
    while pair:
        tick, cross = pair
        if not tick or placed >= MAX_WALLS:
            if not placed:
                _log(f'No free spot for it, saved {_save(vision.grab(), "no_spot")}')
            tap(*cross)
            time.sleep(0.8)
            break
        tap(*tick)
        time.sleep(1.5)
        after = find_pair(vision.grab())
        if after and after[0] and abs(after[0][0] - tick[0]) < 8 and abs(after[0][1] - tick[1]) < 8:
            _log(f'The tick changed nothing, saved {_save(vision.grab(), "stuck")}')
            tap(*after[1])
            time.sleep(0.8)
            break
        placed += 1
        pair = after
    return placed > 0


def place(vision, kind, free):
    """Place up to `free` new buildings from the open village's Build menu. Returns how many were placed."""
    import upgrades as menu
    done = 0
    while done < free:
        row = _next_row(vision, menu, kind)
        if row is None:
            break
        screen, card, sig = row
        _state['skip'].add(sig)              # one try per building and session, whatever comes of it
        before = menu._free_count(vision, kind, screen)
        tap((menu.LIST_X[0] + menu.LIST_X[1]) // 2, (card[0] + min(card[1], card[0] + 90)) // 2)
        if not _answer(vision):
            tap(*menu.SAFE_TAP)
            time.sleep(0.6)
            menu.close_menu(vision)
            continue
        _state['skip'].discard(sig)          # there can be more than one of it
        done += 1
        now = menu._free_count(vision, kind)
        _log(f'New building placed (free builders {before} -> {now})')
        if not now:
            break
    menu.close_menu(vision)
    return done


def _next_row(vision, menu, kind):
    """(screen, card, signature) of the first new building that can be paid, None at the end of the list."""
    if not menu.open_menu(vision):
        return None
    tap(*menu.TABS[kind])
    time.sleep(1.2)
    screen, still = vision.grab(), 0
    for _ in range(MAX_SCROLLS):
        for card in menu.find_cards(screen):
            if is_new(screen, card) and menu.card_affordable(screen, card):
                sig = menu._account(), menu._signature(screen, card)
                if sig not in _state['skip']:
                    return screen, card, sig
        page = screen
        swipe(*menu.SCROLL, duration=500)
        time.sleep(1.0)
        screen = vision.grab()
        if menu._same_page(page, screen):
            still += 1
            if still >= 2:
                break
        else:
            still = 0
    return None
