"""Experimental level labels at an already detected Town Hall location.

Only logs candidates: it never changes targeting, search filters or learning.
Transparent artwork is masked, and variants are grouped by level before the
ambiguity check. Reference availability is not proof of field accuracy.
"""
from dataclasses import dataclass
import json
from pathlib import Path
import cv2
import numpy as np

MIN_SCORE = .62
MIN_MARGIN = .10
HEIGHTS = (75, 85, 95, 105, 115, 125, 135)


@dataclass(frozen=True)
class LevelResult:
    level: object
    best_level: int
    score: float
    margin: float
    variant: str


class TownHallLevels:
    def __init__(self, folder):
        self.references = []
        folder = Path(folder).resolve()
        manifest_path = folder / 'manifest.json'
        if manifest_path.is_file():
            images = json.loads(manifest_path.read_text(encoding='utf-8'))['images']
        else:
            # Reuse the artwork already bundled with the statistics UI. No
            # developer-only references directory or new asset download is needed.
            images = [dict(level=level, file=f'th{level:02}.png') for level in range(1, 20)]
        for item in images:
            level = int(item['level'])
            path = (folder / item['file']).resolve()
            if not 1 <= level <= 19 or not path.is_relative_to(folder):
                continue
            image = cv2.imdecode(np.fromfile(str(path), dtype=np.uint8), cv2.IMREAD_UNCHANGED)
            if image is None or image.ndim != 3 or image.shape[2] != 4:
                continue
            variants = []
            for height in HEIGHTS:
                width = round(image.shape[1] * height / image.shape[0])
                resized = cv2.resize(image, (width, height), interpolation=cv2.INTER_AREA)
                mask = np.uint8(resized[:, :, 3] > 200) * 255
                mask = cv2.erode(mask, np.ones((3, 3), dtype=np.uint8))
                if np.count_nonzero(mask) < 100:
                    continue
                variants.append((np.ascontiguousarray(resized[:, :, :3]), mask))
            self.references.append((level, str(item.get('variant', 'standard')), variants))
        if not self.references:
            raise ValueError('No usable Town Hall references')

    def classify(self, screen, position):
        if screen is None or screen.ndim != 3 or screen.shape[2] != 3:
            return None
        x, y = map(int, position)
        x1, y1 = max(0, x - 100), max(0, y - 105)
        x2, y2 = min(screen.shape[1], x + 100), min(screen.shape[0], y + 70)
        roi = screen[y1:y2, x1:x2]
        if not roi.size or roi.std() < 1:
            return None
        by_level = {}
        for level, name, variants in self.references:
            best = -1.0
            for template, mask in variants:
                height, width = template.shape[:2]
                if height > roi.shape[0] or width > roi.shape[1]:
                    continue
                scores = cv2.matchTemplate(roi, template, cv2.TM_CCOEFF_NORMED, mask=mask)
                scores[~np.isfinite(scores)] = -1
                # Do not label a neighboring building just because its art fits.
                ys, xs = np.ogrid[:scores.shape[0], :scores.shape[1]]
                nearby = ((xs+x1+width//2-x)**2 + (ys+y1+height//2-y)**2) <= 35**2
                scores[~nearby] = -1
                _, score, _, _ = cv2.minMaxLoc(scores)
                best = max(best, float(score))
            previous = by_level.get(level, (-1, ''))
            if best > previous[0]:
                by_level[level] = (best, name)
        if len(by_level) < 2:
            return None
        ranked = sorted(by_level.items(), key=lambda item: item[1][0], reverse=True)
        level, (score, variant) = ranked[0]
        margin = score - ranked[1][1][0]
        accepted = score >= MIN_SCORE and margin >= MIN_MARGIN
        return LevelResult(level if accepted else None, level, score, margin, variant)
