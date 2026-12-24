# attack/waves.py - "Deploy in waves" for 50% Loot Maxxing (WAVES_ENABLED, off by default).
#
# NEW (24 Dec, idea and first version from a contributor). The troops go in as two to four waves with a
# pause in between instead of all at once, and a share of them can be kept for the end of the attack.
# Every wave covers the whole path round the three sides, so the later ones follow the first.
import time


def options(cfg):
    """The settings, or None when the troops go in all at once as before."""
    if not cfg.get('WAVES_ENABLED', False):
        return None

    def number(key, default, low, high):
        try:
            return min(high, max(low, int(cfg.get(key, default))))
        except (TypeError, ValueError, OverflowError):
            return default

    return {'waves': number('WAVES_COUNT', 2, 2, 4), 'pause': number('WAVES_PAUSE', 4, 1, 10),
            'keep': number('WAVES_KEEP', 0, 0, 30), 'main_first': cfg.get('WAVES_ORDER', 'main') != 'others'}


def plan(groups, opts, main=None):
    """groups: [(name, card position, [points])]. Returns (waves, kept back); every point is in exactly one
    of them, and at least one troop of every card goes in with the first wave."""
    groups = [g for g in groups if g[2]]
    groups.sort(key=lambda g: (g[0] == main) != opts['main_first'])       # a stable sort: the rest keeps its order
    waves, kept = [[] for _ in range(opts['waves'])], []
    for name, card, points in groups:
        n = len(points)
        held = min(n - 1, n * opts['keep'] // 100)
        # the ones kept back are taken from all along the path, not from its end
        back = {(2 * i + 1) * n // (2 * held) for i in range(held)} if held else set()
        now = [p for i, p in enumerate(points) if i not in back]
        for w in range(opts['waves']):
            if now[w::opts['waves']]:
                waves[w].append((name, card, now[w::opts['waves']]))
        if back:
            kept.append((name, card, [points[i] for i in sorted(back)]))
    return [w for w in waves if w], kept


def wait(seconds):
    """A pause during which Stop works at once."""
    from adb import check_stop
    end = time.time() + seconds
    while True:
        check_stop()
        left = end - time.time()
        if left <= 0:
            return
        time.sleep(min(0.25, left))
