"""Read intact, unraised card frames even when the portrait is new or obscured.

Cards share a coloured bottom bevel, black shadow and horizontal header.
Use these together: isolated colour, map text or the level badge is not a card.
Coordinates in the rest of the bot refer to the template centre relative to
the left of TROOP_BAR_REGION, including the count OCR calibration.
"""
from dataclasses import dataclass

import cv2
import numpy as np

import fixed_points as fp


@dataclass(frozen=True)
class Slot:
    x: int
    y: int
    kind: str
    scale: float

    @property
    def pos(self):
        return self.x - fp.TROOP_BAR_REGION[0], self.y


def _other_live_header(header):
    """Event troops come with headers of their own (the Cookie P.E.K.K.A's is silver). Any plain, bright
    header counts as a troop, unless it has a spell's, a hero's or a siege machine's colour. A card that is
    used up has a dark grey one."""
    h, s, v = (c.reshape(-1).astype(int) for c in cv2.split(header))
    if np.median(v) < 185:
        return False
    if np.median(s) < 60:                                    # silver or white
        return bool(((s < 75) & (v > 175)).mean() > .6)
    hue = int(np.median(h))
    if 86 <= hue <= 99 or 113 <= hue <= 140:
        return False
    near = np.minimum(np.abs(h - hue), 180 - np.abs(h - hue)) <= 6
    return bool((near & (s > 60) & (v > 150)).mean() > .6)


def slots(frame):
    if frame is None or frame.shape[:2] != (900, 1600):
        return []
    strip = frame[730:900]
    hsv = cv2.cvtColor(strip, cv2.COLOR_BGR2HSV)
    # Include selected cards with a white frame. Resolve duplicates by width.
    result = []
    for bottom in (889, 888, 890, 891, 887, 892):
        edge = bottom - 730
        light = hsv[edge-4, :, 2].astype(int)
        mask = ((light > 80) & (hsv[edge-4, :, 1] > 65)
                & (hsv[edge, :, 2] < 70) & (light - hsv[edge, :, 2] > 48))
        mask = cv2.morphologyEx(mask[None, :].astype(np.uint8), cv2.MORPH_CLOSE,
                                np.ones((1, 5), np.uint8))[0]
        bounds = np.flatnonzero(np.diff(np.r_[0, mask, 0]))
        for left, right in bounds.reshape(-1, 2):
            width = right - left
            if not 65 <= width <= 114:
                continue
            x = int((left + right) // 2)
            if any(abs(c.x - x) < 65 for c in result):
                continue
            for scale in ((1., .8) if width >= 86 else (.8, 1.)):
                half = round(43 * scale)
                top = edge - round(146 * scale)
                header = hsv[top+2:top+6, x-half:x+half]
                if not header.size or x < half or x+half > 1600:
                    continue
                # A deployed hero's card has no horizontal border here.
                if (hsv[top-2:top+1, x-half:x+half, 2] < 85).mean(axis=1).max() < .68:
                    continue
                h, s, v = cv2.split(header)
                purple = (h >= 117) & (h <= 139)
                cyan = (h >= 88) & (h <= 99)
                kind = None
                if (purple & (v < 176) & (s > 175)).mean() > .50:
                    if (hsv[top-2:top+1, x-half:x+half, 2] < 68).mean(axis=1).max() < .60:
                        continue
                    kind = 'hero'
                elif (cyan & (v > 130) & (s > 100)).mean() > .65:
                    kind = 'siege'
                else:
                    # Count digits must be distinct from the illustration.
                    label = hsv[top+3:top+round(29*scale), x:x+round(52*scale)]
                    white = (label[..., 1] < 55) & (label[..., 2] > 208)
                    if (white.sum(axis=0) >= 3).sum() < 12*scale:
                        continue
                    if (purple & (v > 180) & (s > 95)).mean() > .48:
                        kind = 'spell'
                    elif (((h >= 100) & (h <= 112) | (h >= 172) | (h <= 6) |
                           ((h >= 53) & (h <= 70))) & (s > 100) & (v > 130)).mean() > .48:
                        kind = 'troop'
                    elif _other_live_header(header):
                        kind = 'troop'
                if kind:
                    result.append(Slot(x, bottom - round(78 * scale), kind, scale))
                    break
    return sorted(result, key=lambda c: c.x)


def supplement(found, matches, scores, visible):
    """Keep template names, fill missing heroes and reject weak siege hits on other cards."""
    for slot in visible:
        x, y = slot.pos
        nearby = [name for name, pos in found.items() if abs(x - pos[0]) < 54]
        for name in list(nearby):
            if name.startswith('siege_') and slot.kind != 'siege':
                for d in (found, matches, scores):
                    d.pop(name, None)
                nearby.remove(name)
        if not nearby and slot.kind == 'hero':
            name = f'hero_unknown_{slot.x}'
            found[name] = (x, y)
            matches[name] = [(x, y)]
            scores[name] = 0.
        elif slot.kind == 'siege' and not any(n.startswith('siege_') for n in found):
            found['siege_unknown'] = (x, y)
            matches['siege_unknown'] = [(x, y)]
            scores['siege_unknown'] = 0.


def read_stack(vision, frame, slot):
    """Unclear digits on a verified live card: try one unit, then re-read."""
    x, y = slot.pos
    for offset in (0, -4, 4):
        n = vision.read_troop_count((x+offset, y), frame)
        if n and 0 < n <= 300:
            return int(n)
    return 1
