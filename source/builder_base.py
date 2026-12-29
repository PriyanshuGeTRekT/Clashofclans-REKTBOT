# builder_base.py - Builder Base battles (new module; flow learned from MyBot PHMOD's AttackBB and
# re-captured live at 1600x900 for Builder Base 2.0).
#
#   home village -> boat -> Builder Base -> Battle -> "Find Now!" -> stage 1 (night map)
#   -> after stage 1 a second, smaller base loads with its own "Battle starts in" countdown
#      (stage 2: surviving troops plus fresh ones) -> end screen "Return Home"
#   -> optional "Star Bonus!" popup (Okay) -> boat back to the home village.
#
# Troop cards are not identified: every card slot is tapped in turn followed by a drop point.
# Empty slots and dead (grey) cards ignore the tap, so no per-troop templates are needed.
# The Battle Machine / Battle Copter card (left) is tapped again during the battle, which fires
# its ability whenever it is charged.
import json
import os
import random
import time

import cv2
import builder_status

from account_state import AccountState
from adb import swipe, tap
from ui2_zoom import zoom_out

BB_DEBUG = False
BB_BOAT_REGION = (1350, 120, 1600, 320)
BB_BATTLE_REGION = (0, 700, 220, 900)
BB_BATTLE_BUTTON = (104, 800)
BB_FIND_NOW_REGION = (1000, 520, 1380, 660)
BB_TIMER_REGION = (650, 10, 950, 55)
BB_END_REGION = (600, 700, 1000, 820)
BB_BONUS_REGION = (600, 130, 1000, 230)
BB_OKAY_REGION = (650, 640, 950, 760)
MACHINE_CARD = (160, 795)
CARD_XS = [304 + round(126.4 * i) for i in range(10)]
CARD_Y = 795
# Deploy edges validated live: stage 1 (large night map, default zoom) top-left edge outside the
# red line; stage 2 (smaller day map) right-hand edge.
STAGE_LINES = {
    1: ((360, 285), (590, 136)),
    2: ((1290, 530), (1465, 390)),
}
# FIX (GitHub issue 4, 8 Dec: "sometimes the camera zooms in very close when the battle starts and the
# bot doesn't zoom back out"): the lines above only fit the game's own starting zoom. Each stage now
# zooms fully out first and uses the same ground seen fully zoomed out (measured live 9 Dec: stage 1
# x0.742, stage 2 x0.912 against the starting view). The lines above stay for a failed zoom gesture.
STAGE_LINES_ZOOMED_OUT = {
    1: ((386, 327), (556, 216)),
    2: ((1238, 523), (1397, 395)),
}
# NEW (25 Dec, issue 31): four spots between the red line and the edge of the map, fully zoomed out
# (measured on recorded battles: left, top left, top right, right). The lower left is left out: "Boost
# Army" and "Boost Heroes" sit there before the first drop. A refused card goes on the line afterwards.
AROUND_SPOTS = {
    1: ((267, 460), (470, 262), (1013, 287), (1173, 463)),
    2: ((387, 487), (547, 313), (1053, 313), (1213, 487)),
}
# FIX (29 Dec, issue 59: a base close to the edge of the map leaves no room on one side, and every spot
# tried was in the red area): more ground on the other sides, for cards the game refused. The lower left
# of stage 1 stays out because of the "Boost" buttons.
SPARE_SPOTS = {
    1: ((1235, 462), (900, 200), (1120, 590), (700, 150), (960, 660), (200, 460)),
    2: ((1290, 480), (930, 235), (1150, 570), (310, 475), (1010, 640), (670, 235), (450, 570), (590, 640),
        (800, 170)),
}
# (scale, x, y) from the starting view to the zoomed out one, for a stage whose zoom gesture failed
ZOOM_STEP = {1: (0.742, 119, 115.5), 2: (0.912, 61.5, 39.6)}
ABILITY_TAP_SECONDS = 12        # FIX (18 Dec, issue 4): every 5 s gave "You need to wait before using the
                                # hero ability again!" in most battles
TROOP_ABILITY_TAP_SECONDS = 9
BATTLE_TIMEOUT_SECONDS = 420     # two 3-minute stages plus loading

STATE_FILE = os.path.join('logs', 'bb_state.json')   # keeps the visit interval across bot restarts


def _load_state():
    try:
        with open(STATE_FILE, encoding='utf-8') as f:
            saved = json.load(f)
        state = AccountState({'next_visit': float(saved.get('next_visit', 0.0))}, own=('next_visit',))
        for name, at in (saved.get('accounts') or {}).items():
            state.update({('next_visit', name): float(at)})
        return state
    except (OSError, ValueError, TypeError, AttributeError):
        return AccountState({'next_visit': 0.0}, own=('next_visit',))


def _save_state():
    try:
        os.makedirs(os.path.dirname(STATE_FILE), exist_ok=True)
        with open(STATE_FILE, 'w', encoding='utf-8') as f:
            json.dump({'next_visit': dict.get(_state, 'next_visit', 0.0),
                       'accounts': {k[1]: v for k, v in _state.items() if isinstance(k, tuple)}}, f)
    except OSError:
        pass


_state = _load_state()
_no_boat = {}                        # {account: visits in a row without a boat}
NO_BOAT_RECHECK_SECONDS = 6 * 3600


def _log(msg):
    print(f'[BB] {msg}')


def due(cfg):
    return bool(cfg.get('BB_ATTACKS_ENABLED', False)) and time.time() >= _state['next_visit']


def _on_bb(vision):
    return vision.match_template_region(BB_BATTLE_REGION, 'bb_battle_axes', 0.8) is not None


def _wait(cond, seconds, step=1.0):
    end = time.time() + seconds
    while time.time() < end:
        if cond():
            return True
        time.sleep(step)
    return cond()


def _line_points(line, n):
    (x1, y1), (x2, y2) = line
    pts = []
    for i in range(n):
        t = (i + 0.5) / n
        pts.append((int(x1 + (x2 - x1) * t) + random.randint(-4, 4),
                    int(y1 + (y2 - y1) * t) + random.randint(-3, 3)))
    return pts


def _retry_points():
    """Every place worth trying for a card that was refused, in the order to try them. Shared by all cards
    of the stage: a place that took a troop moves to the front, one that refused it to the end."""
    if not _battle.get('retry_points'):
        stage, zoomed = _battle.get('stage', 1), _battle.get('zoomed')
        spots = list(AROUND_SPOTS.get(stage, AROUND_SPOTS[1])) + list(SPARE_SPOTS.get(stage, SPARE_SPOTS[1]))
        if not zoomed:
            scale, dx, dy = ZOOM_STEP.get(stage, ZOOM_STEP[1])
            spots = [(round((x - dx) / scale), round((y - dy) / scale)) for x, y in spots]
            spots = [(x, y) for x, y in spots if 230 < x < 1540 and 120 < y < 690]
        _battle['retry_points'] = _line_points(_battle['line'], 3) + spots
    return _battle['retry_points']


def _deploy_stage(stage):
    zoomed = False
    try:
        zoomed = bool(zoom_out())
        time.sleep(0.6)
    except Exception as e:
        _log(f'zoom out before stage {stage} failed: {e.__class__.__name__}: {e}')
    lines = STAGE_LINES_ZOOMED_OUT if zoomed else STAGE_LINES
    line = lines.get(stage, lines[1])
    _battle['line'] = line
    _battle.update(stage=stage, zoomed=zoomed, leftover_attempts={}, retry_points=None)
    points = _line_points(line, len(CARD_XS) + 1)
    if zoomed and _battle.get('plan') == 'around':
        spots = AROUND_SPOTS.get(stage, AROUND_SPOTS[1])
        points = [(x + random.randint(-14, 14), y + random.randint(-10, 10))
                  for x, y in (spots[i % len(spots)] for i in range(len(CARD_XS) + 1))]
        _log(f'Deploying stage {stage} around the base')
    else:
        _log(f'Deploying stage {stage}')
    tap(*MACHINE_CARD)
    time.sleep(0.3)
    tap(*points[0])
    time.sleep(0.4)
    for x, point in zip(CARD_XS, points[1:]):
        tap(x, CARD_Y)
        time.sleep(0.25)
        tap(*point)
        time.sleep(0.3)
    _battle['ability_at'] = time.time() + _battle['ability'] if _battle.get('ability') else None


def _on_field(strip):
    green = ((strip[..., 0] >= 36) & (strip[..., 0] <= 48) & (strip[..., 1] > 140)
             & (strip[..., 1] < 200) & (strip[..., 2] > 165) & (strip[..., 2] < 215))
    return green.mean() > 0.8


def _ability_card(hsv, x):
    """A full-width green ribbon belongs to a deployed unit's ability.

    The icon can cover the old side-strip probe (notably the question-mark
    ability). Its ribbon also includes a dark green gradient, unlike the small
    swap badge on a waiting unit. Do not use that bottom badge as deployment proof.
    """
    ribbon = hsv[758:775, x - 43:x + 43]
    green = ((ribbon[..., 0] >= 35) & (ribbon[..., 0] <= 55)
             & (ribbon[..., 1] > 120) & (ribbon[..., 2] > 35))
    return green.size > 0 and green.mean() > .85


def deployed_cards(screen):
    """x positions of the troop cards whose troops are on the field: their background is green (blue
    before the drop, grey when they have fallen). Measured on recorded battles, 25 Dec."""
    found = []
    hsv = cv2.cvtColor(screen, cv2.COLOR_BGR2HSV)
    for x in CARD_XS:
        if _ability_card(hsv, x) or _on_field(hsv[770:815, x - 49:x - 42]):
            found.append(x)
    return found


def _use_troop_abilities(screen):
    """Tap deployed troop abilities periodically after the configured first delay.

    Some BB cards switch attack mode on each tap; they must remain in the cycle
    rather than being mistaken for troops still awaiting deployment.
    """
    if not _battle.get('ability_at') or time.time() < _battle['ability_at']:
        return
    waiting = set(unplayed_cards(screen))
    cards = [x for x in deployed_cards(screen) if x not in waiting]
    for x in cards:
        tap(x, CARD_Y)
        time.sleep(0.25)
    # Schedule from completion, so a slow capture or pause cannot cause a burst
    # of catch-up taps. The initial setting remains a delay; zero stays off.
    _battle['ability_at'] = time.time() + TROOP_ABILITY_TAP_SECONDS
    _log(f'Troop abilities used ({len(cards)} cards); next check in {TROOP_ABILITY_TAP_SECONDS} s')


# FIX (GitHub issue 4, 10 Dec: "Reinforcement Troops are sometimes not deployed in Phase 2"): a card
# that is still in the bar carries a green swap badge at its bottom right (0.26-0.28 of that spot is
# bright green on six recorded battle frames; played or dead cards 0.00-0.07). The battle loop now
# drops every such card, whenever it shows up, on the line of the current stage.
_battle = {'line': STAGE_LINES[1]}
UNPLAYED_BADGE = (8, 52, 842, 878)          # x offsets from the card centre, y range
UNPLAYED_SHARE = 0.18
LEFTOVER_CHECK_SECONDS = 6
FAST_RETRIES = 4                             # partial stacks, one fresh frame per retry
LEFTOVER_ROUNDS = FAST_RETRIES + 4           # keep slower retries for late reinforcements


def _waiting_card(hsv, x):
    """A blue card can still hold troops after its swap badge disappears (issue 43)."""
    # Same clear strip as deployed_cards. Require a distinct edge so a blue background
    # in an empty slot doesn't look like a card. The first slot can also hold troops.
    strip = hsv[770:815, x - 60:x - 42]
    blue = ((strip[..., 0] >= 100) & (strip[..., 0] <= 120)
            & (strip[..., 1] > 130) & (strip[..., 2] > 200))
    if blue[:, 11:].mean() > 0.8 and blue[:, :5].mean() < 0.3:
        return True
    # Partial camps (e.g. Baby Dragon) have artwork covering the side strip.
    # Their blue count header remains clear; require a dark outside edge too.
    header = hsv[742:763, x - 43:x - 7]
    edge = hsv[742:763, x - 60:x - 55]
    header_blue = ((header[..., 0] >= 100) & (header[..., 0] <= 120)
                   & (header[..., 1] > 130) & (header[..., 2] > 200))
    return header_blue.mean() > .80 and (edge[..., 2] < 100).mean() > .65


def unplayed_cards(screen):
    """Card centres that still have units available, including partially used camps."""
    hsv = cv2.cvtColor(screen, cv2.COLOR_BGR2HSV)
    dx1, dx2, y1, y2 = UNPLAYED_BADGE
    out = []
    # FIX (18 Dec, issue 4 video: hero never placed in stage 2): the hero card carries the same badge
    # while it waits in the bar, but only the troop slots were checked.
    for x in (MACHINE_CARD[0],) + tuple(CARD_XS):
        # The green background of a deployed card can overlap the badge colour.
        # Tapping it would trigger its ability before the configured delay.
        if _ability_card(hsv, x) or _on_field(hsv[770:815, x - 49:x - 42]):
            continue
        b = hsv[y1:y2, x + dx1:x + dx2]
        share = ((b[..., 0] >= 35) & (b[..., 0] <= 85) & (b[..., 1] > 120) & (b[..., 2] > 150)).mean()
        if share >= UNPLAYED_SHARE or _waiting_card(hsv, x):
            out.append(x)
    return out


def remaining_count(vision, screen, x):
    """Read the white stack label in a BB card, never the level or ability badge.

    BB has different count geometry from the home-village bar. Unknown is None,
    not zero: a failed digit read must not be treated as a successful deployment.
    """
    if screen is None or screen.shape[:2] != (900, 1600):
        return None
    matcher = getattr(vision, 'match_digit_battle', None)
    if not callable(matcher):
        return None
    hsv = cv2.cvtColor(screen[733:770, x + 2:x + 50], cv2.COLOR_BGR2HSV)
    mask = cv2.inRange(hsv, (0, 0, 200), (180, 65, 255))
    contours, _ = cv2.findContours(mask, cv2.RETR_EXTERNAL, cv2.CHAIN_APPROX_SIMPLE)
    boxes = sorted((cv2.boundingRect(c) for c in contours), key=lambda b: b[0])
    # The multiplication sign is shorter than the numeral. Full-height vertical
    # components are the selected card's outline, not a digit '1'.
    boxes = [b for b in boxes if 16 <= b[3] <= 31 and 3 <= b[2] <= 25]
    if boxes:
        tallest = max(b[3] for b in boxes)
        boxes = [b for b in boxes if b[3] >= tallest * .92]
    if not boxes or len(boxes) > 2:
        return None
    digits = ''
    for left, top, width, height in boxes:
        glyph = mask[top:top + height, left:left + width]
        glyph = cv2.copyMakeBorder(glyph, 4, 4, 4, 4, cv2.BORDER_CONSTANT, value=0)
        digit = matcher(glyph)
        if not isinstance(digit, str) or len(digit) != 1 or digit not in '0123456789':
            return None
        digits += digit
    count = int(digits)
    return count if 1 <= count <= 20 else None


def _live_raid_frame(vision, screen):
    return bool(vision.match_template(screen, 'bb_surrender_btn', 0.8, region=SURRENDER_REGION)
                or vision.match_template(screen, 'bb_end_battle_btn', 0.8, region=SURRENDER_REGION))


def _drop_unplayed(cards, vision=None, screen=None, pause_if_needed=None):
    # A lone leftover used to be sent to the same midpoint on every retry.
    # Rotate through separated locations; a refused drop needs a different entry.
    points = _retry_points()
    attempts = _battle.setdefault('leftover_attempts', {})
    _log(f'{len(cards)} card(s) still in the bar, dropping them')
    restarts = getattr(vision, '_game_restarts', 0) if vision is not None else 0
    for x in cards:
        failures = 0
        # A small bounded loop drains stacks promptly but never taps an assumed
        # OCR quantity blindly. Every drop is followed by a fresh bar read.
        for _ in range(12 if vision is not None else 1):
            if callable(pause_if_needed):
                pause_if_needed()
            if vision is not None:
                screen = vision.grab()
                if (restarted_since(vision, restarts) or not _live_raid_frame(vision, screen)):
                    return
                if x not in unplayed_cards(screen):
                    break
            before = remaining_count(vision, screen, x) if vision is not None else None
            attempt = attempts.get(x, 0)
            point = points[0]
            points.append(points.pop(0))         # to the end, unless it turns out to work
            attempts[x] = attempt + 1
            _log(f'Retrying card x={x} at {point} (attempt {attempt + 1}, remaining={before})')
            tap(x, CARD_Y)
            time.sleep(0.25)
            tap(*point)
            time.sleep(0.5)
            if vision is None:
                break
            screen = vision.grab()
            if (restarted_since(vision, restarts) or not _live_raid_frame(vision, screen)):
                return
            if x not in unplayed_cards(screen):
                _log(f'Card x={x}: waiting card no longer visible; rechecking on the next pass')
                points.insert(0, points.pop(points.index(point)))
                break
            after = remaining_count(vision, screen, x)
            if before is None or after is None:
                # Most cards are a single camp without a count: still waiting means it was refused here
                _log(f'Card x={x}: still waiting; changing drop point')
                failures += 1
                if failures >= 4:
                    break
                continue
            if after < before:
                _log(f'Card x={x}: remaining {before}->{after}')
                points.insert(0, points.pop(points.index(point)))
            else:
                _log(f'Card x={x}: count did not decrease ({before}->{after}); changing drop point')
                # Four failed locations per pass; the outer retry budget still
                # bounds attempts when every location refuses deployment.
                failures += 1
                if failures >= 4:
                    break


BOAT_SCALES = (1.0, 0.9, 0.8, 0.7, 0.6, 0.5, 0.4, 1.1, 1.2)
# Fully zoomed out, the home village boat sits below the bottom-left corner of the view: drag the
# map up and to the right to bring that shore into view.
HOME_BOAT_PANS = ((400, 450, 800, 150), (400, 450, 800, 150))
# On the Builder Base the boat sits top-right, partly under the resource bars: drag the map down-left.
BB_BOAT_PANS = ((1000, 350, 750, 600), (600, 600, 1100, 250))
# The Builder Base boat sits on the shore above-right of the base. After battles / upgrades the
# camera can be anywhere, so it is put in a known place first.
# FIX (11 Dec, seen live): the old drag started at (1400, 150), on the gem counter, so the game
# ignored it; after an upgrade on O.T.T.O's island the boat was never found. Now: drag to the map's
# bottom-right limit (repeats to 0.5 of 255), then one drag down: the main island is centred, the
# boat top right (~1350, 260) and the Elixir Cart top centre (~1007, 157). Checked twice live.
BB_CORNER_PANS = ((1100, 650, 400, 200),) * 4 + ((800, 250, 800, 500),)
SAFE_TAP = (1544, 578)
# Home village HUD (x1, y1, x2, y2): the Gold Pass / Battle buttons scored 0.82 against the boat badge.
HOME_UI_ZONES = ((0, 0, 400, 320), (1230, 0, 1600, 330), (0, 380, 160, 660), (0, 700, 340, 900),
                 (340, 780, 820, 900), (1270, 380, 1600, 900))


def _match_multiscale(vision, screen, key, threshold):
    tpl = vision.templates.get(key)
    if not tpl:
        return None, 0.0
    img = tpl['img']
    if img.ndim == 3:
        img = cv2.cvtColor(img, cv2.COLOR_BGR2GRAY)
    gray = cv2.cvtColor(screen, cv2.COLOR_BGR2GRAY)
    best, best_score = None, threshold
    for s in BOAT_SCALES:
        t = img if s == 1.0 else cv2.resize(img, None, fx=s, fy=s, interpolation=cv2.INTER_AREA)
        _mn, score, _ml, loc = cv2.minMaxLoc(cv2.matchTemplate(gray, t, cv2.TM_CCOEFF_NORMED))
        if score > best_score:
            best, best_score = (loc[0] + t.shape[1] // 2, loc[1] + t.shape[0] // 2), score
    return best, best_score


def _find_boat(vision, keys, pans=(), ui_zones=(), pre_pans=()):
    """The camera zoom differs between the home village (the bot zooms out), the Builder Base on
    arrival and after a battle (zoomed in and panned), so zoom out and search the whole screen at
    several scales. `pans` are map drags tried in turn when the boat is outside the view."""
    zoom_out()
    time.sleep(0.5)
    for pan in pre_pans:
        swipe(*pan, duration=350)
        time.sleep(0.6)
    for pan in (None,) + tuple(pans):
        if pan:
            swipe(*pan, duration=500)
            time.sleep(1.0)
        screen = vision.grab()
        search = screen.copy()
        for x1, y1, x2, y2 in ui_zones:
            search[y1:y2, x1:x2] = 0
        for key in keys:
            pos, score = _match_multiscale(vision, search, key, 0.72)
            if pos:
                if BB_DEBUG:
                    _log(f'{key} found at {pos} ({score:.2f})')
                return pos
    os.makedirs('logs', exist_ok=True)
    path = os.path.join('logs', f"bb_no_boat_{time.strftime('%Y-%m-%d_%H-%M-%S')}.png")
    cv2.imwrite(path, screen)
    _log(f'Boat not found, screen saved to {path}')
    return None


def on_builder_base(vision):
    return _on_bb(vision)


def _at_home_village(vision):
    # is_home_village() also matches the Builder Base (shared Shop/chat markers).
    return not _on_bb(vision) and vision.is_home_village()


def go_to_builder_base(vision):
    if _on_bb(vision):
        return True
    boat = _find_boat(vision, ('bb_boat_home',), HOME_BOAT_PANS, HOME_UI_ZONES)
    if not boat:
        _log('Boat not found on the home village')
        return False
    tap(*boat)
    return _wait(lambda: _on_bb(vision), 15)


def _close_dialogs(vision, attempts=3):
    """Close Builder Base windows (Start Attack, shop, ...) that hide the boat."""
    for _ in range(attempts):
        close = vision.match_template(vision.grab(), 'bb_dialog_close', 0.85)
        if not close:
            return
        tap(*close)
        time.sleep(1.0)


def _back_on_bb(vision):
    """On the Builder Base after a battle. FIX (9 Dec, seen live): the Star Bonus window can open more
    than 4 s after "Return Home", over the village, and nothing closed it: the bot then looked for the
    boat behind it and gave up. It is closed here, each time the bot looks."""
    _dismiss_bonus(vision)
    return _on_bb(vision)


def go_home(vision):
    _dismiss_bonus(vision)
    if not _on_bb(vision):
        return vision.is_home_village()
    _close_dialogs(vision)
    tap(*SAFE_TAP)                   # deselect a building (its info bar can cover the boat area)
    time.sleep(0.5)
    boat = _find_boat(vision, ('bb_home', 'bb_boat_bb'), BB_BOAT_PANS, pre_pans=BB_CORNER_PANS)
    if not boat:
        _log('Boat not found on the Builder Base')
        return False
    tap(*boat)
    return _wait(lambda: _at_home_village(vision), 15)


def _dismiss_bonus(vision):
    screen = vision.grab()
    if vision.match_template(screen, 'bb_star_bonus_title', 0.8, region=BB_BONUS_REGION):
        okay = vision.match_template(screen, 'bb_okay', 0.8, region=BB_OKAY_REGION)
        _log('Star Bonus collected')
        tap(*(okay or (800, 700)))
        time.sleep(2)


FROZEN_SECONDS = 45


class _FreezeCheck:
    """True once the screen has not changed at all for FROZEN_SECONDS (the game hung: seen on MEmu
    right after a restart, the countdown stopped and the screen dimmed)."""
    def __init__(self):
        self.prev, self.since = None, time.time()

    def update(self, screen):
        small = cv2.resize(cv2.cvtColor(screen, cv2.COLOR_BGR2GRAY), (160, 90))
        if self.prev is None or float((cv2.absdiff(small, self.prev) > 12).mean()) > 0.002:
            self.prev, self.since = small, time.time()
            return False
        return time.time() - self.since >= FROZEN_SECONDS


SURRENDER_REGION = (0, 520, 620, 800)       # Surrender / End Battle, bottom left of the battle
OKAY_REGION = (450, 450, 1150, 800)         # the confirm window's Okay button
# FIX (18 Dec, GitHub issue 4 video): when every troop was dead but the game still counted a unit as
# available, the battle waited for its timer (177 s, ended at 156 %). The "Overall Damage" box then
# stays still (measured < 2 of 255 a frame; an update jumps far past 5), so after STUCK_SECONDS without
# a change the hero is dropped once more, and if nothing changes after that the battle is ended.
DAMAGE_BOX = (1320, 600, 1590, 700)
STUCK_SECONDS = 45
STUCK_AFTER_HERO_SECONDS = 20


RESTARTED = 'restarted'      # attack_once: the game was restarted under it (the restart already reloaded it)


def battle_running(vision):
    """True while a Builder Base battle is on screen (its Surrender / End Battle button)."""
    screen = vision.grab()
    return bool(vision.match_template(screen, 'bb_surrender_btn', 0.8, region=SURRENDER_REGION)
                or vision.match_template(screen, 'bb_end_battle_btn', 0.8, region=SURRENDER_REGION))


def restarted_since(vision, count):
    """FIX (21 Dec, GitHub issue 4): after a hard popup the game is restarted in the background while a
    battle loop kept running on whatever screen came up (5.5 minutes, then it dropped 'leftover' cards on
    the village). True when the game was restarted since `count` was taken; waits for the restart first."""
    def pending():          # a hard popup was dismissed (restart due in up to 15 s) or the restart runs
        return (getattr(vision, '_error_popup_restarting', False)
                or getattr(vision, '_error_popup_action_hard', False))
    if not pending() and getattr(vision, '_game_restarts', 0) == count:
        return False
    deadline = time.time() + 180
    while pending() and time.time() < deadline:
        time.sleep(1.0)
    return getattr(vision, '_game_restarts', 0) != count      # 'recovered by itself': carry on


def _surrender(vision):
    """Tap Surrender / End Battle and confirm. True when the button was there."""
    button = None
    for _ in range(10):
        screen = vision.grab()
        button = (vision.match_template(screen, 'bb_surrender_btn', 0.8, region=SURRENDER_REGION)
                  or vision.match_template(screen, 'bb_end_battle_btn', 0.8, region=SURRENDER_REGION))
        if button:
            break
        time.sleep(0.5)
    if not button:
        return False
    tap(*button)
    for _ in range(10):
        time.sleep(0.5)
        screen = vision.grab()
        okay = (vision.match_template(screen, 'okay_button', 0.8, region=OKAY_REGION)
                or vision.match_template(screen, 'bb_okay', 0.8, region=OKAY_REGION))
        if okay:
            tap(*okay)
            break
    return True


def _damage_box(screen):
    x1, y1, x2, y2 = DAMAGE_BOX
    return cv2.cvtColor(screen[y1:y2, x1:x2], cv2.COLOR_BGR2GRAY)


def _quick_surrender(vision):
    """GitHub issue 4 request (15 Dec): drop one troop, surrender at once, take the end screen.
    True when the end screen was reached; None when the Surrender button never showed (the caller
    then plays the battle normally)."""
    # FIX (19 Dec, GitHub issue 4: "doesn't zoom out before it places the troop ... taps on a building"):
    # zoom out like a normal stage and try spots along the deploy line until the card is used.
    zoomed = False
    try:
        zoomed = bool(zoom_out())
        time.sleep(0.6)
    except Exception as e:
        _log(f'zoom out before the quick battle failed: {e.__class__.__name__}: {e}')
    line = (STAGE_LINES_ZOOMED_OUT if zoomed else STAGE_LINES)[1]
    _battle['line'] = line
    placed = False
    for point in _line_points(line, 5) + (list(AROUND_SPOTS[1]) if zoomed else []):
        tap(CARD_XS[0], CARD_Y)
        time.sleep(0.3)
        tap(*point)
        time.sleep(0.8)
        if CARD_XS[0] not in unplayed_cards(vision.grab()):
            placed = True
            break
    _log('Quick battle: one troop dropped, surrendering' if placed else
         'Quick battle: the troop could not be placed, surrendering anyway')
    time.sleep(0.5)
    if not _surrender(vision):
        _log('Surrender button not found, playing the battle instead')
        return None
    end_btn = None
    for _ in range(30):
        time.sleep(1.0)
        end_btn = vision.match_template(vision.grab(), 'bb_return_home', 0.8, region=BB_END_REGION)
        if end_btn:
            break
    if not end_btn:
        _log('End screen not found after surrendering')
        return False
    _log('Battle surrendered')
    tap(*end_btn)
    time.sleep(4)
    _dismiss_bonus(vision)
    return True


def attack_once(vision, pause_if_needed=None, quick=False, cfg=None, stats=None):
    """One Builder Base battle (both stages). Returns True when it reached the end screen.
    quick=True (BB_QUICK_SURRENDER): one troop, then surrender. Returns RESTARTED when the game was
    restarted under the battle (GitHub issue 4)."""
    builder_status.update(stats, status='Finding battle')
    restarts = getattr(vision, '_game_restarts', 0)
    tap(*BB_BATTLE_BUTTON)
    find_now = None
    for _ in range(10):
        time.sleep(0.5)
        find_now = vision.match_template_region(BB_FIND_NOW_REGION, 'bb_find_now', 0.8)
        if find_now:
            break
    if not find_now:
        _log('"Find Now!" not found')
        return False
    tap(*find_now)
    if not _wait(lambda: vision.match_template_region(BB_TIMER_REGION, 'bb_battle_starts_label', 0.75), 60):
        _log('Battle did not load within 60 s')
        return False
    time.sleep(1.0)
    if quick:
        _battle['line'] = STAGE_LINES[1]
        done = _quick_surrender(vision)
        if done is not None:
            return done
    if restarted_since(vision, restarts):
        _log('The game was restarted before the battle started: recovering')
        return RESTARTED
    _battle.update(plan=(cfg or {}).get('BB_DEPLOY', 'line'), ability_at=None,
                   ability=int((cfg or {}).get('BB_TROOP_ABILITY_SECONDS', 0) or 0))
    builder_status.update(stats, status='Stage 1')
    _deploy_stage(1)
    stage = 1
    seen_live_after_stage1 = False
    start = time.time()
    next_ability = time.time() + ABILITY_TAP_SECONDS
    next_leftover = time.time() + 1
    leftover_rounds = 0
    leftover_saved = False
    frozen = _FreezeCheck()
    damage_prev, damage_at, hero_retry_at, ended = None, time.time(), 0.0, False
    while time.time() - start < BATTLE_TIMEOUT_SECONDS:
        if callable(pause_if_needed):
            pause_if_needed()
        if restarted_since(vision, restarts):
            _log('The game was restarted during the battle: this battle is over, carrying on from the village')
            return RESTARTED
        screen = vision.grab()
        box = _damage_box(screen)
        if damage_prev is None or float(cv2.absdiff(box, damage_prev).mean()) > 5:
            damage_at = time.time()
        damage_prev = box
        if frozen.update(screen):
            _log(f'Game frozen for {FROZEN_SECONDS} s (no screen change), restarting it')
            return False
        end_btn = vision.match_template(screen, 'bb_return_home', 0.8, region=BB_END_REGION)
        if end_btn:
            _log(f'Battle finished after {int(time.time() - start)} s')
            tap(*end_btn)
            time.sleep(4)
            _dismiss_bonus(vision)
            return True
        countdown = vision.match_template(screen, 'bb_battle_starts_label', 0.75, region=BB_TIMER_REGION)
        if stage == 1 and not countdown:
            seen_live_after_stage1 = True
        # Check the bar once per frame. Once retries are exhausted a stuck card
        # must not disable the no-progress timeout for the rest of the battle.
        remaining = unplayed_cards(screen) if not ended else []
        waiting = remaining if leftover_rounds < LEFTOVER_ROUNDS else []
        if remaining and leftover_rounds >= LEFTOVER_ROUNDS and not leftover_saved:
            leftover_saved = True
            try:
                os.makedirs('logs', exist_ok=True)
                path = os.path.join('logs', time.strftime('bb_unplayed_%Y-%m-%d_%H-%M-%S.png'))
                if cv2.imwrite(path, screen):
                    _log(f'{len(remaining)} card(s) remain after all retry points; saved {path}')
            except (OSError, cv2.error) as exc:
                _log(f'Could not save leftover cards: {exc}')
        if countdown:
            damage_at, hero_retry_at = time.time(), 0.0
        elif not ended and not waiting:
            still = time.time() - damage_at
            if not hero_retry_at and still >= STUCK_SECONDS:
                _log(f'Nothing has changed for {int(still)} s: dropping the hero again')
                tap(*MACHINE_CARD)
                time.sleep(0.3)
                tap(*_retry_points()[0])                  # where a troop went in, if one did
                hero_retry_at = damage_at = time.time()
            elif hero_retry_at and still >= STUCK_AFTER_HERO_SECONDS:
                _log('Still nothing changing: ending the battle instead of waiting for the timer')
                ended = _surrender(vision)
                if not ended:
                    hero_retry_at = 0.0
                damage_at = time.time()
        if stage == 1 and countdown and seen_live_after_stage1:
            time.sleep(1.0)
            stage = 2
            builder_status.update(stats, status='Stage 2')
            _deploy_stage(2)
            next_ability = time.time() + ABILITY_TAP_SECONDS
            next_leftover = time.time() + 1
            leftover_rounds = 0
            leftover_saved = False
            continue
        if waiting and time.time() >= next_leftover:
            _drop_unplayed(waiting, vision, screen, pause_if_needed)
            leftover_rounds += 1
            next_leftover = time.time() + (1 if leftover_rounds < FAST_RETRIES else LEFTOVER_CHECK_SECONDS)
            # Deployment captures may outlive this frame or cross a stage boundary.
            continue
        if not countdown and not ended:
            _use_troop_abilities(screen)
        if not ended and time.time() >= next_ability and MACHINE_CARD[0] not in waiting:
            tap(*MACHINE_CARD)
            next_ability = time.time() + ABILITY_TAP_SECONDS
        time.sleep(1.0)
    _log('Battle did not finish in time')
    return False


def _free_button(lines):
    """Only an explicit free action under the selected Clock Tower, never a generic Boost."""
    labels = []
    for line in lines:
        text = ' '.join(row['text'].strip().casefold() for row in line)
        if min(float(row['conf']) for row in line) < 65:
            continue
        left = min(int(row['left']) for row in line)
        right = max(int(row['left']) + int(row['width']) for row in line)
        top = min(int(row['top']) for row in line)
        bottom = max(int(row['top']) + int(row['height']) for row in line)
        labels.append((text, (left + right) // 2, (top + bottom) // 2))
    if not any((s == 'clock tower' or s.startswith('clock tower (level ')) and 560 <= x <= 1040
               and y < 195 for s, x, y in labels):
        return None
    free = [(x, y + 540) for s, x, y in labels
            if s in ('free boost', 'boost for free') and 300 < x < 1300 and 195 <= y <= 335]
    return free[0] if len(free) == 1 else None


def _boost_clock(vision):
    from pathlib import Path
    from upgrade_ocr import locate_tesseract, word_lines
    from utils.runtime_paths import app_root
    if not _on_bb(vision):
        return
    icon = vision.match_template_region((180, 100, 1400, 720), 'bb_clock_tower_ready', 0.93)
    if not icon:
        return
    exe = locate_tesseract(app_root()) or locate_tesseract(Path(__file__).resolve().parents[1] / 'runtime')
    if not exe:
        _log('Free Clock Tower boost skipped: OCR unavailable')
        return
    tap(*icon)
    time.sleep(1)
    try:
        panel = vision.grab()[540:900].copy()
        button = _free_button(word_lines(panel, exe))
        if button:
            # Do not act on stale OCR if another dialog appeared during recognition.
            x, y = button
            old = panel[y-560:y-520, x-60:x+60]
            new = vision.grab()[y-20:y+20, x-60:x+60]
            if old.shape == new.shape and cv2.absdiff(old, new).mean() < 5:
                tap(*button)
                _log('Tapped Free Boost on the Clock Tower')
                time.sleep(1)
                return
        _log('Free Clock Tower boost skipped: no verified free button')
    except Exception as exc:
        _log(f'Clock Tower check skipped: {exc}')
    finally:
        # Never confirm a second offer, even if the free button was recognized.
        _close_dialogs(vision)


def _cart_due(completed, cfg):
    every = int(cfg.get('BB_CART_EVERY') or 0)
    return every > 0 and completed % every == 0 and bool(cfg.get('COLLECT_RESOURCES'))


def _bb_chores(vision, cfg, pause_if_needed=None):
    """Collect and upgrade while on the Builder Base (Pro: BB collectors, master builder, Star Lab)."""
    import collect
    import upgrades
    if cfg.get('BB_FREE_CLOCK_BOOST'):
        _boost_clock(vision)
    if cfg.get('COLLECT_RESOURCES', False):
        collect.run_bb(vision)
    if upgrades.due(cfg, 'bb_builders') or upgrades.due(cfg, 'bb_lab') or upgrades.due(cfg, 'bb_walls'):
        upgrades.run_bb(vision, cfg, pause_if_needed=pause_if_needed)
        zoom_out()


def _bb_collect_after(vision, cfg, stats=None):
    """Collect the Builder Base gold mines / elixir collectors again after the battles."""
    if not cfg.get('COLLECT_RESOURCES', False):
        return
    import collect
    _close_dialogs(vision)
    zoom_out()
    time.sleep(0.5)
    collect.run_bb(vision)
    _collect_cart(vision, stats)


def _collect_cart(vision, stats=None):
    import collect
    # FIX (GitHub issue 4): the Elixir Cart does exist (top edge of the map, filled by a Defense
    # Reward per attack); it was never collected.
    try:
        builder_status.update(stats, status='Collecting Elixir Cart')
        if collect.collect_bb_cart(vision):
            builder_status.update(stats, cart_at=time.time())
    except Exception as e:
        _log(f'Elixir Cart check failed: {e.__class__.__name__}: {e}')


def run_only(adb, vision, cfg, stats=None, pause_if_needed=None):
    """Builder Base only mode (BB_ONLY): stay on the Builder Base and battle back to back.

    Runs BB_ATTACKS_PER_VISIT battles, then returns so the caller can run the scheduler / end
    conditions. Returns 'done' or 'RECOVERY'."""
    if stats is not None:
        import walls
        walls.SHARED_STATS = stats
    if not go_to_builder_base(vision):
        return 'skipped' if not _on_bb(vision) else 'RECOVERY'
    _close_dialogs(vision)
    _dismiss_bonus(vision)
    builder_status.sample(vision, stats)
    _bb_chores(vision, cfg, pause_if_needed)
    attacks = int(cfg.get('BB_ATTACKS_PER_VISIT', 3) or 3)
    for i in range(attacks):
        _log(f'Builder Base only: battle {i + 1}/{attacks}')
        result = attack_once(vision, pause_if_needed, quick=bool(cfg.get('BB_QUICK_SURRENDER', False)), cfg=cfg, stats=stats)
        if result == RESTARTED:
            return RESTARTED           # the restart reloaded the game: start over, no second relaunch
        if not result:
            return 'RECOVERY'
        builder_status.completed(stats)
        _notify_battle(cfg, i + 1, attacks)
        if stats is not None:
            stats.total_attacks += 1      # end conditions count these battles
        if not _wait(lambda: _back_on_bb(vision), 20):
            return 'RECOVERY'
        builder_status.update(stats, status='Between battles')
        builder_status.sample(vision, stats)
        if i + 1 < attacks and _cart_due(i + 1, cfg):
            _collect_cart(vision, stats)
    _bb_collect_after(vision, cfg, stats)
    builder_status.sample(vision, stats)
    builder_status.update(stats, status='Between battles')
    return 'done'


def _notify_battle(cfg, number, total):
    try:
        from smart import remote
        remote.notify_bb_battle(cfg, number, total)
    except Exception as e:                       # a message never stops the bot
        _log(f'battle message not sent: {e.__class__.__name__}: {e}')


def run(adb, vision, cfg, pause_if_needed=None, *, rotation=None, stats=None):
    """Visit the Builder Base. In rotation mode, time and capacity replace the battle count."""
    _state['next_visit'] = time.time() + 60 * int(cfg.get('BB_INTERVAL_MINUTES', 60) or 60)
    _save_state()
    if not go_to_builder_base(vision):
        # Still on the home village: skip this visit instead of restarting CoC.
        if _on_bb(vision):
            return 'RECOVERY'
        from smart.economy import _account
        name = _account()[0]
        _no_boat[name] = _no_boat.get(name, 0) + 1
        if _no_boat[name] >= 2:             # FIX (25 Dec, issue 39): a young village has no Builder Base yet
            _state['next_visit'] = max(_state['next_visit'], time.time() + NO_BOAT_RECHECK_SECONDS)
            _save_state()
            _log(f'The boat was not found {_no_boat[name]} times, next try in {NO_BOAT_RECHECK_SECONDS // 3600} h. '
                 'The Builder Base opens at Town Hall 4')
        return 'skipped'
    from smart.economy import _account
    _no_boat.pop(_account()[0], None)
    if rotation:
        rotation.start_builder()
    _dismiss_bonus(vision)
    builder_status.sample(vision, stats)
    _bb_chores(vision, cfg, pause_if_needed)
    attacks = int(cfg.get('BB_ATTACKS_PER_VISIT', 3) or 3)
    i = 0
    outcome = 'done'
    while rotation or i < attacks:
        if rotation:
            import scheduler
            if callable(pause_if_needed):
                pause_if_needed()
            gate = scheduler.gate(stats, cfg, pause_if_needed)
            if gate:
                return gate
            if rotation.builder_due():
                break
            if rotation.builder_full(vision):
                outcome = 'full'
                break
        i += 1
        _log(f'Builder Base battle {i}' if rotation else f'Builder Base battle {i}/{attacks}')
        result = attack_once(vision, pause_if_needed, quick=bool(cfg.get('BB_QUICK_SURRENDER', False)), cfg=cfg, stats=stats)
        if result == RESTARTED:
            return RESTARTED           # the restart reloaded the game: start over, no second relaunch
        if not result:
            return 'RECOVERY'
        builder_status.completed(stats)
        _notify_battle(cfg, i, None if rotation else attacks)
        if rotation and stats is not None:
            stats.total_attacks += 1
        if not _wait(lambda: _back_on_bb(vision), 20):
            return 'RECOVERY'
        builder_status.update(stats, status='Between battles')
        builder_status.sample(vision, stats)
        if (rotation or i < attacks) and _cart_due(i, cfg):
            _collect_cart(vision, stats)
    _bb_collect_after(vision, cfg, stats)
    builder_status.sample(vision, stats)
    builder_status.update(stats, status='Visit finished')
    return outcome if go_home(vision) else 'RECOVERY'
