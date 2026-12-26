"""Pure compatibility tests; no emulator or on-disk profile changes."""
from pathlib import Path
import sys,unittest
sys.path[:0]=[str(Path(__file__).resolve().parents[1]/'source')]
from profiles.legacy_2132 import migrate
from stats import Stats
from unittest.mock import patch
# Synthetic statistics must never start the reporting worker.
patch('community_stats._start').start()

class CompatibilityTests(unittest.TestCase):
    def test_waves_map_to_upstream_limits(self):
        old={'STAGED_ATTACK_ENABLED':True,'STAGED_WAVES':9,'STAGED_WAVE_DELAY':0,'STAGED_ORDER':'support_first'}
        new=migrate(old)
        self.assertEqual((new['WAVES_COUNT'],new['WAVES_PAUSE'],new['WAVES_ORDER']),(4,1,'others'))
        self.assertFalse(new['STAGED_ATTACK_ENABLED']);self.assertTrue(old['STAGED_ATTACK_ENABLED'])

    def test_empty_positive_lists_disable_categories(self):
        new=migrate({'AUTO_UPGRADE_PICK_TYPES':True,'LAB_PICK_TYPES':True,'WALL_PICK_LEVELS':True})
        for key in ('AUTO_UPGRADE_BUILDINGS','AUTO_UPGRADE_LAB','UPGRADE_WALLS'):
            self.assertIs(new[key],False)

    def test_existing_upstream_choices_are_preserved(self):
        new=migrate({'LAB_PICK_TYPES':True,'LAB_ALLOWED_TYPES':'','UPGRADE_PICK_LAB':'Dragon',
                     'WAVES_ENABLED':False,'STAGED_ATTACK_ENABLED':True})
        self.assertEqual(new['UPGRADE_PICK_LAB'],'Dragon');self.assertIs(new['WAVES_ENABLED'],False)

    def test_townhall_alias_counts_once(self):
        stats=Stats()
        for value in ('th19',19,None,'invalid'):stats.record_townhall(value)
        self.assertIs(stats.townhalls,stats.townhall_attacks)
        self.assertEqual(stats.townhalls[19],2);self.assertEqual(stats.townhalls[None],2)
        self.assertEqual(sum(stats.townhalls.values()),4)

if __name__=='__main__':unittest.main()
