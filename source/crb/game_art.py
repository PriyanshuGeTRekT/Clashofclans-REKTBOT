"""Local game artwork with per-image provenance; no network or DLL loading at runtime."""
import json
from pathlib import Path
FOLDER=Path(__file__).resolve().parent/'assets/game_art'
PETS=(('lassi','L.A.S.S.I'),('electro_owl','Electro Owl'),('mighty_yak','Mighty Yak'),
      ('unicorn','Unicorn'),('frosty','Frosty'),('diggy','Diggy'),('poison_lizard','Poison Lizard'),
      ('phoenix','Phoenix'),('spirit_fox','Spirit Fox'),('angry_jelly','Angry Jelly'),
      ('sneezy','Sneezy'),('greedy_raven','Greedy Raven'))
_manifest=None

def artwork(key,section='buildings'):
    global _manifest
    if _manifest is None:_manifest=json.loads((FOLDER/'manifest.json').read_text(encoding='utf-8'))
    filename=_manifest.get(section,{}).get(key,{}).get('file')
    path=FOLDER/filename if filename else None
    return path if path and path.is_file() else None
