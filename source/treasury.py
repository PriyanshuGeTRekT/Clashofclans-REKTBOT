# treasury.py - collect the Clan Castle Treasury (star bonus and war loot) (NEW, 29 Dec 2026, issue 58).
#
# Captured live at 1600x900: the Clan Castle carries a "Request" label while troops can be requested; selected,
# its bar has a "Treasury" button, and that window shows one green bar each for gold, elixir and dark elixir
# and a green "Collect" button. The place of the castle is remembered per account, because the label is gone
# while a request is running or the castle is full.
# All three are collected at once. What the game does with loot that does not fit is not known for sure, so the
# bot collects only while gold and elixir have room for it.
import json
import os
import time

import cv2
import numpy as np

from account_state import AccountState, account
from adb import tap

LABEL_TO_CASTLE = (9, 47)
LABEL_THRESHOLD = 0.66               # villages with the label 0.67 to 1.0, 330 other screens at most 0.5
MAX_LABELS = 3
BAR_REGION = (560, 640, 1300, 780)
TITLE_REGION = (640, 90, 1000, 190)
FILL_X = (790, 1257)                 # the inside of the three bars
FILL_ROWS = ((226, 262), (300, 334), (380, 414))
COLLECT_REGION = (680, 590, 950, 720)
WINDOW_CLOSE = (1250, 142)
SAFE_TAP = (1544, 578)
TREASURY_SHARE = 0.35                # a full Treasury is about a third of the storages
CHECK_SECONDS = 3600
RETRY_SECONDS = 900                  # the castle was not found: the label comes and goes
PLACES_FILE = os.path.join('logs', 'clan_castle.json')

_state = AccountState({'next_run': 0.0})


def _log(msg):
    print(f'[TREASURY] {msg}')


def due(cfg):
    return bool(cfg.get('TREASURY_COLLECT', False)) and time.time() >= _state['next_run']


def _places():
    try:
        with open(PLACES_FILE, encoding='utf-8') as f:
            saved = json.load(f)
        return saved if isinstance(saved, dict) else {}
    except (OSError, ValueError):
        return {}


def _remember(place):
    places = _places()
    if places.get(account() or '') == list(place):
        return
    places[account() or ''] = list(place)
    try:
        os.makedirs(os.path.dirname(PLACES_FILE), exist_ok=True)
        with open(PLACES_FILE, 'w', encoding='utf-8') as f:
            json.dump(places, f)
    except OSError:
        pass


def _save(screen, tag):
    os.makedirs('logs', exist_ok=True)
    path = os.path.join('logs', f"treasury_{tag}_{time.strftime('%H-%M-%S')}.png")
    cv2.imwrite(path, screen)
    return path


def _candidates(vision):
    """Where the castle can be: the label over it first, then the place it was found at before."""
    from collect import _find_all
    dx, dy = LABEL_TO_CASTLE
    found = [(x + dx, y + dy) for x, y in
             _find_all(vision, vision.grab(), 'castle_request_label', LABEL_THRESHOLD)[:MAX_LABELS]]
    known = _places().get(account() or '')
    if isinstance(known, list) and len(known) == 2 and not any(
            abs(known[0] - x) < 25 and abs(known[1] - y) < 25 for x, y in found):
        found.append((int(known[0]), int(known[1])))
    return found


def _open(vision):
    """Select the castle and open its Treasury. The picture of the open window, or None."""
    for place in _candidates(vision):
        tap(*place)
        time.sleep(1.3)
        button = vision.match_template(vision.grab(), 'castle_treasury_button', 0.8, region=BAR_REGION)
        if not button:
            tap(*SAFE_TAP)
            time.sleep(0.7)
            continue
        _remember(place)
        tap(*button)
        for _ in range(6):
            time.sleep(0.6)
            screen = vision.grab()
            if _is_open(vision, screen):
                time.sleep(0.4)
                return vision.grab()
        _log(f'The Treasury window did not open, saved {_save(vision.grab(), "window")}')
        return None
    _log('The Clan Castle was not found (it shows best while "Request" stands over it), looking again later')
    return None


def _is_open(vision, screen):
    return bool(vision.match_template(screen, 'castle_treasury_title', 0.8, region=TITLE_REGION))


def _green(hsv):
    return (hsv[..., 0] >= 35) & (hsv[..., 0] <= 85) & (hsv[..., 1] > 110) & (hsv[..., 2] > 90)


def fill(screen):
    """How full the three bars are, 0.0 to 1.0 (gold, elixir, dark elixir)."""
    x1, x2 = FILL_X
    out = []
    for y1, y2 in FILL_ROWS:
        green = _green(cv2.cvtColor(screen[y1:y2, x1:x2], cv2.COLOR_BGR2HSV))
        rows = [int(np.flatnonzero(row)[-1]) + 1 for row in green if row.sum() > 4]
        out.append(round(float(np.median(rows)) / (x2 - x1), 3) if len(rows) >= 3 else 0.0)
    return tuple(out)


def _collect_button(screen):
    """The Collect button when it is green."""
    x1, y1, x2, y2 = COLLECT_REGION
    mask = _green(cv2.cvtColor(screen[y1:y2, x1:x2], cv2.COLOR_BGR2HSV))
    if mask.mean() < 0.35:
        return None
    ys, xs = np.nonzero(mask)
    return x1 + int(np.median(xs)), y1 + int(np.median(ys))


def has_room(storages, bars):
    """Do gold and elixir fit into the storages?"""
    return all(storages.get(name, 1.0) + TREASURY_SHARE * share <= 1.0
               for name, share in zip(('gold', 'elixir'), bars))


def _close(vision):
    for _ in range(3):
        if not _is_open(vision, vision.grab()):
            break
        tap(*WINDOW_CLOSE)
        time.sleep(0.8)
    tap(*SAFE_TAP)
    time.sleep(0.4)


def run(vision, cfg):
    """Look into the Treasury and collect it when it is full enough. True when it was collected."""
    _state['next_run'] = time.time() + RETRY_SECONDS
    storages = vision.get_loot_bar_fill_ratios()
    screen = _open(vision)
    if screen is None:
        return False
    try:
        _state['next_run'] = time.time() + CHECK_SECONDS
        bars, wanted = fill(screen), int(cfg.get('TREASURY_MIN_FILL', 90) or 0)
        percent = round(100 * max(bars))
        if percent < max(1, wanted):
            _log(f'{percent} % full, collecting from {wanted} %')
            return False
        if not has_room(storages, bars):
            _log(f'{percent} % full, but the storages have no room for it (gold {storages.get("gold", 0):.0%}, '
                 f'elixir {storages.get("elixir", 0):.0%})')
            return False
        button = _collect_button(screen)
        if not button:
            _log(f'No green Collect button, saved {_save(screen, "collect")}')
            return False
        tap(*button)
        time.sleep(1.5)
        okay = vision.find_okay_button()                 # in case the game asks once more
        if okay:
            tap(*okay)
            time.sleep(1.2)
        after = vision.grab()
        if _is_open(vision, after) and max(fill(after)) > max(bars) - 0.05:
            _log(f'Collect changed nothing, saved {_save(after, "collect")}')
            return False
        _log(f'Collected ({percent} % full)')
        return True
    finally:
        _close(vision)
