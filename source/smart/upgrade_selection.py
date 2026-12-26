"""Explicit research and current-wall-level allow lists; no game input."""
import re

# Names supported by the user's local MyBot laboratory selector. No wildcard entries.
_TROOPS = ('Barbarian', 'Archer', 'Giant', 'Goblin', 'Wall Breaker', 'Balloon', 'Wizard',
           'Healer', 'Dragon', 'P.E.K.K.A', 'Baby Dragon', 'Miner', 'Electro Dragon',
           'Yeti', 'Dragon Rider', 'Electro Titan', 'Root Rider', 'Thrower', 'Meteor Golem',
           'Minion', 'Hog Rider', 'Valkyrie', 'Golem', 'Witch', 'Lava Hound', 'Bowler',
           'Ice Golem', 'Headhunter', 'Apprentice Warden', 'Druid', 'Furnace', 'Ruin Witch')
_SPELLS = ('Lightning Spell', 'Healing Spell', 'Rage Spell', 'Jump Spell', 'Freeze Spell',
           'Clone Spell', 'Invisibility Spell', 'Recall Spell', 'Revive Spell', 'Totem Spell',
           'Heroic Spell', 'Poison Spell', 'Earthquake Spell', 'Haste Spell', 'Skeleton Spell',
           'Bat Spell', 'Overgrowth Spell', 'Ice Block Spell', 'Angry Spell')
_SIEGES = ('Wall Wrecker', 'Battle Blimp', 'Stone Slammer', 'Siege Barracks', 'Log Launcher',
           'Flame Flinger', 'Battle Drill', 'Troop Launcher', 'Sky Wagon')
_SQUADS = ('Barch Squads', 'Giant Wizard Squads', 'Wall Breaker Squads', 'Minion Squads',
           'Balloon Squads', 'Golem Witch Squads', 'Hog Rider Squads', 'Miner Squads',
           'Healer Squads', 'P.E.K.K.A Titan Squads', 'Dragons Squads', 'Baby Dragon Squads')


def _id(group, name):
    name = name.replace('P.E.K.K.A', 'Pekka')
    return group + '_' + re.sub('[^a-z0-9]+', '_', name.lower()).strip('_')


RESEARCH = tuple((_id(group, name), name, label)
                 for group, label, names in (('troop', 'Troops', _TROOPS),
                                            ('spell', 'Spells', _SPELLS),
                                            ('siege', 'Siege machines', _SIEGES),
                                            ('squad', 'Squads', _SQUADS))
                 for name in names)
RESEARCH_IDS = {key for key, _, _ in RESEARCH}
WALL_LEVELS = tuple(range(1, 21))


def research_selected(value):
    return {v.strip() for v in value.split(',') if v.strip() in RESEARCH_IDS} if isinstance(value, str) else set()


def research_serialize(values):
    chosen = set(values)
    return ','.join(key for key, _, _ in RESEARCH if key in chosen)


def wall_selected(value):
    if not isinstance(value, str):
        return set()
    return {int(v.strip()) for v in value.split(',') if v.strip().isdigit() and int(v.strip()) in WALL_LEVELS}


def wall_serialize(values):
    chosen = set(values)
    return ','.join(str(level) for level in WALL_LEVELS if level in chosen)


def _normalize(title):
    # Exact full names only. Dragon must never authorize Electro Dragon or Dragon Rider.
    title = re.split(r'\s*\(?\b(?:level|lvl)\.?\s*\d+', str(title), flags=re.I)[0]
    return re.sub('[^a-z]', '', title.lower())


def research_identity(title):
    text = _normalize(title)
    aliases = {'appwarden': 'troop_apprentice_warden', 'siegebarrack': 'siege_siege_barracks',
               'healspell': 'spell_healing_spell'}
    if text in aliases:
        return aliases[text]
    matches = [key for key, name, _ in RESEARCH
               if text == _normalize(name) or (name.endswith(' Spell') and text == _normalize(name[:-6]))]
    return matches[0] if len(matches) == 1 else None


def research_allowed(cfg, title):
    return (not (cfg or {}).get('LAB_PICK_TYPES', False)
            or research_identity(title) in research_selected(cfg.get('LAB_ALLOWED_TYPES', '')))


def wall_level_allowed(cfg, level):
    return (not (cfg or {}).get('WALL_PICK_LEVELS', False)
            or type(level) is int and level in wall_selected(cfg.get('WALL_ALLOWED_LEVELS', '')))


def parse_wall_level(text):
    """Accept an explicit current-level label, never a cost, wall count or upgrade destination."""
    text = str(text)
    if re.search(r'\bupgrade\s+to\b|->|→', text, re.I):
        return None
    levels = re.findall(r'\bwall\s*\(?\s*(?:level|lvl\.?)[ \t]*(\d{1,2})\b', text, re.I)
    found = {int(n) for n in levels if int(n) in WALL_LEVELS}
    return next(iter(found)) if len(found) == 1 else None


def read_wall_level(vision, frame):
    """Read the selected wall, conservatively. Unrecognized or ambiguous levels stay untouched."""
    import cv2
    import fixed_points as fp
    import numpy as np
    x1, y1, x2, y2 = fp.WALL_LEVEL_CHECK_REGION
    roi = frame[y1:y2, x1:x2]
    scores = []
    for key, tpl in (getattr(vision, 'wall_level_templates', {}) or {}).items():
        if not re.fullmatch(r'lvl\d+', key):
            continue
        image = tpl['img']
        if roi.shape[0] < image.shape[0] or roi.shape[1] < image.shape[1]:
            continue
        result = cv2.matchTemplate(roi, image, cv2.TM_CCOEFF_NORMED)
        result[~np.isfinite(result)] = -1
        scores.append((float(cv2.minMaxLoc(result)[1]), int(key[3:])))
    scores.sort(reverse=True)
    if scores and scores[0][0] >= .85 and (len(scores) == 1 or scores[0][0] - scores[1][0] >= .08):
        return scores[0][1]
    # The left-side selection panel only; exclude the Build list and top resource counters.
    from smart.planner import _ocr
    try:
        return parse_wall_level(_ocr(frame[480:880, 150:1170]))
    except Exception:
        return None
