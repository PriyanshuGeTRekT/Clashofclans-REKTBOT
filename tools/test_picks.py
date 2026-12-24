"""Quick checks for the upgrade lists, the wall level reader and the troop waves. No game needed:

    python tools/test_picks.py
"""
import os
import sys
import unittest

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
sys.path[:0] = [os.path.join(ROOT, 'source'), os.path.join(ROOT, 'source', 'ui')]

from attack import waves                      # noqa: E402
from smart import upgrade_names as names      # noqa: E402

# what Tesseract really made of the rows of the Build menu
READ = {
    'UPGRADE_PICK_BUILDINGS': {
        'Ain Bomb x 3 7': 'Air Bomb', 'Bomb x &': 'Bomb', 'Giant Bomb x & .': 'Giant Bomb', 'Giga Bomb _': 'Giga Bomb',
        'MonolrtH': 'Monolith', 'SPRiIng TRap x &': 'Spring Trap', 'Skeletow Trap x 4 _': 'Skeleton Trap',
        'X-Bow xX 2 __': 'X-Bow', "Builder's Hut x & _": "Builder's Hut", 'Secking Air Mine -': 'Seeking Air Mine',
        'Elmir Collector x 2 _': 'Elixir Collector', 'Multi-ArRcHeER ToweR x': 'Multi-Archer Tower',
        'UpgRade Logger to ;': 'Logger', 'UpgRade Elixir Collector to Level 172': 'Elixir Collector',
        'Wall x 17': None, 'Mega Tesia': None, 'Giant Cannon': None, 'Upgrade Hot Candle to Level 47': None, '': None},
    'UPGRADE_PICK_LAB': {
        'UpgRade Ruin WitcH to': 'Ruin Witch', 'UpgRade LigHtning Spell to Level! 132': 'Lightning Spell',
        'WitcH': 'Witch', 'Ram Golem': None, 'Ice Wizard': None, 'Red Dragon': None, 'Gem Mine _': None},
    'UPGRADE_PICK_PETS': {'i. Frosty': 'Frosty', 'Cag, SNEEZY': 'Sneezy', '™* Greedy Raven': 'Greedy Raven'},
    'UPGRADE_PICK_EQUIPMENT': {
        "& ' MonolitH ARRow": 'Monolith Arrow', '2s ARCHER Puppet': 'Archer Puppet', '<S Swake Bracelet': 'Snake Bracelet',
        'oe, VampstacHe': 'Vampstache', 'Cig Barbarian Puppet': 'Barbarian Puppet'},
}


class Names(unittest.TestCase):
    def test_every_name_means_itself(self):
        for key in names.LISTS:
            known = names.names(key)
            self.assertEqual(len(known), len(set(known)))
            for name in known:
                self.assertEqual(names.identify(name, known), name)
                self.assertNotIn(',', name)                  # the setting is separated by commas

    def test_rows_as_they_were_read(self):
        for key, rows in READ.items():
            tab = names.LISTS[key][0]
            for text, name in rows.items():
                self.assertEqual(names.identify(text, names.names(key), tab in ('pets', 'equipment')), name, text)

    def test_pick(self):
        cfg = {'UPGRADE_PICK_BUILDINGS': 'cannon, Air Bomb, New Tower'}
        for text, chosen in (('Cannon x 3', True), ('Ain Bomb', True), ('Bomb x 4', False), ('New Tower x 2', True),
                             ('Archer Tower', False), ('Something Else', False)):
            self.assertEqual(names.pick(cfg, 'builders', text)[0], chosen, text)
        self.assertTrue(names.pick({}, 'builders', 'Something Else')[0])           # nothing chosen: everything
        self.assertTrue(names.pick(cfg, 'bb_builders', 'Giant Cannon')[0])         # home village only

    def test_typed_in_any_way(self):
        for key, typed, name in (('UPGRADE_PICK_LAB', 'pekka', 'P.E.K.K.A'), ('UPGRADE_PICK_BUILDINGS', 'x bow', 'X-Bow'),
                                 ('UPGRADE_PICK_BUILDINGS', 'builders hut', "Builder's Hut"), ('UPGRADE_PICK_LAB', 'witches', 'Witch'),
                                 ('UPGRADE_PICK_BUILDINGS', 'Archer Tower, archer towers', 'Archer Tower'),
                                 ('UPGRADE_PICK_PETS', 'lassi', 'L.A.S.S.I'), ('UPGRADE_PICK_BUILDINGS', 'New Tower', 'New Tower')):
            self.assertEqual(names.wanted(key, typed), [name])
            self.assertEqual(names.pick({key: typed}, names.LISTS[key][0], name), (True, name))
        for key in names.LISTS:
            self.assertEqual(names.wanted(key, ', '.join(names.names(key))), names.names(key))

    def test_wall_levels(self):
        for value, levels in (('15, 16, x, 99', {15, 16}), ('15-17', {15, 16, 17}), ('15 16', {15, 16}), (15.0, {15}),
                              ([15, 16], {15, 16}), (None, set()), ('', set()), (' , ', set())):
            self.assertEqual(names.wall_levels({'WALL_LEVELS': value}), levels, value)
        self.assertEqual(names.wall_levels({}), set())
        for value in ('21', 'x', '0'):                       # no level at all must not mean "every level"
            self.assertEqual(names.wall_levels({'WALL_LEVELS': value}), {0}, value)


class WallTitle(unittest.TestCase):
    """The title is put together from the bot's own pictures: "Wall (Level", digits, the bracket."""

    def read(self, digits, bracket=True, gap=2):
        import cv2
        import numpy as np
        import walls
        from smart import planner

        class Vision:
            templates = {}
        for key in ('wallui_title', 'wallui_bracket'):
            img = cv2.imread(os.path.join(ROOT, 'runtime', 'templates', 'wall_ui', key + '.png'), cv2.IMREAD_GRAYSCALE)
            Vision.templates[key] = {'img': img, 'w': img.shape[1], 'h': img.shape[0]}
        screen = np.zeros((900, 1600, 3), np.uint8)
        title = Vision.templates['wallui_title']
        x, y = 440, 498

        def paint(mask, px, py):
            area = screen[py:py + mask.shape[0], px:px + mask.shape[1]]
            area[mask > 127] = (183, 255, 255)
        paint(title['img'], x, y)
        x += title['w'] + 15
        pieces = [(planner._cost_samples()[d][0], 13 if d == '1' else 23) for d in digits]
        for img, width in pieces + ([(Vision.templates['wallui_bracket']['img'], 12)] if bracket else []):
            paint(cv2.resize(img, (width, 30)), x, y + 3)
            x += width + gap
        return walls.read_level(Vision, screen)

    def setUp(self):
        self.folder = os.getcwd()
        os.chdir(os.path.join(ROOT, 'runtime'))

    def tearDown(self):
        os.chdir(self.folder)

    def test_levels(self):
        for level in names.WALL_LEVELS:
            self.assertIn(self.read(str(level)), (level, None), level)              # never another level
        self.assertEqual(self.read('15'), 15)
        self.assertEqual(self.read('19'), 19)

    def test_incomplete_titles(self):
        self.assertIsNone(self.read('1', bracket=False))
        self.assertIsNone(self.read('19', gap=14))
        self.assertIsNone(self.read(''))


class Window(unittest.TestCase):
    """The title of the window that opened decides, not the row that was tapped."""

    def test_window(self):
        from smart import planner
        cfg = {'UPGRADE_PICK_BUILDINGS': 'Monolith, Crafting Station'}
        screen, real = __import__('numpy').zeros((900, 1600, 3), 'uint8'), (planner.read_title, planner._ocr)
        try:
            for row, title, allowed in (('MonolrtH', 'Upgrade Monolith to Level 3?', True), ('MonolrtH', 'UpgRade Logger to ;', False),
                                        ('MonolrtH', 'Upgrade Hot Candle to Level 4?', None), ('MonolrtH', '', None),
                                        ('MonolrtH', 'Supercharge Monolith?', True),
                                        ('Crafting Station', 'Upgrade Hot Candle to Level 4?', True), ('Crafting Station', 'Upgrade Logger to', False)):
                planner.read_title, planner._ocr = (lambda *_a, r=row: r), (lambda *_a, t=title: t)
                self.assertIs(planner.window_allowed(cfg, 'builders', screen, screen, (100, 160)), allowed, (row, title))
            self.assertIs(planner.window_allowed({}, 'builders', screen, screen, (100, 160)), True)
        finally:
            planner.read_title, planner._ocr = real


class Waves(unittest.TestCase):
    GROUPS = [('troop_edragon', (1, 1), list(range(11))), ('troop_golem', (2, 1), [100]),
              ('troop_balloon', (3, 1), list(range(200, 207))), ('troop_none', (4, 1), [])]

    def test_every_troop_goes_in_once(self):
        for count in (2, 3, 4):
            for keep in (0, 5, 15, 30):
                for main_first in (True, False):
                    opts = {'waves': count, 'pause': 1, 'keep': keep, 'main_first': main_first}
                    now, kept = waves.plan(self.GROUPS, opts, 'troop_edragon')
                    dropped = [p for wave in now + [kept] for _n, _c, points in wave for p in points]
                    self.assertEqual(sorted(dropped), sorted(p for g in self.GROUPS for p in g[2]))
                    self.assertEqual({g[0] for g in now[0]}, {'troop_edragon', 'troop_golem', 'troop_balloon'})
                    self.assertEqual(now[0][0][0] == 'troop_edragon', main_first)
                    self.assertEqual(bool(kept), keep >= 15)

    def test_off(self):
        self.assertIsNone(waves.options({}))
        self.assertIsNone(waves.options({'WAVES_COUNT': 3}))


if __name__ == '__main__':
    unittest.main()
