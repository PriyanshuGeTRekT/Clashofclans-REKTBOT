"""Read the live Home Village battle speed button. Never toggle an active 4x."""
import time

import cv2
import numpy as np


def _tile(frame, location):
    x, y, width, height = location
    crop = frame[y:y+height, x:x+width]
    if crop.shape[:2] != (height, width):
        return None
    return cv2.resize(crop, (97, 103), interpolation=cv2.INTER_LINEAR)


def find_one(frame, template):
    """Find a green rounded button, then verify the 1x glyph at its actual scale."""
    if template is None or frame.ndim != 3:
        return None
    h, w = frame.shape[:2]
    x0, y0 = int(w * .60), int(h * .30)
    band = frame[y0:int(h * .83), x0:]
    if not band.size:
        return None
    mask = cv2.inRange(cv2.cvtColor(band, cv2.COLOR_BGR2HSV), (28, 70, 145), (55, 255, 255))
    contours = cv2.findContours(mask, cv2.RETR_LIST, cv2.CHAIN_APPROX_SIMPLE)[0]
    best, location = .78, None
    reference = cv2.resize(template, (97, 103))
    if reference.ndim == 3:
        reference = cv2.cvtColor(reference, cv2.COLOR_BGR2GRAY)
    for contour in contours:
        x, y, width, height = cv2.boundingRect(contour)
        if not .04*w <= width <= .087*w or not .85 <= height / width <= 1.15:
            continue
        if cv2.contourArea(contour) < .72 * height * width:
            continue
        rect = (x0+x, y0+y-round(height*.02), width, round(height*1.06))
        tile = _tile(frame, rect)
        if tile is None:
            continue
        # Allow a few pixels of variation in the frame, compare the printed digits.
        gray = cv2.cvtColor(tile, cv2.COLOR_BGR2GRAY)
        score = cv2.minMaxLoc(cv2.matchTemplate(gray[21:77, 16:81], reference[25:73, 20:77],
                                                cv2.TM_CCOEFF_NORMED))[1]
        if score > best:
            best, location = score, rect
    return location


def shows_four(frame, location):
    """4x has a grey face and two wide white glyphs. The 1 is much narrower."""
    tile = _tile(frame, location)
    if tile is None:
        return False
    _, sat, value = cv2.split(cv2.cvtColor(tile, cv2.COLOR_BGR2HSV))
    if ((sat < 36) & (value >= 105)).mean() < .65:
        return False
    white = np.uint8((sat < 45) & (value >= 228))
    boxes = [cv2.boundingRect(c) for c in cv2.findContours(white, cv2.RETR_EXTERNAL,
                                                           cv2.CHAIN_APPROX_SIMPLE)[0]]
    four = any(16 <= x <= 26 and 26 <= y <= 37 and 21 <= w <= 32 and 22 <= h <= 35
               for x, y, w, h in boxes)
    cross = any(45 <= x <= 55 and 32 <= y <= 42 and 20 <= w <= 30 and 19 <= h <= 31
                for x, y, w, h in boxes)
    return four and cross


class BattleSpeed:
    def __init__(self):
        self.position = None
        self.confirmed = False
        self.next_check = 0
        self.attempts = 0

    def check(self, vision, frame, tap):
        if self.confirmed or time.monotonic() < self.next_check:
            return
        if self.position and shows_four(frame, self.position):
            self.confirmed = True
            print('[BATTLE] 4x confirmed')
            return
        entry = (getattr(vision, 'templates', {}) or {}).get('fastforward')
        if not entry or self.attempts >= 4:
            return
        location = find_one(frame, entry['img'])
        if not location:
            return
        from attack import cards
        if not cards._ready(vision, frame):
            return
        self.position = location
        x, y, w, h = location
        tap(x + w//2, y + h//2)
        self.attempts += 1
        self.next_check = time.monotonic() + 1.0
        print(f'[BATTLE] 1x visible, requested 4x (attempt {self.attempts})')
