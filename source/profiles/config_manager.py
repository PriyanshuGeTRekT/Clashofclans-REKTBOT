# Reconstructed from Pyarmor-decrypted bytecode (profiles.config_manager, Python 3.10).
import json, os, threading, time
from json import JSONDecodeError
import sys

if os.path.dirname(os.path.dirname(os.path.abspath(__file__))) not in sys.path:
    sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))

import defaults
from utils.runtime_paths import resolve_writable_path

# <app_root>/profiles  (global config: profiles/config.json; per-profile: profiles/<name>/config.json)
BASE_DIR = str(resolve_writable_path('profiles'))
GLOBAL_KEYS = [
    'MULTI_VILLAGE_ENABLED', 'VILLAGE_SWITCH_MINUTES', 'SWITCH_ON_LOOT_FULL', 'VILLAGE_COUNT',
    'START_PROFILE', 'EMULATOR_SELECTION', 'EMULATOR_IP', 'EMULATOR_PORT', 'SWITCH_ON_BUILDERS_BUSY',
]
OWN = '_own'                   # in an account's config: the settings that were given a value for this account
LEARNED_KEYS = ('PROFILE_MATCH_THRESHOLD', 'CG_DISABLED_CHALLENGES')      # found out by the bot, per account
# Every UPPER_CASE public name in defaults.py that is not a global key
PROFILE_KEYS = [k for k in dir(defaults) if k.isupper() and not k.startswith('_') and k not in GLOBAL_KEYS]
DEBUG = False


def _safe_load_json(path, fallback=None):
    fb = fallback
    if fb is None:
        fb = {}
    for attempt in range(20):
        try:
            with open(path, 'r', encoding='utf-8-sig') as f:
                return json.load(f)
        except PermissionError:                  # Windows: it is being swapped in right now (see save)
            time.sleep(0.05)
        except FileNotFoundError:
            if attempt >= 3:
                break
            time.sleep(0.03)
        except (JSONDecodeError, OSError, ValueError):
            break
    return fb.copy() if isinstance(fb, dict) else fb


def _exists(path):
    """Also True when the file is gone only for the moment in which a save swaps it."""
    for attempt in range(4):
        if os.path.exists(path):
            return True
        time.sleep(0.03)
    return False


def _default(key):
    if hasattr(defaults, key):
        return getattr(defaults, key)
    try:
        from crb.schema import BY_KEY
        return BY_KEY.get(key, {}).get('default')
    except Exception:
        return None


def _global_defaults():
    cfg = {}
    for key in GLOBAL_KEYS:
        cfg[key] = getattr(defaults, key, False)
    for key in PROFILE_KEYS:
        cfg[key] = getattr(defaults, key, False)
    return cfg


def _profile_defaults():
    # Profile defaults are seeded from the current global config.json (minus global-only keys)
    path = os.path.join(BASE_DIR, 'config.json')
    if os.path.exists(path):
        cfg = _safe_load_json(path, {})
    else:
        cfg = {}
    for key in GLOBAL_KEYS:
        cfg.pop(key, None)
    return cfg


class ConfigManager:
    def _ensure_global_defaults(self, cfg):
        data = cfg
        changed = False
        for key in GLOBAL_KEYS:
            if key not in data:
                data[key] = getattr(defaults, key, False)
                changed = True
        for key in PROFILE_KEYS:
            if key not in data:
                data[key] = getattr(defaults, key, False)
                changed = True
        return changed

    def _ensure_profile_defaults(self, cfg, main_cfg=None):
        # FIX (24 Dec, issue 11): an option added by an update was filled in with its default ("off") here,
        # whatever the main settings said, so turning it on there never reached the accounts.
        data = cfg
        main_cfg = main_cfg or {}
        changed = False
        for key in GLOBAL_KEYS:
            if key in data:
                data.pop(key, None)
                changed = True
        for key in PROFILE_KEYS:
            if key not in data:
                data[key] = main_cfg.get(key, getattr(defaults, key, False))
                changed = True
        return changed

    def _global_path(self):
        os.makedirs(BASE_DIR, exist_ok=True)
        return os.path.join(BASE_DIR, 'config.json')

    def _profile_path(self, profile):
        folder = os.path.join(BASE_DIR, profile)
        os.makedirs(folder, exist_ok=True)
        return os.path.join(folder, 'config.json')

    def load(self, profile=None):
        name = profile
        global_path = self._global_path()
        if not _exists(global_path):
            global_cfg = _global_defaults()
            self.save(global_cfg, None)
        else:
            global_cfg = _safe_load_json(global_path, _global_defaults())
            if not isinstance(global_cfg, dict):
                global_cfg = _global_defaults()
                self.save(global_cfg, None)
        from profiles.legacy_2132 import migrate
        converted = migrate(global_cfg)
        if converted != global_cfg:
            global_cfg = converted
            self.save(global_cfg, None)
        if self._ensure_global_defaults(global_cfg):
            self.save(global_cfg, None)
        for key in global_cfg:
            if global_cfg[key] is None:
                global_cfg[key] = False
        if not name:
            if DEBUG:
                print(f'[CFG] Loading GLOBAL config{global_path}')
            return global_cfg
        profile_path = self._profile_path(name)
        if not _exists(profile_path):
            profile_cfg = _profile_defaults()
            self.save(profile_cfg, name)
        else:
            profile_cfg = _safe_load_json(profile_path, _profile_defaults())
            if not isinstance(profile_cfg, dict):
                profile_cfg = _profile_defaults()
                self.save(profile_cfg, name)
        converted = migrate(profile_cfg)
        if converted != profile_cfg:
            profile_cfg = converted
            self.save(profile_cfg, name)
        if self._ensure_profile_defaults(profile_cfg, global_cfg):
            self.save(profile_cfg, name)
        for key in profile_cfg:
            if profile_cfg[key] is None:
                profile_cfg[key] = False
        merged = global_cfg.copy()
        merged.update(profile_cfg)
        if DEBUG:
            print(f'[CFG] Loading PROFILE config: {name}{profile_path}')
        return merged

    def save(self, cfg, profile=None):
        name = profile
        if name:
            for key in GLOBAL_KEYS:
                cfg.pop(key, None)
        if name:
            path = self._profile_path(name)
            if DEBUG:
                print(f'[CFG] Saving PROFILE config: {name}{path}')
        else:
            path = self._global_path()
            if DEBUG:
                print(f'[CFG] Saving GLOBAL config{path}')
            cfg.pop(OWN, None)
        # FIX (24 Dec): written next to it and swapped in, so a crash (or the bot reading at that moment)
        # never leaves half a file; a broken account file was replaced by a copy of the main settings.
        temp = f'{path}.{os.getpid()}.{threading.get_ident()}.tmp'
        with open(temp, 'w', encoding='utf-8') as f:
            json.dump(cfg, f, indent=2)
        for attempt in range(20):
            try:
                os.replace(temp, path)
                return
            except PermissionError:               # Windows: the other process has it open right now
                if attempt == 19:
                    os.remove(temp)
                    raise
                time.sleep(0.05)

    # FIX (24 Dec, issue 11 "doesnt donate capital gold"): each account gets a full copy of the settings when
    # it is learned, and nothing ever updated it: "otherwise all accounts share the main settings" on the
    # Accounts page was not true. An account now follows the main settings in everything it has the same
    # value for, and keeps the values that were changed for it (listed under OWN, because a main setting
    # may pass through the same value: 90, 85, 80, 75 while pressing "-").
    @staticmethod
    def accounts():
        try:
            return [n for n in sorted(os.listdir(BASE_DIR)) if os.path.isfile(os.path.join(BASE_DIR, n, 'config.json'))]
        except OSError:
            return []

    def share_main_change(self, key, old, new):
        """A main setting changed from old to new: change it for every account without a value of its own."""
        if key in GLOBAL_KEYS or old == new:
            return []
        changed = []
        for name in self.accounts():
            cfg = _safe_load_json(self._profile_path(name), {})
            if not isinstance(cfg, dict) or not cfg:
                continue
            own = list(cfg.get(OWN) or [])
            if key in own:
                continue
            value = cfg.get(key)
            if value is not None and value != old:       # differed before accounts had this list
                if value == _default(key):
                    continue                             # filled in by an update: follows from the next change on
                cfg[OWN] = sorted(own + [key])
            else:
                cfg[key] = new
                changed.append(name)
            self.save(cfg, name)
        return changed

    @staticmethod
    def mark_own(cfg, key, value, main_value):
        """An account got `value` for this setting: its own when it differs from the main settings."""
        own = set(cfg.get(OWN) or [])
        own.discard(key)
        if value != main_value:
            own.add(key)
        cfg[OWN] = sorted(own)

    def reset_account(self, profile):
        """Give an account the main settings again (what the bot learned about the account stays)."""
        old = _safe_load_json(self._profile_path(profile), {})
        cfg = dict(self.load())
        for key in LEARNED_KEYS:
            cfg.pop(key, None)
            if isinstance(old, dict) and old.get(key) is not None:
                cfg[key] = old[key]
        self.save(cfg, profile)

    def own_settings(self, profile):
        """{key: (main value, value of this account)} where the two differ."""
        main_cfg, cfg = self.load(), _safe_load_json(self._profile_path(profile), {})
        if not isinstance(cfg, dict):
            return {}
        try:
            from crb.schema import BY_KEY
        except Exception:
            BY_KEY = {}
        out = {}
        for key, value in cfg.items():
            if key in GLOBAL_KEYS or key in LEARNED_KEYS or key == OWN:
                continue
            main_value = main_cfg.get(key, BY_KEY.get(key, {}).get('default'))
            if main_value is not None and value is not None and value != main_value:
                out[key] = (main_value, value)
        return out

    def log_own_settings(self, profile):
        """Say in the log which settings this account has for itself. Only switches with their value: the
        rest may be a name or a token, and logs get posted."""
        try:
            own = self.own_settings(profile)
            if not own:
                return
            try:
                from crb.schema import BY_KEY, TITLES
            except Exception:
                BY_KEY, TITLES = {}, {}
            parts = []
            for key, (main_value, value) in own.items():
                title = TITLES.get(key) or BY_KEY.get(key, {}).get('label') or key
                if isinstance(value, bool) and isinstance(main_value, bool):
                    title += f" = {'on' if value else 'off'} (main settings: {'on' if main_value else 'off'})"
                parts.append(title)
            print(f'[PROFILES] {profile} has settings of its own: ' + '; '.join(parts))
        except Exception as e:
            print(f'[PROFILES] Could not compare the settings of {profile}: {e.__class__.__name__}: {e}')

    def ensure_profile_config(self, profile):
        name = profile
        path = self._profile_path(name)
        if not os.path.exists(path):
            self.save(_profile_defaults(), name)
            return None
