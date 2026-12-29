# smart/upgrade_names.py - the names in the game's upgrade lists, and which one a row or window means.
#
# For the "Choose..." lists of the settings: which buildings, research, pets and equipment the bot may
# upgrade. The setting is a comma separated list of these names (a name the list does not know yet, such as
# a new building, can be typed in and is matched the same way); empty means everything.
#
# Tesseract slips on the game's font ("Ain Bomb", "MonolrtH", "SPRiIng TRap x &"), so a name does not have
# to be read perfectly. But it has to be clearly closer to one name than to all others: a Bomb is not a
# Giant Bomb, and a Dragon is not a Dragon Rider. A row that cannot be told apart is left alone.
import difflib
import re

from smart import challenges

BUILDINGS = (
    ('Heroes', ('Barbarian King', 'Archer Queen', 'Minion Prince', 'Grand Warden', 'Royal Champion', 'Dragon Duke')),
    ('Defenses', ('Cannon', 'Archer Tower', 'Mortar', 'Air Defense', 'Wizard Tower', 'Air Sweeper', 'Hidden Tesla',
                  'Bomb Tower', 'X-Bow', 'Inferno Tower', 'Eagle Artillery', 'Scattershot', "Builder's Hut",
                  'Spell Tower', 'Monolith', 'Multi-Archer Tower', 'Ricochet Cannon', 'Multi-Gear Tower',
                  'Firespitter', 'Revenge Tower', 'Super Wizard Tower', 'Spiky Tower', 'Firecracker Tower',
                  'Crafting Station', 'Guardian Shrine', 'Smasher', 'Longshot', 'Logger')),
    ('Army', ('Army Camp', 'Barracks', 'Dark Barracks', 'Squad Barracks', 'Laboratory', 'Spell Factory',
              'Dark Spell Factory', 'Workshop', 'Clan Castle', 'Hero Hall', 'Blacksmith', 'Pet House')),
    ('Resources', ('Town Hall', 'Gold Mine', 'Elixir Collector', 'Dark Elixir Drill', 'Gold Storage',
                   'Elixir Storage', 'Dark Elixir Storage', 'Helper Hut')),
    ('Traps', ('Bomb', 'Spring Trap', 'Giant Bomb', 'Air Bomb', 'Seeking Air Mine', 'Skeleton Trap',
               'Tornado Trap', 'Giga Bomb')),
)
RESEARCH = (
    ('Troops', ('Barbarian', 'Archer', 'Giant', 'Goblin', 'Wall Breaker', 'Balloon', 'Wizard', 'Healer', 'Dragon',
                'P.E.K.K.A', 'Baby Dragon', 'Miner', 'Electro Dragon', 'Yeti', 'Dragon Rider', 'Electro Titan',
                'Root Rider', 'Thrower', 'Meteor Golem', 'Minion', 'Hog Rider', 'Valkyrie', 'Golem', 'Witch',
                'Lava Hound', 'Bowler', 'Ice Golem', 'Headhunter', 'Apprentice Warden', 'Druid', 'Furnace',
                'Ruin Witch')),
    ('Spells', ('Lightning Spell', 'Healing Spell', 'Rage Spell', 'Jump Spell', 'Freeze Spell', 'Clone Spell',
                'Invisibility Spell', 'Recall Spell', 'Revive Spell', 'Totem Spell', 'Heroic Spell',
                'Poison Spell', 'Earthquake Spell', 'Haste Spell', 'Skeleton Spell', 'Bat Spell',
                'Overgrowth Spell', 'Ice Block Spell', 'Angry Spell')),
    ('Siege machines', ('Wall Wrecker', 'Battle Blimp', 'Stone Slammer', 'Siege Barracks', 'Log Launcher',
                        'Flame Flinger', 'Battle Drill', 'Troop Launcher', 'Sky Wagon')),
    ('Squads', ('Barch Squads', 'Giant Wizard Squads', 'Wall Breaker Squads', 'Minion Squads', 'Balloon Squads',
                'Golem Witch Squads', 'Hog Rider Squads', 'Miner Squads', 'Healer Squads',
                'P.E.K.K.A Titan Squads', 'Dragons Squads', 'Baby Dragon Squads')),
)
PETS = (
    ('Pets', ('L.A.S.S.I', 'Electro Owl', 'Mighty Yak', 'Unicorn', 'Frosty', 'Diggy', 'Poison Lizard', 'Phoenix',
              'Spirit Fox', 'Angry Jelly', 'Sneezy', 'Greedy Raven')),
)
EQUIPMENT = (
    ('Barbarian King', ('Barbarian Puppet', 'Rage Vial', 'Earthquake Boots', 'Vampstache', 'Giant Gauntlet',
                        'Spiky Ball', 'Snake Bracelet', 'Stick Horse')),
    ('Archer Queen', ('Archer Puppet', 'Invisibility Vial', 'Giant Arrow', 'Healer Puppet', 'Frozen Arrow',
                      'Magic Mirror', 'Action Figure', 'Monolith Arrow')),
    ('Minion Prince', ('Henchmen Puppet', 'Dark Orb', 'Metal Pants', 'Noble Iron', 'Dark Crown', 'Meteor Staff',
                       'Portal Pendant')),
    ('Grand Warden', ('Eternal Tome', 'Life Gem', 'Rage Gem', 'Healing Tome', 'Fireball', 'Lavaloon Puppet',
                      'Heroic Torch')),
    ('Royal Champion', ('Royal Gem', 'Seeking Shield', 'Hog Rider Puppet', 'Haste Vial', 'Rocket Spear',
                        'Electro Boots', 'Frost Flake')),
    ('Dragon Duke', ('Fire Heart', 'Flame Blower', 'Stun Blaster', 'Electro Fangs', 'Rocket Backpack',
                     'Revenge Deck')),
)
TRADER_GOODS = (                         # what the Trader sells for Raid Medals (trader.py), as written there
    ('Ores', ('Starry Ore', 'Glowy Ore', 'Shiny Ore')),
    ('Magic items', ('Research Potion', 'Pet Potion', 'Hero Potion', 'Power Potion', 'Resource Potion', 'Wall Ring')),
    ('Resources', ('Gold', 'Elixir', 'Dark Elixir')),
    ('Builder Base', ('Builder Gold', 'Builder Elixir', 'Builder Star Jar', 'Clock Tower Potion')),
)
# setting -> (Build menu tab, the names in groups)
LISTS = {
    'UPGRADE_PICK_BUILDINGS': ('builders', BUILDINGS),
    'UPGRADE_PICK_LAB': ('lab', RESEARCH),
    'UPGRADE_PICK_PETS': ('pets', PETS),
    'UPGRADE_PICK_EQUIPMENT': ('equipment', EQUIPMENT),
    'CG_PICK': ('clan_games', challenges.NAMES),             # Clan Games challenges, the same kind of list
    'RAID_MEDALS_PICK': ('trader', TRADER_GOODS),            # what to buy with Raid Medals, the same kind of list
}
SETTING = {tab: key for key, (tab, _groups) in LISTS.items()}
WALL_LEVELS = tuple(range(1, 21))

MIN_SCORE = 0.85                     # names read with a slip or two: 0.857 and up
SURE_SCORE = 0.93                    # from here on the number of words does not matter (a space got lost)
MIN_LEAD = 0.05                      # ahead of the next best name


def names(key):
    return [name for _title, group in LISTS[key][1] for name in group]


def chosen(value):
    """The names of a setting, as they are written there."""
    return [w.strip() for w in str(value or '').split(',') if w.strip()]


def wanted(key, value):
    """The chosen names of a setting, spelled as in the list. A name can be typed in any way: "pekka", "x bow"
    and "cannons" mean P.E.K.K.A, X-Bow and Cannon. What is not in the list stays as it was typed."""
    known = names(key)
    same = {letters(n): n for n in known}
    out = []
    for word in chosen(value):
        a = letters(word)
        forms = [a] + ([a[:-1], a[:-2]] if a.endswith('s') else [])            # Cannons, Witches
        name = next((same[f] for f in forms if f in same), None) or _closest(word, known) or word
        if name.lower() not in (n.lower() for n in out):
            out.append(name)
    return out


def wall_levels(cfg):
    """The wall levels that may be upgraded; an empty set means every level. In a settings file it can also be
    a number, a list or "15-17". Something that holds no level at all gives {0}, which no wall has: walls are
    then left alone instead of every level being paid for."""
    value = re.sub(r'\.0+(?!\d)', '', str((cfg or {}).get('WALL_LEVELS') or ''))
    levels = set()
    for first, last in re.findall(r'(\d+)(?:\s*-\s*(\d+))?', value):
        levels |= {n for n in WALL_LEVELS if int(first) <= n <= int(last or first)}
    return levels or ({0} if value.strip(' ,') else set())


def letters(text):
    return re.sub('[^a-z]', '', str(text).lower())


def _title(text):
    """The name in a row ("Air Defense x 4 _") or window ("Upgrade Ruin Witch to Level 42?")."""
    text = ' '.join(str(text).split())
    text = re.sub(r'^.{0,6}?\b(upgrade|supercharge)\b', '', text, flags=re.I)
    text = re.sub(r'\bto\b(\s+level.*|\W*)$|\s\(?level\b.*$', '', text, flags=re.I)
    return re.sub(r'(?<=\w)\s+x[xk]?\s*\S{0,3}\W*\S{0,2}\s*$', '', text, flags=re.I)      # how many there are


def _words(text):
    return len([w for w in text.split() if len(letters(w)) >= 2])


def _score(title, name):
    a, b = letters(title), letters(name)
    if len(a) < 3 or abs(len(a) - len(b)) > 3:
        return 0.0
    score = difflib.SequenceMatcher(None, a, b, autojunk=False).ratio()
    # a word more or less is another thing (Ice Wizard, Red Dragon), not a name that was read badly
    return score if score >= SURE_SCORE or _words(title) == _words(name) else 0.0


def _closest(title, known):
    ranked = sorted(((_score(title, name), name) for name in known), reverse=True)
    if not ranked or ranked[0][0] < MIN_SCORE or (len(ranked) > 1 and ranked[0][0] - ranked[1][0] < MIN_LEAD):
        return None
    return ranked[0][1]


def identify(text, known, picture=False):
    """The name out of `known` that `text` means, or None. picture: the rows of the Pets and Hero Equipment
    tabs have a wide picture, and a corner of it can be read as a word ("i. Frosty", "Cag, SNEEZY"). Not for
    the other tabs: an unknown "Ram Golem" must not become a Golem."""
    name = _closest(_title(text), known)
    if name or not picture:
        return name
    first, _space, rest = ' '.join(str(text).split()).partition(' ')
    if first and len(letters(first)) <= 3:
        return identify(rest, known, True)
    return None


def pick(cfg, tab, text):
    """(is this row or window one of the chosen ones, the name it was taken for)."""
    key = SETTING.get(tab)
    ticked = wanted(key, (cfg or {}).get(key, '')) if key else []
    if not ticked:
        return True, None
    known = names(key)
    name = identify(text, known + [w for w in ticked if w not in known], picture=tab in ('pets', 'equipment'))
    return name in ticked, name
