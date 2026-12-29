"""Buying with Raid Medals (issue 28), against a small shop that reacts to taps like the game."""
import contextlib
import io
import os
from pathlib import Path
import sys
import unittest
from unittest import mock

ROOT = Path(__file__).resolve().parents[1]
sys.path[:0] = [str(ROOT / 'source'), str(ROOT / 'source' / 'ui')]
os.environ['APP_LAUNCH_DIR'] = str(ROOT / 'runtime')
os.chdir(ROOT / 'runtime')

import cv2                                                                      # noqa: E402
import numpy as np                                                              # noqa: E402

import trader                                                                   # noqa: E402
from smart import upgrade_names                                                 # noqa: E402

with contextlib.redirect_stdout(io.StringIO()):
    from vision import Vision
    VISION = Vision()
NAMES = upgrade_names.names('RAID_MEDALS_PICK')
SHOP = (('Starry Ore', 2, 350), ('Glowy Ore', 2, 300), ('Shiny Ore', 2, 350), ('Gold', 1, 200), ('Elixir', 1, 200),
        ('Dark Elixir', 1, 200), ('Builder Gold', 1, 165), ('Builder Elixir', 1, 165), ('Clock Tower Potion', 3, 100),
        ('Builder Star Jar', 3, 150), ('Power Potion', 3, 150), ('Hero Potion', 3, 150), ('Resource Potion', 3, 115),
        ('Research Potion', 0, 200), ('Pet Potion', 3, 200), ('Wall Ring', 3, 225))
ROW = 386


def template(key):
    return VISION.templates[key]['img']


def color(key):
    folder = ROOT / 'runtime' / 'templates' / 'trader'
    return cv2.imread(str(folder / f'{key}.png'))


def number(value, ink=(255, 255, 255), back=(150, 180, 205), height=22):
    """The digits the bot knows, as the shop draws them."""
    glyphs = []
    for d in str(value):
        sample = next(s for s in VISION.DIGIT_UI[d] if s.shape[0] >= 35)
        width = max(8, round(sample.shape[1] * height / sample.shape[0]))
        glyphs += [cv2.resize(sample, (width, height), interpolation=cv2.INTER_AREA), np.zeros((height, 3), np.uint8)]
    mask = cv2.hconcat(glyphs)
    out = np.empty(mask.shape + (3,), np.uint8)
    out[:] = back
    out[mask > 110] = ink
    return out


def paste(img, part, x, y):
    h, w = img.shape[:2]
    y1, y2, x1, x2 = max(0, y), min(h, y + part.shape[0]), max(0, x), min(w, x + part.shape[1])
    if y2 > y1 and x2 > x1:
        img[y1:y2, x1:x2] = part[y1 - y:y2 - y, x1 - x:x2 - x]


class Shop:
    """The Trader's window. `asks`: a tap on a card opens a question with a green button."""

    def __init__(self, medals=1473, asks=True, tab='raid', grey=(), stock=(), question_price=0, refuses=()):
        self.medals, self.asks, self.tab, self.grey = medals, asks, tab, set(grey)
        self.items = [[n, dict(stock).get(n, left), price] for n, left, price in SHOP]
        self.open, self.scroll, self.question, self.coin = True, 0, None, 'trader_medal'
        self.question_price, self.refuses, self.bought, self.taps = question_price, set(refuses), [], []

    def card(self, i):
        name, left, price = self.items[i]
        card = np.empty((330, 266, 3), np.uint8)
        card[:] = (205, 205, 205) if name in self.grey else (175, 200, 220)
        paste(card, color(trader.key_of(name)), *trader.NAME_AT)
        poor = price > self.medals
        digits = number(price, (125, 135, 245) if poor else (255, 255, 255), tuple(int(v) for v in card[200, 200]))
        paste(card, digits, 168 - digits.shape[1], 276)
        paste(card, color('trader_medal'), 172, 264)
        if not left:
            card[160:235] = (15, 90, 165)
        return card

    def grab(self):
        s = np.full((900, 1600, 3), 60, np.uint8)
        if not self.open:
            return s
        s[60:865, 170:1425] = (95, 100, 110)
        paste(s, color('trader_title'), 826, 68)
        shown = np.full((3000, 1600, 3), 230, np.uint8)
        if self.tab == 'raid':
            for i in range(len(self.items)):
                paste(shown, self.card(i), trader.CARDS_X[i % 3], 27 + ROW * (i // 3))
        s[137:848, 440:1415] = shown[self.scroll:self.scroll + 711, 440:1415]
        tab = color('trader_tab')
        if self.tab == 'raid':
            s[270:340, 170:440] = tab[2, 2]
            paste(s, tab, 215, 283)
        else:                                                   # white words on the brown side of the window
            words = tab.min(axis=2) > 170
            s[283:317, 215:385][words] = 255
            s[283:317, 215:385][(tab.max(axis=2) < 70)] = 20
        s[798:838, 190:372] = (50, 55, 60)
        digits = number(self.medals, back=(50, 55, 60))
        paste(s, digits, 270 - digits.shape[1] // 2, 808)
        if self.question is not None:
            s = (s * 0.55).astype(np.uint8)                     # the shop behind it is dimmed
            s[215:680, 412:1184] = (220, 230, 230)
            s[215:330, 412:1184] = (80, 82, 95)
            paste(s, color('trader_question'), 682, 250)
            s[506:637, 648:947] = (45, 205, 130)
            s[514:570, 663:932] = (137, 230, 184)               # the light stripe
            digits = number(self.question_price or self.items[self.question][2], back=(45, 205, 130), height=44)
            digits[digits.max(axis=2) < 240] = (45, 205, 130)
            paste(s, digits, 816 - digits.shape[1], 545)
            medal = cv2.resize(color(self.coin), None, fx=1.6, fy=1.6, interpolation=cv2.INTER_CUBIC)
            paste(s, medal[14:72, 14:70], 834, 540)
        return s

    def buy(self, i):
        name, left, price = self.items[i]
        if left and self.medals >= price and name not in self.refuses:
            self.items[i][1] -= 1
            self.medals -= price
            self.bought.append(name)

    def tap(self, x, y):
        self.taps.append((x, y))
        if self.question is not None:
            if 648 < x < 947 and 506 < y < 637:
                self.buy(self.question)
                self.question = None
            elif abs(x - 1126) < 35 and abs(y - 272) < 35:
                self.question = None
        elif abs(x - 1385) < 30 and abs(y - 95) < 30:
            self.open = False
        elif self.open and x < 440 and 270 < y < 340:
            self.tab = 'raid'
        elif self.open and self.tab == 'raid' and 137 < y < 848:
            for i in range(len(self.items)):
                left, top = trader.CARDS_X[i % 3], 137 + 27 + ROW * (i // 3) - self.scroll
                if left < x < left + 266 and top < y < top + 330 and self.items[i][1]:
                    if self.asks:
                        self.question = i
                    else:
                        self.buy(i)

    def swipe(self, x1, y1, x2, y2, duration=0):
        self.scroll = max(0, min(27 + ROW * 6 - 711, self.scroll + y1 - y2))


class TraderTest(unittest.TestCase):
    def visit(self, shop, pick, keep=0):
        vision, said, now = mock.Mock(wraps=VISION), io.StringIO(), [0.0]
        vision.templates = VISION.templates
        vision.grab = shop.grab
        clock = mock.Mock(time=lambda: now[0], sleep=lambda s: now.__setitem__(0, now[0] + s), strftime=lambda f: 'x')
        with mock.patch.object(trader, 'tap', shop.tap), mock.patch.object(trader, 'swipe', shop.swipe), \
                mock.patch.object(trader, 'time', clock), mock.patch.object(trader, '_save', return_value='x'), \
                mock.patch.object(trader, 'find_tent', return_value=[(300, 170)]), \
                mock.patch.dict(trader._state), contextlib.redirect_stdout(said):
            cfg = {'RAID_MEDALS_BUY': True, 'RAID_MEDALS_PICK': pick, 'RAID_MEDALS_KEEP': keep}
            count = trader.run(vision, cfg)
        self.assertEqual(count, len(shop.bought), said.getvalue())
        self.assertFalse(shop.open, 'the shop stayed open')
        return shop.bought, said.getvalue()

    def test_every_offer_is_read(self):
        shop, found = Shop(medals=5000), {}
        for shop.scroll in (0, 280, 560, 840, 1120, 1400, 1632):
            for card in trader.cards(VISION, shop.grab(), NAMES):
                self.assertEqual(found.setdefault(card['name'], card['price']), card['price'])
                self.assertEqual(card['sold_out'], card['name'] == 'Research Potion', card)
                self.assertTrue(card['medal'] and not card['red'] and not card['grey'], card)
        self.assertEqual(found, {n: p for n, _l, p in SHOP})

    def test_buys_until_the_medals_run_out(self):
        for asks in (True, False):
            bought, _said = self.visit(Shop(asks=asks), 'Starry Ore, Glowy Ore, Shiny Ore')
            self.assertEqual(bought, ['Starry Ore', 'Starry Ore', 'Glowy Ore', 'Glowy Ore'])

    def test_buys_in_the_order_of_the_shop(self):
        bought, said = self.visit(Shop(medals=5000), 'Hero Potion, Clock Tower Potion, Builder Elixir, Shiny Ore, Starry Ore')
        self.assertEqual(bought, ['Starry Ore'] * 2 + ['Shiny Ore'] * 2 + ['Builder Elixir'] +
                         ['Clock Tower Potion'] * 3 + ['Hero Potion'] * 3, said)

    def test_keeps_the_medals_you_want_to_keep(self):
        shop = Shop()
        bought, said = self.visit(shop, 'Starry Ore, Glowy Ore', keep=800)
        self.assertEqual((bought, shop.medals), (['Starry Ore', 'Glowy Ore'], 823), said)

    def test_scrolls_to_what_is_further_down_and_buys_nothing_else(self):
        bought, said = self.visit(Shop(medals=5000), 'Wall Ring, pet potion')
        self.assertEqual(sorted(bought), ['Pet Potion'] * 3 + ['Wall Ring'] * 3, said)

    def test_leaves_sold_out_grey_and_too_dear_alone(self):
        shop = Shop(medals=180, grey=('Gold', 'Builder Gold'), stock={'Clock Tower Potion': 0})
        bought, said = self.visit(shop, 'Gold, Builder Gold, Clock Tower Potion, Research Potion, Hero Potion, Pet Potion')
        self.assertEqual(bought, ['Hero Potion'], said)

    def test_a_question_with_another_price_is_not_answered(self):
        shop = Shop(question_price=475)
        bought, said = self.visit(shop, 'Starry Ore, Glowy Ore')
        self.assertEqual(bought, [])
        self.assertIn('stopping', said)

    def test_a_button_without_the_medal_is_not_pressed(self):
        shop = Shop()
        shop.coin = 'trader_barrel_1'
        bought, said = self.visit(shop, 'Starry Ore')
        self.assertEqual(bought, [])
        self.assertIn('stopping', said)
        self.assertFalse([t for t in shop.taps if 648 < t[0] < 947 and 506 < t[1] < 637])

    def test_stops_when_a_purchase_changes_nothing(self):
        bought, said = self.visit(Shop(refuses=('Starry Ore',)), 'Starry Ore, Glowy Ore')
        self.assertEqual(bought, [])
        self.assertIn('did not go down', said)

    def test_opens_the_raid_medals_tab_first(self):
        bought, said = self.visit(Shop(tab='event', medals=400), 'Starry Ore')
        self.assertEqual(bought, ['Starry Ore'], said)

    def test_nothing_ticked_and_unknown_names_buy_nothing(self):
        self.assertEqual(trader.wanted({'RAID_MEDALS_PICK': ''}), [])
        self.assertEqual(trader.wanted({'RAID_MEDALS_PICK': 'Clan House Roof, shiny ore'}), ['Shiny Ore'])
        with mock.patch.dict(trader._state):
            self.assertFalse(trader.due({'RAID_MEDALS_BUY': True, 'RAID_MEDALS_PICK': ''}))
            self.assertFalse(trader.due({'RAID_MEDALS_PICK': 'Shiny Ore'}))
            self.assertTrue(trader.due({'RAID_MEDALS_BUY': True, 'RAID_MEDALS_PICK': 'Shiny Ore'}))

    def test_finds_the_tent_or_the_barrel(self):
        for key, (dx, dy) in trader.LANDMARKS:
            screen = np.random.default_rng(1).integers(60, 120, (900, 1600, 3), np.uint8)
            part = color(key)
            paste(screen, part, 300, 250)
            (x, y), = trader.find_tent(VISION, screen)
            self.assertLess(abs(x - (300 + part.shape[1] / 2 + dx)) + abs(y - (250 + part.shape[0] / 2 + dy)), 5, key)
        self.assertEqual(trader.find_tent(VISION, np.full((900, 1600, 3), 90, np.uint8)), [])


if __name__ == '__main__':
    unittest.main()
