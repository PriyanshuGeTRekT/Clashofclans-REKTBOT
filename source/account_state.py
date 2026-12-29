"""Timers and counters that every account has for itself.

FIX (29 Dec 2026, issue 20 "still not all being removed"): collecting, donating, obstacles, the Helper Hut, super
troops, event rewards, ranked, raids and the Builder Base visits each kept one timer for the whole bot. With several
accounts the first one that was due did the work, and the others were skipped until the time was up again.
"""
import sys


def account():
    """The account being played, None with a single one."""
    main = sys.modules.get('main')
    names, index = getattr(main, 'active_profiles', None), getattr(main, 'current_profile_index', 0)
    try:
        return names[index] if names and 0 <= index < len(names) else None
    except TypeError:
        return None


class AccountState(dict):
    """A dict whose keys in `own` hold a value per account. What an account has not set yet is the value given
    at the start."""

    def __init__(self, values, own=('next_run',)):
        super().__init__(values)
        self.own = frozenset(own)

    def _key(self, key):
        name = account() if key in self.own else None
        return key if name is None else (key, name)

    def __getitem__(self, key):
        full = self._key(key)
        return super().__getitem__(full if super().__contains__(full) else key)

    def __setitem__(self, key, value):
        super().__setitem__(self._key(key), value)

    def get(self, key, default=None):
        try:
            return self[key]
        except KeyError:
            return default
