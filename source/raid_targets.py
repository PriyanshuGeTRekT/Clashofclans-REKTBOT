"""Rank visible building candidates on a 1600x900 raid map. No per-building templates."""
import cv2
import numpy as np


FOREST_SHARE = .11          # measured on a raid picture: buildings 0.02-0.08, the woods 0.14-0.23


def buildings(screen):
    if screen.shape[:2] != (900, 1600):
        return []
    # Keep the HUD, card bar, outer forest and battle controls out of the scan.
    area = screen[110:665, 215:1385]
    h, s, v = cv2.split(cv2.cvtColor(area, cv2.COLOR_BGR2HSV))
    edges = cv2.Canny(cv2.cvtColor(area, cv2.COLOR_BGR2GRAY), 60, 145)

    def density(mask):
        return cv2.blur(mask.astype(np.float32), (69, 53))

    # Look for compact, high-contrast structures. Ignore low-detail ground,
    # broad patches of grass/water and long walls with no dark interior.
    detail = density(edges != 0)
    shade = density(v < 97)
    trim = density((v > 175) & ((s < 84) | ((h < 25) & (s > 135))))
    terrain = density((h >= 33) & (h <= 115) & (s > 85))
    score = detail + np.minimum(trim, .22) + np.minimum(shade, .2) - terrain * .26
    score[(detail < .105) | (trim < .047) | (shade < .10) | (terrain > .55)] = 0
    score[:28] = score[-28:] = 0
    score[:, :35] = score[:, -35:] = 0
    points = []
    for _ in range(32):
        _, weight, _, (x, y) = cv2.minMaxLoc(score)
        if weight < .42:
            break
        if not _in_forest(screen, x + 215, y + 110):
            points.append((x + 215, y + 110, weight))
        cv2.ellipse(score, (x, y), (85, 64), 0, 0, 360, 0, -1)
    return points


def _in_forest(screen, x, y):
    """The woods and cliffs around the district are as busy as buildings, but dark green all around."""
    part = screen[max(0, y - 80):y + 80, max(0, x - 110):x + 110]
    h, s, v = cv2.split(cv2.cvtColor(part, cv2.COLOR_BGR2HSV))
    return float(((h >= 30) & (h <= 90) & (s > 70) & (v < 120)).mean()) > FOREST_SHARE


def distance(a, b):
    return ((a[0] - b[0]) ** 2 + ((a[1] - b[1]) * 1.4) ** 2) ** .5


def target(points, kind, used=()):
    """Frost covers a cluster. Graveyard favours one strong candidate."""
    available = [p for p in points if all(distance(p, q) > 120 for q in used)]
    if not available:
        return None

    def priority(p):
        if kind == 'graveyard':
            return p[2]
        return sum(q[2] for q in available if distance(p, q) <= 142), p[2]

    return max(available, key=priority)[:2]


def spell_slots(cfg, count):
    slots = {}
    for kind in ('frost', 'graveyard'):
        index = int(cfg.get('CAPITAL_' + kind.upper() + '_SLOT') or 0) - 1
        if 0 <= index < count:
            slots.setdefault(index, kind)
    return slots
