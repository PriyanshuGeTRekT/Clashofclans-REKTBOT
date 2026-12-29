# capital.py - Clan Capital raids (new module, Pro feature; MyBot PHMOD has no raid attacks).
#
# Flow captured live at 1600x900:
#   home village (zoomed out, panned to the bottom-left shore) -> airship -> "Clan Capital" map
#   -> "Raid Map" (bottom right; the red badge shows the raid attacks left)
#   -> "Attacking Raid" map: districts with "NN% stars" labels -> tap a district
#   -> panel "Scout / Attack / Details" (Attack is grey when no attacks are left)
#   -> Attack -> raid battle (troop bar like a normal battle) -> deploy all -> end screen "Map"
#   -> back on the raid map -> "Map" (bottom left) -> capital -> "Return Home".
# Districts are tapped in a fixed order (cheapest first); a district at 100% is skipped by the game
# (no Attack button). Deployment taps every card and drops along the bottom edge of the district.
import os
import time

import cv2

from account_state import AccountState
from adb import swipe, tap

# FIX (11 Dec): one up-right drag only covered one scenery. These are tried in turn until the airship
# shows (classic scenery: found after an upward drag, live 11 Dec; dark scenery: no drag needed).
AIRSHIP_PANS = ((400, 600, 1100, 300), (800, 650, 800, 250), (800, 650, 800, 250), (1100, 450, 400, 450),
                (1100, 450, 400, 450), (800, 250, 800, 650), (800, 250, 800, 650))
TITLE_REGION = (640, 25, 960, 100)
RAID_MAP_BUTTON = (1495, 815)
RETURN_HOME_BUTTON = (105, 800)
MAP_BUTTON = (105, 800)
ATTACK_REGION = (840, 740, 1050, 860)
# District label positions on the raid map (centre of the district building), cheap ones first.
DISTRICTS = [(905, 840), (580, 830), (1130, 790), (770, 650), (975, 565), (410, 870), (760, 380)]
CARD_XS = [178 + round(126.4 * i) for i in range(11)]      # 20 Nov: the first card is at x=186
CARD_Y = 815
CARD_LIVE_BRIGHTNESS = 110
DEPLOY_ROUNDS = 4
MAX_AIMED = 6                # spells of one card put on buildings before it is played like a troop
CARD_CHANGED_PX = 60         # a count that went down changes more than this, a refused tap nothing
DEPLOY_STEP = (200, 90)
# Spots from the middle of the map outwards; clear of End Battle (bottom left), the card bar and the
# 1x button. Checked live: 15 of these put all 10 squads down in a half-destroyed district.
DEPLOY_SPOTS = sorted(((x, y) for x in range(430, 1231, DEPLOY_STEP[0]) for y in range(240, 601, DEPLOY_STEP[1])),
                      key=lambda p: (p[0] - 830) ** 2 + ((p[1] - 420) * 1.6) ** 2)
BATTLE_TIMEOUT_SECONDS = 240
RECHECK_SECONDS = 4 * 3600
RETRY_SECONDS = 10 * 60              # the trip to the capital failed: try again soon...
MAX_FAILED_TRIPS = 3                 # ...but after this many in a row wait RECHECK_SECONDS
AIRSHIP_THRESHOLD = 0.7
AIRSHIP_KEYS = ('capital_airship', 'capital_airship_dark')
# home village buttons (x1, y1, x2, y2): the same zones as builder_base.HOME_UI_ZONES
HUD_ZONES = ((0, 0, 400, 320), (1230, 0, 1600, 330), (0, 380, 160, 660), (0, 700, 340, 900),
             (340, 780, 820, 900), (1270, 380, 1600, 900))
AIRSHIP_SCALES = (1.0, 1.05, 1.1, 0.95, 0.9, 1.15, 1.2, 0.85, 0.8, 0.7, 0.6, 0.5)

_state = AccountState({'next_run': 0.0, 'failed_trips': 0, 'next_contribute': {}, 'failed_contribute': 0,
                       'said_off': set()}, own=('next_run', 'failed_trips'))

# Capital Treasury (NEW, 22 Dec, GitHub issue 11). Seen live at 1600x900: the "i" next to "Clan Capital"
# lists the upgrades in progress; when every upgrade is done it lists "Capital Treasury". Tapping that line
# opens Capital Peak with the Capital Hall selected and a "Treasury" button; its window has a green
# "Contribute <all your Capital Gold>" button. A clan with upgrades still open has no such line, and the bot
# then does nothing.
INFO_BUTTON = (680, 33)
INFO_LIST_REGION = (590, 110, 1010, 600)
TREASURY_BUTTON_REGION = (560, 690, 1300, 860)
TREASURY_TITLE_REGION = (560, 15, 1040, 95)
CONTRIBUTE_REGION = (1040, 730, 1340, 860)
TREASURY_CLOSE = (1313, 50)
GOLD_COUNTER = (1390, 30, 1510, 72)
RAID_WINDOW_CLOSE = (1354, 102)


def _log(msg):
    print(f'[CAPITAL] {msg}')


def due(cfg):
    return bool(cfg.get('CAPITAL_RAIDS_ENABLED', False)) and time.time() >= _state['next_run']


def _village():
    """The account being played (each has its own Capital Gold), None with a single one."""
    try:
        from smart.economy import _account
        return _account()[0]
    except Exception:
        return None


def contribute_due(cfg):
    return (bool(cfg.get('CAPITAL_CONTRIBUTE', False))
            and time.time() >= _state['next_contribute'].get(_village(), 0.0))


def _wait(cond, seconds, step=1.0):
    end = time.time() + seconds
    while time.time() < end:
        if cond():
            return True
        time.sleep(step)
    return cond()


def _save(vision, tag):
    os.makedirs('logs', exist_ok=True)
    path = os.path.join('logs', f"capital_{tag}_{time.strftime('%H-%M-%S')}.png")
    cv2.imwrite(path, vision.grab())
    return path


def _on_capital(vision):
    return vision.match_template_region(TITLE_REGION, 'capital_title', 0.8) is not None


def _on_raid_map(vision):
    return vision.match_template_region(TITLE_REGION, 'capital_attacking_raid', 0.8) is not None


def _find_airship(vision, looks=3, keys=AIRSHIP_KEYS, threshold=AIRSHIP_THRESHOLD):
    """(position, score) of the airship (or the pictures `keys`) on the shore, position None below `threshold`.

    FIX (20 Nov): one look right after the map drag missed it (the map still glides for a moment, and
    at this zoom the picture fits best at 105 %, a size that was not tried: 0.64 at 100 %, 0.89 at
    105 %). Now several sizes and up to `looks` frames."""
    # UPDATE (9 Dec): sceneries reskin the airship; the dark scenery's is a small grey one (0.53 with
    # the usual picture, 0.81 with its own, tested live). Every airship picture is tried.
    imgs = []
    for key in keys:
        tpl = vision.templates.get(key)
        if tpl:
            img = tpl['img']
            imgs.append(cv2.cvtColor(img, cv2.COLOR_BGR2GRAY) if img.ndim == 3 else img)
    if not imgs:
        return None, 0.0
    best, best_score = None, 0.0
    for look in range(looks):
        if look:
            time.sleep(0.8)
        gray = cv2.cvtColor(vision.grab(), cv2.COLOR_BGR2GRAY)
        for img in imgs:
            for s in AIRSHIP_SCALES:
                t = img if s == 1.0 else cv2.resize(img, None, fx=s, fy=s,
                                                    interpolation=cv2.INTER_AREA if s < 1 else cv2.INTER_LINEAR)
                res = cv2.matchTemplate(gray, t, cv2.TM_CCOEFF_NORMED)
                th, tw = t.shape[:2]
                for x1, y1, x2, y2 in HUD_ZONES:     # never a button: the small grey airship scored
                    res[max(0, y1 - th // 2):max(0, y2 - th // 2),   # 0.87 on the "<" of the bottom bar
                        max(0, x1 - tw // 2):max(0, x2 - tw // 2)] = -1
                _mn, score, _ml, loc = cv2.minMaxLoc(res)
                if score > best_score:
                    best, best_score = (loc[0] + tw // 2, loc[1] + th // 2), score
        if best_score >= threshold:
            return best, best_score
    return None, best_score


def go_to_capital(vision):
    from ui2_zoom import zoom_out
    zoom_out()
    time.sleep(0.5)
    seen = 0.0
    for pan in (None,) + AIRSHIP_PANS:
        if pan:
            swipe(*pan, duration=500)
            time.sleep(1.5)
        hit, score = _find_airship(vision)
        seen = max(seen, score)
        if hit:
            _log(f'Airship found at {hit} (score {score:.2f}), flying to the Clan Capital')
            tap(*hit)
            if _wait(lambda: _on_capital(vision), 15):
                return True
            _log(f'The Clan Capital did not open, saved {_save(vision, "no_capital")}')
            return False
    _log(f'Airship not found (best score {seen:.2f}), saved {_save(vision, "no_airship")}')
    for x1, y1, x2, y2 in reversed(AIRSHIP_PANS):        # put the map back where the home routines expect it
        swipe(x2, y2, x1, y1, duration=500)
        time.sleep(1.0)
    return False


def go_home(vision):
    for _ in range(3):
        if _on_raid_map(vision):
            tap(*MAP_BUTTON)
            _wait(lambda: _on_capital(vision), 10)
        if _on_capital(vision):
            tap(*RETURN_HOME_BUTTON)
            if _wait(lambda: vision.is_home_village(), 20):
                return True
        time.sleep(1.0)
    return vision.is_home_village()


def _in_battle(screen):
    """The red Surrender / End Battle button is on screen (0.67-0.69 of that spot is red in a battle,
    0.00-0.01 on the raid map, the Attack Now? window and the result screens)."""
    h = cv2.cvtColor(screen[645:695, 35:195], cv2.COLOR_BGR2HSV)
    red = ((h[..., 0] < 8) | (h[..., 0] > 172)) & (h[..., 1] > 150) & (h[..., 2] > 140)
    return float(red.mean()) > 0.4


def _live_cards(screen):
    """Slots of the raid battle bar that hold a card with something left: a live card is bright
    (mean brightness 155-180), a used one is grey and an empty slot shows the dimmed map (44-84).
    Empty outside a battle."""
    if not _in_battle(screen):
        return []
    hsv = cv2.cvtColor(screen, cv2.COLOR_BGR2HSV)
    return [i for i, x in enumerate(CARD_XS)
            if float(hsv[770:860, x - 40:x + 40, 2].mean()) > CARD_LIVE_BRIGHTNESS]


def _card_picture(screen, i):
    return cv2.cvtColor(screen[735:895, max(0, CARD_XS[i] - 58):CARD_XS[i] + 58], cv2.COLOR_BGR2GRAY)


def _aim_unknown(vision, i, points, used):
    """Tap card i on the best building. FIX (29 Dec, issue 45: Frost and Graveyard landed in the water): only
    a card whose place in the bar was set by hand was aimed, every other spell went down the troop grid.
    The game refuses troops on top of a building but takes a spell there, so the card itself says which of
    the two it is: its count goes down or it does not. Returns how often it was used that way."""
    from raid_targets import target
    hits = 0
    while hits < MAX_AIMED:
        spot = target(points, 'graveyard' if hits else 'frost', used)
        if not spot:
            break
        tap(CARD_XS[i], CARD_Y)
        time.sleep(0.3)
        before = vision.grab()
        if i not in _live_cards(before):
            break
        tap(*spot)
        time.sleep(0.5)
        after = vision.grab()
        if not _in_battle(after):
            break
        changed = cv2.absdiff(_card_picture(before, i), _card_picture(after, i)) > 40
        if int(changed.sum()) < CARD_CHANGED_PX:
            break
        used.append(spot)
        hits += 1
        if i not in _live_cards(after):
            break
    return hits


def _deploy_all(vision=None, cfg=None):
    """Play every card of the raid battle bar. Returns how many cards still have something left.

    FIX (20 Nov, two raid attacks ended at 0 %): the first slot (the troops) was never tapped, the
    list started at the second one, so only spells were played; and troops only land inside the area
    the game highlights, which is not the old line along the bottom. Now every live card is tapped,
    followed by a grid of spots from the middle of the map outwards: taps outside the highlighted
    area are ignored by the game, the others drop a squad each. Repeated while a card stays lit."""
    from adb import tap_batch_small
    from raid_targets import buildings, spell_slots, target
    slots = spell_slots(cfg or {}, len(CARD_XS))
    used = {i: [] for i in slots}
    aimed, probed = [], set()
    for round_no in range(DEPLOY_ROUNDS):
        screen = vision.grab() if vision is not None else None
        live = _live_cards(screen) if screen is not None else list(range(len(CARD_XS)))
        if not live:
            return 0
        shift = (0, 0) if round_no % 2 == 0 else (DEPLOY_STEP[0] // 2, DEPLOY_STEP[1] // 2)
        spots = [(x + shift[0], y + shift[1]) for x, y in DEPLOY_SPOTS]
        # Aim configured spells before troop effects obscure the buildings. Never
        # send an untargeted spell down the troop grid, even on a retry.
        spells = [i for i in live if i in slots]
        points = buildings(screen) if screen is not None else []
        if spells and screen is not None:
            for i in spells:
                spot = target(points, slots[i], used[i])
                if spot and i in _live_cards(vision.grab()):
                    tap(CARD_XS[i], CARD_Y)
                    time.sleep(0.25)
                    if i in _live_cards(vision.grab()):
                        tap(*spot)
                        used[i].append(spot)
                        time.sleep(0.3)
        for i in live:
            if i in slots:
                continue
            if spells and vision is not None and i not in _live_cards(vision.grab()):
                continue
            if points and i not in probed:
                probed.add(i)
                hits = _aim_unknown(vision, i, points, aimed)
                if hits:
                    _log(f'Card {i + 1}: used on {hits} building(s)')
                if hits and i not in _live_cards(vision.grab()):
                    continue
            tap(CARD_XS[i], CARD_Y)
            time.sleep(0.25)
            # every spot twice: on a fresh district the highlighted area is a narrow strip that only
            # a few spots hit, and each tap inside it drops one more squad
            tap_batch_small([p for p in spots for _ in range(2)])
            time.sleep(0.3)
    return len(_live_cards(vision.grab())) if vision is not None else 0


CONFIRM_TITLE_REGION = (500, 80, 1100, 180)
CONFIRM_ATTACK_REGION = (1150, 440, 1500, 580)
NEXT_RAID_REGION = (600, 740, 1000, 860)


def _next_raid_if_offered(vision):
    """UPDATE (seen 20 Nov): when the clan finishes a raid, a "Congratulations ... Next Raid" window
    covers the raid map. Tap Next Raid to get the map of the next enemy capital."""
    btn = vision.match_template_region(NEXT_RAID_REGION, 'capital_next_raid', 0.8)
    if not btn:
        return False
    _log('Raid finished by the clan, moving on to the next raid')
    tap(*btn)
    time.sleep(3.0)
    return True


def _confirm_attack(vision):
    """Only tap a positively identified enabled confirmation, never a blind fallback."""
    if _in_battle(vision.grab()):
        return True
    if not _wait(lambda: vision.match_template_region(CONFIRM_TITLE_REGION, 'capital_attack_now', 0.8) is not None,
                 6, 0.5):
        _log('Attack confirmation did not open')
        return False
    from capital_navigation import find_attack_button
    for _ in range(3):
        screen = vision.grab()
        btn = find_attack_button(screen, vision.templates, confirm=True)
        if btn:
            _log('Attack Now? window: starting the raid attack')
            tap(*btn)
            time.sleep(1.0)
            return True
        time.sleep(.5)
    _log('Enabled confirmation button not recognised')
    return False


def _select_raid_district(vision, pause_if_needed=None):
    """Try visible map labels before legacy positions, checking fresh button frames."""
    from capital_navigation import district_candidates, find_attack_button
    try:
        positions = district_candidates(vision.grab())
    except (OSError, ValueError, cv2.error) as exc:
        _log(f'District labels unreadable ({exc.__class__.__name__}); trying legacy positions')
        positions = []
    if positions:
        _log(f'Found {len(positions)} visible district label(s) below 100%')
    for point in DISTRICTS:
        if not any(abs(point[0]-x) < 55 and abs(point[1]-y) < 55 for x,y in positions):
            positions.append(point)
    for point in positions:
        if callable(pause_if_needed):
            pause_if_needed()
        tap(*point)
        time.sleep(1.2)
        for _ in range(3):
            attack = find_attack_button(vision.grab(), vision.templates)
            if attack:
                _log(f'Enabled district Attack button found at {attack}')
                tap(*attack)
                return True
            time.sleep(.4)
        tap(1590, 400)       # close the district panel before the next candidate
        time.sleep(.6)
    return False


def _raid_battle(vision, cfg=None):
    """Deploy everything, then wait for the end screen ('Map' button) and tap it."""
    if not _confirm_attack(vision):
        _log(f'Raid attack not started; saved {_save(vision, "confirmation_missing")}')
        return False
    # Do not deploy until the battle has actually opened.
    if not _wait(lambda: bool(_live_cards(vision.grab())), 20, 1.0):
        _log(f'Raid battle / troop bar did not load; saved {_save(vision, "battle_not_started")}')
        return False
    time.sleep(1.0)
    left = _deploy_all(vision, cfg)
    _log('Everything deployed' if not left else f'{left} card(s) could not be played completely')
    start = time.time()
    while time.time() - start < BATTLE_TIMEOUT_SECONDS:
        end_btn = vision.match_template_region((300, 330, 1300, 900), 'capital_end_map', 0.8)
        if end_btn:
            _log(f'Raid battle finished after {int(time.time() - start)} s')
            tap(*end_btn)
            return _wait(lambda: _on_raid_map(vision), 20)
        time.sleep(2.0)
    _log(f'Raid battle did not finish, saved {_save(vision, "battle_timeout")}')
    return False


def run(adb, vision, cfg, pause_if_needed=None):
    """Use the raid attacks left this weekend. Returns 'done', 'skipped' or 'RECOVERY'."""
    if not cfg.get('CAPITAL_CONTRIBUTE', False) and _village() not in _state['said_off']:
        # (24 Dec, issue 11: "doesnt donate capital gold" with the option off for the account being played)
        _state['said_off'].add(_village())
        _log('Raids only: "Give Capital Gold to the Capital Treasury" is off for this account')
    _state['next_run'] = time.time() + RECHECK_SECONDS
    if not go_to_capital(vision):
        # FIX (20 Nov): one missed airship switched the raids off for 4 hours. Try again after
        # RETRY_SECONDS, up to MAX_FAILED_TRIPS times in a row.
        _state['failed_trips'] += 1
        if _state['failed_trips'] < MAX_FAILED_TRIPS:
            _state['next_run'] = time.time() + RETRY_SECONDS
            _log(f'Trying again in {RETRY_SECONDS // 60} minutes')
        else:
            _state['failed_trips'] = 0
            _log(f'Giving up for {RECHECK_SECONDS // 3600} hours')
        return 'skipped' if vision.is_home_village() else 'RECOVERY'
    _state['failed_trips'] = 0
    tap(*RAID_MAP_BUTTON)
    time.sleep(2.0)
    _next_raid_if_offered(vision)
    if not _wait(lambda: _on_raid_map(vision), 10):
        _log('No raid weekend running (Raid Map did not open)')
        return 'done' if go_home(vision) else 'RECOVERY'
    attacks = 0
    for _attempt in range(int(cfg.get('CAPITAL_MAX_RAIDS', 6) or 6)):
        if callable(pause_if_needed):
            pause_if_needed()
        _next_raid_if_offered(vision)
        # A zero counter on the raid map is evidence; failure to find a button is not.
        screen = vision.grab()
        if vision.match_template(screen, 'capital_attacks_zero', .92, region=(1250, 700, 1600, 900)):
            _log('No raid attacks left (zero counter recognised)')
            break
        if not _select_raid_district(vision, pause_if_needed):
            _log(f'No enabled district Attack button recognised; availability is unknown, saved {_save(vision, "district_not_recognised")}')
            _state['next_run'] = time.time() + RETRY_SECONDS
            return 'RECOVERY'
        if not _raid_battle(vision, cfg):
            _state['next_run'] = time.time() + RETRY_SECONDS
            return 'RECOVERY'
        attacks += 1
    _log(f'{attacks} raid attack(s) made')
    return 'done' if go_home(vision) else 'RECOVERY'

# ---------------------------------------------------------------------------------------------
def _find(vision, region, key, seconds=0.0):
    """Centre of the picture `key` in `region`, waiting up to `seconds` for it, else None."""
    end = time.time() + seconds
    while True:
        hit = vision.match_template_region(region, key, 0.8)
        if hit or time.time() >= end:
            return hit
        time.sleep(0.5)


def _contribute_button(vision):
    """The green Contribute button, or None (missing, or grey: no Capital Gold to give)."""
    hit = _find(vision, CONTRIBUTE_REGION, 'capital_contribute')
    if not hit:
        return None
    x, y = int(hit[0]), int(hit[1])
    hsv = cv2.cvtColor(vision.grab()[y - 15:y + 50, x - 80:x + 80], cv2.COLOR_BGR2HSV)
    green = (hsv[..., 0] > 30) & (hsv[..., 0] < 75) & (hsv[..., 1] > 110)
    return (x, y + 15) if float(green.mean()) > 0.25 else None


def _give_to_treasury(vision, look_only=False):
    """On the Capital map: open the treasury and contribute. Returns what happened, for the log."""
    tap(*INFO_BUTTON)
    line = _find(vision, INFO_LIST_REGION, 'capital_treasury_line', 4)
    if not line:
        tap(*INFO_BUTTON)
        if 'capital_treasury_line' not in vision.templates:
            return 'the picture templates/capital/capital_treasury_line.png is missing: nothing given'
        return 'no Capital Treasury in the list (the clan still has Capital upgrades open): nothing given'
    tap(*line)
    button = _find(vision, TREASURY_BUTTON_REGION, 'capital_treasury_button', 8)
    if not button:
        return f'the Treasury button did not show, saved {_save(vision, "no_treasury")}'
    time.sleep(0.5)
    tap(*button)
    if not _find(vision, TREASURY_TITLE_REGION, 'capital_treasury_title', 6):
        return f'the Capital Treasury window did not open, saved {_save(vision, "no_treasury")}'
    time.sleep(0.5)
    give = _contribute_button(vision)
    if not give:
        result = 'no Capital Gold to give'
    elif look_only:
        result = f'ready to contribute at {give} (look only)'
    else:
        x1, y1, x2, y2 = GOLD_COUNTER
        before = vision.grab()[y1:y2, x1:x2].copy()
        tap(*give)
        time.sleep(2.5)
        after = vision.grab()[y1:y2, x1:x2]
        if float(cv2.absdiff(before, after).mean()) > 4:
            result = 'Capital Gold contributed to the Capital Treasury'
        else:
            # never guess at a window that was not seen yet: keep a picture and leave
            result = f'the Capital Gold did not change after Contribute, saved {_save(vision, "contribute")}'
    if _find(vision, TREASURY_TITLE_REGION, 'capital_treasury_title'):
        tap(*TREASURY_CLOSE)
        time.sleep(1.0)
    return result


def contribute(vision, look_only=False):
    """Put all Capital Gold into the Capital Treasury (CAPITAL_CONTRIBUTE). 'done', 'skipped' or 'RECOVERY'."""
    village = _village()
    _state['next_contribute'][village] = time.time() + RECHECK_SECONDS
    if not go_to_capital(vision):
        _state['failed_contribute'] += 1
        if _state['failed_contribute'] < MAX_FAILED_TRIPS:
            _state['next_contribute'][village] = time.time() + RETRY_SECONDS
        else:
            _state['failed_contribute'] = 0
        return 'skipped' if vision.is_home_village() else 'RECOVERY'
    _state['failed_contribute'] = 0
    time.sleep(1.5)
    if vision.match_template_region(NEXT_RAID_REGION, 'capital_next_raid', 0.8):
        tap(*RAID_WINDOW_CLOSE)                 # the "Congratulations / Next Raid" window covers the map
        time.sleep(1.5)
    _log('Treasury: ' + _give_to_treasury(vision, look_only))
    for _ in range(3):                          # from Capital Peak back to the Capital map
        if _on_capital(vision):
            break
        if _find(vision, TREASURY_TITLE_REGION, 'capital_treasury_title'):
            tap(*TREASURY_CLOSE)
            time.sleep(1.0)
        tap(*MAP_BUTTON)
        _wait(lambda: _on_capital(vision), 6)
    return 'done' if go_home(vision) else 'RECOVERY'
