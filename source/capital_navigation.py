"""Locate Clan Capital navigation controls in the current Android frame.

Coordinates use the app's existing 1600x900 capture contract. OCR is optional;
existing templates and the old district positions remain fallbacks.
"""
import re
import subprocess
import cv2

MAP_REGION = (180, 130, 1420, 880)
PANEL_BUTTON_REGION = (360, 640, 1450, 885)
CONFIRM_BUTTON_REGION = (950, 360, 1530, 650)


def _words(screen, region):
    from upgrade_ocr import locate_tesseract, word_lines
    from utils.runtime_paths import resolve_resource_path
    runtime = resolve_resource_path('Tools').parent
    executable = locate_tesseract(runtime)
    if executable is None:
        return []
    x1, y1, x2, y2 = region
    roi = screen[y1:y2, x1:x2]
    # Upscale text, retaining a defined conversion back to Android coordinates.
    roi = cv2.resize(roi, None, fx=2, fy=2, interpolation=cv2.INTER_CUBIC)
    try:
        return word_lines(roi, executable)
    except (OSError, subprocess.SubprocessError, ValueError, cv2.error):
        return []


def _bounds(word, region):
    x1, y1, _x2, _y2 = region
    return (x1 + int(word['left']) // 2, y1 + int(word['top']) // 2,
            max(1, int(word['width']) // 2), max(1, int(word['height']) // 2))


def district_candidates(screen):
    """Current map labels with readable damage below 100%; bottom labels first."""
    candidates = []
    for line in _words(screen, MAP_REGION):
        for index, word in enumerate(line):
            text = word['text'].strip()
            selected = [word]
            if index + 1 < len(line) and line[index + 1]['text'].strip() == '%':
                text += '%'
                selected.append(line[index + 1])
            match = re.fullmatch(r'(\d{1,3})\s*%', text)
            if not match or min(float(w['conf']) for w in selected) < 70:
                continue
            number = match.group(1)
            # Truncated 100% must never become a fresh 0% district.
            if len(number) > 1 and number.startswith('0'):
                continue
            percent = int(number)
            if percent >= 100:
                continue
            boxes = [_bounds(w, MAP_REGION) for w in selected]
            left = min(x for x, y, w, h in boxes)
            right = max(x + w for x, y, w, h in boxes)
            bottom = max(y + h for x, y, w, h in boxes)
            point = ((left + right) // 2, min(875, bottom + 30))
            if not any(abs(point[0] - x) < 55 and abs(point[1] - y) < 55 for x, y in candidates):
                candidates.append(point)
    return sorted(candidates, key=lambda p: -p[1])


def _enabled_colour(screen, box, confirm):
    x, y, w, h = box
    crop = screen[max(0, y):y+h, max(0, x):x+w]
    if not crop.size:
        return False
    hsv = cv2.cvtColor(crop, cv2.COLOR_BGR2HSV)
    hue, sat, value = hsv[..., 0], hsv[..., 1], hsv[..., 2]
    colour = ((hue >= 30) & (hue <= 100)) if confirm else ((hue < 12) | (hue > 170))
    return float((colour & (sat > 90) & (value > 90)).mean()) > .25


def find_attack_button(screen, templates, confirm=False):
    """A matching Attack label plus enabled colour at its actual position.

    Grey buttons and unrelated coloured panels are never enough evidence to tap.
    """
    region = CONFIRM_BUTTON_REGION if confirm else PANEL_BUTTON_REGION
    key = 'capital_attack_confirm' if confirm else 'capital_attack_grey'
    entry = templates.get(key)
    x1, y1, x2, y2 = region
    gray = cv2.cvtColor(screen[y1:y2, x1:x2], cv2.COLOR_BGR2GRAY)
    if entry is not None:
        original = entry['img']
        if original.ndim == 3:
            original = cv2.cvtColor(original, cv2.COLOR_BGR2GRAY)
        for scale in (1.0, .8, 1.2):
            template = original if scale == 1 else cv2.resize(original, None, fx=scale, fy=scale)
            h, w = template.shape[:2]
            if h > gray.shape[0] or w > gray.shape[1]:
                continue
            scores = cv2.matchTemplate(gray, template, cv2.TM_CCOEFF_NORMED)
            for _ in range(5):
                _mn, score, _ml, (x, y) = cv2.minMaxLoc(scores)
                if score < .65:
                    break
                box = (x1+x, y1+y, w, h)
                if _enabled_colour(screen, box, confirm):
                    return box[0]+w//2, box[1]+h//2
                cv2.rectangle(scores, (max(0,x-w//2),max(0,y-h//2)), (x+w//2,y+h//2), -1, -1)
    for line in _words(screen, region):
        # Do not accept phrases such as Attack Log / Attack History.
        if len(line) != 1:
            continue
        word = line[0]
        if word['text'].strip().lower() != 'attack' or float(word['conf']) < 75:
            continue
        x,y,w,h = _bounds(word, region)
        box = (max(x1,x-20), max(y1,y-15), w+40, h+30)
        if _enabled_colour(screen, box, confirm):
            return x+w//2,y+h//2
    return None
