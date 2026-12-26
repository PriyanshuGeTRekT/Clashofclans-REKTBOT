"""Offline verification: mocks never send input to the emulator."""
import sys
from pathlib import Path
import unittest
from unittest.mock import MagicMock, patch

ROOT=Path(__file__).resolve().parents[1]
sys.path.insert(0,str(ROOT/'source'))
from upgrade_status import UpgradeStatus,parse_status,read_status
import upgrades

class VerificationTests(unittest.TestCase):
    def test_semantic_states(self):
        for text,state in [('Rage Vial upgraded to level 8!','completed'),
                           ('Upgrading Skeleton Spell to Level 2','in_progress'),
                           ('Skeleton Spell\nFinish Now','in_progress'),
                           ('Mighty Yak (Locked)\nLevel 3 Pet House Required\nGo','blocked'),
                           ('Rage Vial Level 7\nUpgrade','available'),
                           ('Unreadable','unknown')]:
            with self.subTest(text=text):
                self.assertEqual(parse_status(text).state,state)

    def attempt(self,before,after=None):
        vision=MagicMock()
        with patch('upgrade_status.read_status',side_effect=[before,after]), \
             patch.object(upgrades,'tap') as tap, \
             patch.object(upgrades,'_green_confirm',return_value=(1000,750)), \
             patch.object(upgrades,'_close_window'),patch.object(upgrades,'close_menu'), \
             patch.object(upgrades,'_save',return_value='offline.png'), \
             patch.object(upgrades.time,'sleep'), \
             patch.dict(upgrades._state,{'skip_rows':set(),'halt_tabs':{}},clear=True):
            result=upgrades._try_verified_upgrade(vision,object(),'row','equipment',False,None)
            return result,tap.call_count,dict(upgrades._state['halt_tabs'])

    def test_existing_progress_locked_and_unknown_never_confirm(self):
        for state in ('completed','in_progress','blocked','unknown'):
            with self.subTest(state=state):
                result,count,_=self.attempt(UpgradeStatus(state,'fixture'))
                self.assertFalse(result)
                self.assertEqual(count,0)

    def test_success_counts_one_attempt(self):
        for state in ('completed','in_progress'):
            result,count,halt=self.attempt(UpgradeStatus('available','Upgrade'),UpgradeStatus(state,'verified'))
            self.assertTrue(result)
            self.assertEqual(count,1)
            self.assertFalse(halt)

    def test_uncertain_result_stops_tab_without_retry(self):
        result,count,halt=self.attempt(UpgradeStatus('available','Upgrade'),UpgradeStatus('unknown','uncertain'))
        self.assertFalse(result)
        self.assertEqual(count,1)
        self.assertEqual(halt,{'equipment':'unverified_result'})

if __name__=='__main__':
    unittest.main()
