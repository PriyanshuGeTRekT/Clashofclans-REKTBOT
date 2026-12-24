# smart/builder_timers.py - when does each builder become free? Telegram /builders (GitHub issue 14, PR 30).
#
# The Builders tab of the Build menu lists the running upgrades first, with name and time left. While the
# Telegram remote is on, the bot looks at that list every 30 minutes in each home village (and right after
# it started an upgrade) and keeps the finish times per account. It only looks: nothing is tapped but the
# menu itself. No account is switched for it: an account that is not being played shows its last list.
#
# The times are matched letter by letter against samples of the game's own font (runtime/templates/digits/
# time). Tesseract lost thin letters: 9 of 24 times were wrong on Windows (3d 21h read as 3d 2h).
import difflib
import json
import os
import re
import time

import cv2
import numpy as np

from smart import planner
from utils.runtime_paths import resolve_resource_path, resolve_writable_path

INTERVAL_SECONDS = 1800
KEEP_SECONDS = 14 * 86400            # an account that was not looked at for this long is dropped
LIST_Y = (60, 800)
FRAME_X = (1200, 1540)               # a running row has a black frame, nothing else in the list has one
ROW_GAP = (34, 46)                   # height between its upper and lower line
NAME_X = (1185, 1440)
TIME_X = (1488, 1566)                # between the helper's picture and the clock
HELPER_END = 8                       # a helper's picture ends before this; only the longest times reach it
MAX_GAP = 9                          # between two letters: 1 or 2, after a unit 6 or 7
WHITE = (235, 220, 205)              # brightness limits: at the first one the letters never touch
MIN_SCORE = 0.85                     # right letters from lists without a sample here: 0.94 and up
UNITS = {'d': 86400, 'h': 3600, 'm': 60, 's': 1}
LIMITS = {'d': 100, 'h': 24, 'm': 60, 's': 60}
NAMES = (
    'Archer Queen', 'Barbarian King', 'Grand Warden', 'Royal Champion', 'Minion Prince', 'Dragon Duke',
    'Town Hall', 'Clan Castle', 'Blacksmith', 'Hero Hall', 'Laboratory', 'Pet House', 'Workshop',
    'Army Camp', 'Barracks', 'Dark Barracks', 'Squad Barracks', 'Spell Factory', 'Dark Spell Factory',
    'Gold Storage', 'Elixir Storage', 'Dark Elixir Storage', 'Gold Mine', 'Elixir Collector',
    'Dark Elixir Drill', "Builder's Hut", 'Helper Hut', 'Crafting Station', 'Cannon', 'Archer Tower',
    'Multi-Archer Tower', 'Ricochet Cannon', 'Multi-Gear Tower', 'Mortar', 'Air Defense', 'Wizard Tower',
    'Air Sweeper', 'Hidden Tesla', 'Bomb Tower', 'X-Bow', 'Super Wizard Tower', 'Inferno Tower', 'Eagle Artillery', 'Scattershot',
    'Monolith', 'Spell Tower', 'Spiky Tower', 'Revenge Tower', 'Firecracker Tower', 'Firespitter', 'Smasher',
    'Longshot', 'Bomb', 'Giant Bomb', 'Giga Bomb', 'Air Bomb', 'Seeking Air Mine', 'Spring Trap',
    'Skeleton Trap', 'Tornado Trap', 'Wall',
)

_state = {'next': {}}                # {account: time of the next look}
_samples = {}
_loaded = []


def _log(msg):
    print(f'[BUILDERS] {msg}')


# ------------------------------------------------------------------ reading the list
def running_rows(screen):
    """[(y1, y2), ...] of the running upgrades, from the top; also when the list is scrolled."""
    y1, y2 = LIST_Y
    dark = (screen[y1:y2, FRAME_X[0]:FRAME_X[1]].max(axis=2) < 45).mean(axis=1) > 0.9
    lines = []
    for y in np.where(dark)[0] + y1:
        if lines and y - lines[-1][1] <= 1:
            lines[-1][1] = int(y)
        else:
            lines.append([int(y), int(y)])
    rows, i = [], 0
    while i + 1 < len(lines):
        if ROW_GAP[0] <= lines[i + 1][0] - lines[i][1] <= ROW_GAP[1]:
            rows.append((lines[i][0], lines[i + 1][1]))
            i += 2
        else:
            i += 1
    return rows


def _letters():
    if not _loaded:
        _loaded.append(True)
        folder = str(resolve_resource_path(os.path.join('templates', 'digits', 'time')))
        for name in sorted(os.listdir(folder)) if os.path.isdir(folder) else []:
            # not cv2.imread: on Windows it cannot open a path like C:/Users/Jörg
            img = cv2.imdecode(np.fromfile(os.path.join(folder, name), np.uint8), cv2.IMREAD_GRAYSCALE)
            if img is not None:
                _samples.setdefault(name[0], []).append(img[1:15, 1:15].astype(np.float32))
    return _samples


def cut_letter(white, box):
    """One letter with its soft edge on an even 16x16 ground: without its neighbours, which a narrow 1 is
    mistaken for a 0 or 8 with. All letters are drawn at one size, so nothing is scaled."""
    x, y, w, h = box
    piece = white[max(0, y - 1):y + h + 1, max(0, x - 1):x + w + 1][:15, :15]
    patch = np.full((16, 16), 60, np.uint8)
    top, left = 1 + (y == 0), 1 + (x == 0)
    piece = piece[:16 - top, :16 - left]
    patch[top:top + piece.shape[0], left:left + piece.shape[1]] = piece
    return patch


def _letter(patch):
    """The best matching letter, or '' when none is close."""
    patch = patch.astype(np.float32)
    score, best = max(((float(cv2.matchTemplate(patch, s, cv2.TM_CCOEFF_NORMED).max()), c)
                       for c, samples in _letters().items() for s in samples), default=(0.0, ''))
    return best if score >= MIN_SCORE else ''


def parse_time(text):
    """Seconds for '3d21h', '18h5m', '40m0s' or '5d'; None for anything the game never shows."""
    m = re.fullmatch(r'(0|[1-9]\d?)([dhms])(?:(0|[1-9]\d?)([dhms]))?', text or '')
    if not m:
        return None
    parts = [(int(m[1]), m[2])] + ([(int(m[3]), m[4])] if m[3] else [])
    if len(parts) == 2 and (parts[0][0] == 0 or 'dhms'.index(parts[1][1]) != 'dhms'.index(parts[0][1]) + 1):
        return None
    if any(n >= LIMITS[u] for n, u in parts):
        return None
    return sum(n * UNITS[u] for n, u in parts)


def _read_time_at(white, limit):
    """The letters found at one brightness limit, '?' for every piece that is not a whole letter."""
    count, _labels, stats, _c = cv2.connectedComponentsWithStats((white > limit).astype(np.uint8), connectivity=4)
    pieces = []
    for x, y, w, h, area in sorted(tuple(int(v) for v in stats[i][:5]) for i in range(1, count)):
        if area >= 3:
            whole = 8 <= h <= 13 and 3 <= y <= 9 and w >= 3
            letter = _letter(cut_letter(white, (x, y, w, h))) if whole else ''
            pieces.append((x, x + w, letter or '?', y <= 9 and h >= 8))
    # Left of the time is a helper's picture. It ends where "10h 48m" and other long times begin, so a tall
    # piece close to the next letter is taken for a letter ("10h48m" was read as "48m" without this).
    while pieces and pieces[0][1] <= HELPER_END and not (
            pieces[0][3] and len(pieces) > 1 and pieces[1][0] - pieces[0][1] <= 4):
        pieces.pop(0)
    text = ''
    for i, (x, _end, letter, _tall) in enumerate(pieces):
        if i and x - pieces[i - 1][1] > MAX_GAP:
            text += '?'                              # a letter is missing in between
        text += letter
    return text


def read_time_left(screen, row):
    """Seconds left on a running row, or None. Better no time than a wrong one: every piece must be a letter,
    and the brightness limits must not contradict each other."""
    white = screen[row[0] + 8:row[1] - 7, TIME_X[0]:TIME_X[1]].min(axis=2)     # white: bright in all colours
    found = {parse_time(_read_time_at(white, limit)) for limit in WHITE} - {None}
    return found.pop() if len(found) == 1 else None


def _known_name(text):
    """The game's spelling for a name as Tesseract read it ('ARCHeRQueen'), or None."""
    letters = re.sub('[^a-z]', '', text.lower())
    if len(letters) < 3:
        return None
    scored = sorted(((difflib.SequenceMatcher(None, letters, re.sub('[^a-z]', '', n.lower())).ratio(), n)
                     for n in NAMES), reverse=True)
    (best, name), second = scored[0], scored[1][0]
    same_length = abs(len(letters) - len(re.sub('[^a-z]', '', name.lower()))) <= 2   # else an unknown longer name
    return name if best >= 0.8 and best - second >= 0.05 and same_length else None


def read_name(screen, row):
    roi = screen[row[0] + 4:row[1] - 4, NAME_X[0]:NAME_X[1]]
    hsv = cv2.cvtColor(roi, cv2.COLOR_BGR2HSV)
    first = ''
    for bright, colour in ((190, 90), (220, 70)):
        mask = ((hsv[..., 2] > bright) & (hsv[..., 1] < colour)).astype(np.uint8) * 255
        image = cv2.copyMakeBorder(255 - mask, 8, 8, 8, 8, cv2.BORDER_CONSTANT, value=255)
        text = ' '.join(planner._ocr(image, '--psm 7').split())
        name = _known_name(text)
        if name:
            return name
        first = first or text
    return first.title() if sum(c.isalpha() for c in first) >= 3 else ''


def read_list(screen):
    """[{'title': ..., 'left': seconds or None}, ...] of the running upgrades."""
    return [{'title': read_name(screen, row), 'left': read_time_left(screen, row)} for row in running_rows(screen)]


# ------------------------------------------------------------------ the file
def _path():
    return str(resolve_writable_path('profiles/builder_times.json'))      # account names: stays on this computer


def load():
    for _attempt in range(10):
        try:
            with open(_path(), encoding='utf-8') as f:
                data = json.load(f)
            return data if isinstance(data, dict) else {}
        except PermissionError:                      # Windows: it is being swapped in right now
            time.sleep(0.05)
        except (OSError, ValueError):
            break
    return {}


def _save(data):
    path = _path()
    os.makedirs(os.path.dirname(path), exist_ok=True)
    temp = f'{path}.{os.getpid()}.tmp'
    with open(temp, 'w', encoding='utf-8') as f:
        json.dump(data, f, ensure_ascii=False)
    for attempt in range(10):
        try:
            os.replace(temp, path)
            return
        except PermissionError:                      # Windows: /builders is reading it
            time.sleep(0.05)
    os.remove(temp)
    _log('Could not save the builder times')


# ------------------------------------------------------------------ the chore
def _account():
    from smart.economy import _account as playing
    return playing()[0] or ''                        # '' = no account list: just one village


def _right_account():
    """False after a failed account switch: the old village is still open, under the next account's name."""
    import main
    return not (main.active_profiles and main.switch_failed)


def due(cfg, changed=False):
    """changed: an upgrade was started just now, so the list is out of date."""
    from smart import remote
    return (remote.connected() and _right_account()
            and (changed or time.time() >= _state['next'].get(_account(), 0.0)))


def _builders_tab(screen):
    """The home village's Builders tab is the open one: its tab is brighter than the next."""
    first, second = (float(screen[866:893, x:x + 12].mean()) for x in (1180, 1284))
    return first - second >= 20


def _readable(items):
    return sum(i['left'] is not None for i in items), len(items)


def _look(vision, doubt_empty):
    """The running upgrades, or None when the Builders tab did not open. Looks twice when in doubt."""
    import upgrades
    best = None
    for _try in range(2):
        upgrades.tap(*upgrades.TABS['builders'])
        time.sleep(1.2)
        screen = vision.grab()
        if not _builders_tab(screen):
            continue
        items = read_list(screen)
        if best is None or _readable(items) >= _readable(best):
            best = items
        if all(i['left'] is not None for i in items) and (items or not doubt_empty):
            break
    return best


def _update(vision, account):
    import upgrades
    old = (load().get(account) or {}).get('items') or []
    free = vision.read_builders_free()
    if not upgrades.open_menu(vision):
        _log('Build menu did not open')
        time.sleep(1.0)                              # it may still be on its way
        upgrades.close_menu(vision)
        return
    items = _look(vision, free == 0 or any((i.get('finish_at') or 0) > time.time() for i in old))
    upgrades.close_menu(vision)
    if items is None:
        _log('The Builders tab did not open: keeping the last list')
        return
    if not items and free == 0:
        _log('All builders are busy, but no running upgrade was found: keeping the last list')
        return
    now = time.time()
    data = {name: info for name, info in load().items() if now - info.get('updated_at', 0) < KEEP_SECONDS}
    # The game cuts off ("1d 19H" is anything up to 20 hours): the middle is the best guess for the finish.
    data[account] = {'updated_at': int(now), 'free': free, 'items': [
        {'title': i['title'],
         'finish_at': None if i['left'] is None else int(now + i['left'] + (1800 if i['left'] >= 86400 else 30))}
        for i in items]}
    _save(data)
    _log(f'{len(items)} running upgrade(s) read' + (f', {free} builder(s) free' if free is not None else ''))


def run(vision, cfg):
    import adb
    import upgrades
    account = _account()
    _state['next'][account] = time.time() + INTERVAL_SECONDS
    try:
        _update(vision, account)
    except adb.DeviceLostError:                      # the emulator is gone: the bot's recovery takes over
        raise
    except Exception as e:                           # never in the way of the attacks (Stop is no Exception)
        _log(f'Reading the builder times failed: {e.__class__.__name__}: {e}')
        time.sleep(1.0)
        try:
            upgrades.close_menu(vision)
        except adb.DeviceLostError:
            raise
        except Exception as again:
            _log(f'Closing the Build menu failed: {again}')


# ------------------------------------------------------------------ the answer
def accounts():
    """Accounts to choose from: the ones being played first, then others with a list. '' = no account list."""
    from smart.economy import _account as playing
    playing_now, data = playing()[1], load()
    base = os.path.dirname(_path())
    names = [n for n in dict.fromkeys(playing_now + list(data))
             if n and os.path.isdir(os.path.join(base, n))]                  # not removed or renamed
    if '' in data and not playing_now:
        names.insert(0, '')
    return names or ['']


def _duration(seconds):
    seconds = int(seconds)
    d, h, m = seconds // 86400, seconds % 86400 // 3600, seconds % 3600 // 60
    return f'{d}d {h}h' if d else f'{h}h {m}m' if h else f'{m}m'


def text(account):
    title = f'Builders of {account}' if account else 'Builders'
    info = load().get(account)
    if not info:
        return (f'{title}: nothing read yet. While this remote is on, the bot looks every 30 minutes, '
                'when it is in that home village.')
    now = time.time()
    age = now - info.get('updated_at', now)
    lines = [f'{title}, read ' + ('just now' if age < 60 else f'{_duration(age)} ago')]
    free = info.get('free')
    lines.append(f'Free then: {"not readable" if free is None else free}')
    for item in sorted(info.get('items') or [], key=lambda i: i.get('finish_at') or float('inf')):
        name, finish = item.get('title') or '(name not read)', item.get('finish_at')
        if not finish:
            lines.append(f'- {name}: time not read')
        elif finish <= now:
            lines.append(f'- {name}: finished')
        else:
            when = time.strftime('%d.%m. %H:%M', time.localtime(finish))
            lines.append(f'- {name}: {_duration(finish - now)} left (about {when})')
    return '\n'.join(lines)
