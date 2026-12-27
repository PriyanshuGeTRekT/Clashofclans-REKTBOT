"""Offline checks for reading the scouting loot and the home storage bars."""
from pathlib import Path
import sys
import unittest

import numpy as np

ROOT = Path(__file__).resolve().parents[1]
sys.path[:0] = [str(ROOT / 'source'), str(ROOT / 'source/ui')]
import vision
import fixed_points as fp


class LootDigitBoxTests(unittest.TestCase):
    # Glyph boxes (x, y, w, h in the doubled mask) cut from real scouting screens, 27 Dec 2026.
    def test_snow_after_the_number_is_dropped(self):
        # "918 615" with a snow patch at the right edge (was read 9186154)
        boxes = [(12, 18, 30, 36), (44, 18, 14, 36), (64, 16, 32, 38), (116, 16, 30, 38),
                 (152, 18, 14, 36), (172, 18, 28, 38), (248, 0, 52, 62)]
        self.assertEqual(vision._loot_digit_boxes(boxes), boxes[:6])

    def test_cloud_of_digit_height_after_the_number_is_dropped(self):
        # "295 108" with a cloud right after it (was read 2951081)
        boxes = [(12, 16, 26, 38), (42, 18, 30, 36), (76, 18, 28, 38), (122, 18, 14, 36),
                 (142, 18, 34, 38), (182, 16, 32, 38), (261, 16, 39, 46)]
        self.assertEqual(vision._loot_digit_boxes(boxes), boxes[:6])

    def test_extra_glyph_stuck_to_the_last_group_is_dropped(self):
        boxes = [(12, 10, 30, 36), (44, 8, 26, 38), (76, 8, 32, 38),
                 (128, 8, 30, 38), (164, 8, 34, 38), (200, 8, 31, 38), (236, 8, 14, 36)]
        self.assertEqual(vision._loot_digit_boxes(boxes), boxes[:6])

    def test_plain_numbers_are_kept(self):
        one_million = [(12, 10, 14, 36), (46, 10, 34, 38), (86, 10, 30, 36), (120, 8, 26, 38),
                       (166, 10, 34, 36), (202, 8, 28, 40), (234, 9, 30, 37)]   # 1 092 439
        self.assertEqual(vision._loot_digit_boxes(one_million), one_million)
        small = [(18, 28, 34, 34), (70, 26, 32, 38), (106, 28, 34, 35), (144, 26, 26, 38)]  # 4 842
        self.assertEqual(vision._loot_digit_boxes(small), small)

    def test_a_lost_digit_gives_no_number(self):
        boxes = [(12, 18, 30, 36), (44, 18, 14, 36), (64, 16, 32, 38), (116, 16, 30, 38), (152, 18, 14, 36)]
        self.assertEqual(vision._loot_digit_boxes(boxes), [])


class StorageBarTests(unittest.TestCase):
    GOLD_NOW = (117, 255, 255)        # BGR of the gold fill since the October 2026 interface

    def screen(self, gold_fraction):
        img = np.full((900, 1600, 3), (40, 90, 60), np.uint8)               # grass behind the bars
        x1, _y1, x2, _y2 = fp.LOOT_BAR_GOLD_REGION
        start = int(x2 - gold_fraction * (x2 - x1))
        img[30:42, start:x2] = self.GOLD_NOW
        img[31:33, 1300:1303] = 255                                          # a snowflake
        img[36:42, start:x2:30] = 0                                          # the digits' outline
        return img

    def test_gold_bar_in_the_current_colour(self):
        v = vision.Vision.__new__(vision.Vision)
        for fraction in (1.0, 0.9, 0.5, 0.0):
            got = v.get_loot_bar_fill_ratios(self.screen(fraction))['gold']
            self.assertAlmostEqual(got, fraction, delta=0.02, msg=f'gold bar {fraction:.0%}')


if __name__ == '__main__':
    unittest.main()
