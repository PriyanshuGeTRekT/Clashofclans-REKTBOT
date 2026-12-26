"""Optional per-profile Home Village / Builder Base rotation (issue 44)."""
from contextlib import contextmanager
import time


def enabled(cfg):
    return bool(cfg.get('BB_ROTATE') and cfg.get('BB_ATTACKS_ENABLED')
                and not cfg.get('BB_ONLY') and not cfg.get('DONATE_ONLY')
                and not (cfg.get('CLAN_GAMES') and cfg.get('CG_ONLY')))


def _minutes(cfg, key):
    try:
        return min(1440, max(1, int(cfg.get(key, 15))))
    except (ValueError, TypeError):
        return 15


class Rotation:
    def __init__(self, cfg):
        self.home_seconds = 60 * _minutes(cfg, 'BB_HOME_MINUTES')
        self.builder_seconds = 60 * _minutes(cfg, 'BB_VISIT_MINUTES')
        self.limits = (int(cfg.get('BB_GOLD_CAP') or 0), int(cfg.get('BB_ELIXIR_CAP') or 0))
        self.restart_home()

    def restart_home(self):
        self.home_until = time.monotonic() + self.home_seconds

    @contextmanager
    def capital_visit(self):
        start = time.monotonic()
        try:
            yield
        finally:
            self.home_until += time.monotonic() - start

    def home_full(self, vision):
        full = vision.is_loot_full()
        return bool(full and full.get('gold') and full.get('elixir') and full.get('dark', True))

    def home_due(self):
        return time.monotonic() >= self.home_until

    def start_builder(self):
        self.builder_until = time.monotonic() + self.builder_seconds

    def builder_due(self):
        return time.monotonic() >= self.builder_until

    def builder_full(self, vision):
        if not any(self.limits):
            return False
        # Builder Base bars don't use the home fill colours. As with BB walls,
        # compare the counters with the capacities entered for this profile.
        amounts = vision.read_loot()
        if not amounts or len(amounts) != 2:
            return False
        return all(limit == 0 or (value is not None and value >= limit)
                   for value, limit in zip(amounts, self.limits))
