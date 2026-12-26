"""Explicit upgrade allow-list by type, independent of UI language."""
import re

NAMES=('Town Hall','Cannon','Archer Tower','Mortar','Air Defense','Wizard Tower','Air Sweeper',
       'Hidden Tesla','Bomb Tower','X-Bow','Inferno Tower','Eagle Artillery','Scattershot',
       'Spell Tower','Monolith','Multi-Archer Tower','Multi-Gear Tower','Ricochet Cannon',
       'Firespitter','Firecracker Tower','Revenge Tower','Super Wizard Tower','Spiky Tower',
       'Crafting Station','Guardian Shrine','Army Camp','Barracks','Dark Barracks','Laboratory','Spell Factory',
       'Dark Spell Factory','Workshop','Clan Castle','Blacksmith','Pet House','Hero Hall',
       "Builder's Hut",'Gold Mine','Elixir Collector','Dark Elixir Drill','Gold Storage',
       'Elixir Storage','Dark Elixir Storage','Bomb','Giant Bomb','Air Bomb',
       'Seeking Air Mine','Spring Trap','Skeleton Trap','Tornado Trap','Giga Bomb',
       'Barbarian King','Archer Queen','Grand Warden','Royal Champion','Minion Prince','Dragon Duke')
TYPES=tuple((re.sub('[^a-z0-9]+','_',name.lower()).strip('_'),name) for name in NAMES)
IDS={key for key,_ in TYPES}


def selected(value):
    if not isinstance(value,str):return set()
    return {part.strip() for part in value.split(',') if part.strip() in IDS}


def serialize(values):
    chosen=set(values)
    return ','.join(key for key,_ in TYPES if key in chosen)


def normalize(title):
    title=re.split(r'\s+(?:x\s*\d+|level\s*\d+)',title,flags=re.I)[0]
    letters=re.sub('[^a-z]','',title.lower())
    return re.sub(r'(.)\1+',r'\1',letters)


def identify(title):
    normalized=normalize(title)
    matches=[key for key,name in TYPES if normalize(name)==normalized]
    return matches[0] if len(matches)==1 else None
