"""Offline regression checks for failed Lootmax army detection."""
import ast
from contextlib import redirect_stdout
import io
from pathlib import Path
import sys
import tempfile
import unittest
from unittest.mock import Mock, patch

ROOT = Path(__file__).resolve().parents[1]
sys.path[:0] = [str(ROOT / 'source'), str(ROOT / 'source/ui')]
from attack import lootmax


class EmptyBarTests(unittest.TestCase):
    def check_failed_bar(self, tabs, save_error=False):
        vision = Mock()
        if save_error:
            vision.grab.side_effect = RuntimeError('capture unavailable')
        output = io.StringIO()
        with patch.object(lootmax, '_read_bar', return_value=tabs), \
             patch.object(lootmax, '_visible_unknown_troops', return_value=False), \
             patch.object(lootmax, 'read_battle_snapshot') as snapshot, \
             patch.object(lootmax, 'tap') as tap, \
             patch.object(lootmax, 'tap_raw') as raw, \
             patch.object(lootmax, '_finish') as finish, \
             patch('pathlib.Path.mkdir'), \
             patch('cv2.imwrite', return_value=True), redirect_stdout(output):
            result = lootmax.run_attack(Mock(), vision, {})
        self.assertEqual(result, 'RECOVERY')
        snapshot.assert_not_called()
        tap.assert_not_called()
        raw.assert_not_called()
        finish.assert_not_called()
        self.assertNotIn('ATTACK DEPLOYED', output.getvalue())
        self.assertIn('Army detection failed', output.getvalue())
        vision.grab.assert_called_once()

    def test_empty_bar_aborts_before_any_deployment_or_wait(self):
        self.check_failed_bar({})

    def test_spells_and_empty_siege_are_not_an_army(self):
        self.check_failed_bar({'spell_rage': (10, 20), 'siege_none': (30, 20)})

    def test_capture_failure_does_not_mask_recovery(self):
        self.check_failed_bar({}, save_error=True)

    def test_new_visible_troop_fallback_is_not_blocked_by_empty_portrait_matches(self):
        from attack.bar import Slot
        import numpy as np
        view = Mock()
        view.grab.return_value = np.zeros((900,1600,3),np.uint8)
        # Stop at the next read: no deployment taps should be sent by this test.
        with patch.object(lootmax, '_read_bar', return_value={}), \
             patch('attack.bar.slots', return_value=[Slot(180,811,'troop',1.)]), \
             patch.object(lootmax, 'read_battle_snapshot', side_effect=RuntimeError('fallback reached')), \
             redirect_stdout(io.StringIO()):
            with self.assertRaisesRegex(RuntimeError,'fallback reached'):
                lootmax.run_attack(Mock(), view, {})

    def test_visible_unknown_troops_do_not_wait_for_portrait_retry_timeout(self):
        view=Mock();view.detect_tabs.return_value={}
        with patch.object(lootmax,'_visible_unknown_troops',return_value=True), \
             patch.object(lootmax.time,'sleep') as sleep:
            self.assertEqual(lootmax._read_bar(view),{})
        view.detect_tabs.assert_called_once();sleep.assert_not_called()

    def test_spell_only_frame_does_not_count_as_visible_troops(self):
        from attack.bar import Slot
        with patch('attack.bar.slots', return_value=[Slot(180,811,'spell',1.)]):
            self.assertFalse(lootmax._visible_unknown_troops(Mock()))

    def test_unreadable_fallback_frame_does_not_prevent_recovery(self):
        view = Mock();view.grab.side_effect=RuntimeError('capture unavailable')
        self.assertFalse(lootmax._visible_unknown_troops(view))

    def test_farming_propagates_recovery_before_waiting(self):
        # Execute the actual caller branch with all game activity mocked.
        tree = ast.parse((ROOT / 'source/farming.py').read_text(encoding='utf-8'))
        block = next(node for node in ast.walk(tree) if isinstance(node, ast.Try)
                     and node.body and isinstance(node.body[0], ast.Assign)
                     and ast.unparse(node.body[0]).startswith('used = module.run_attack('))
        fn = ast.FunctionDef(name='invoke', args=ast.arguments(posonlyargs=[], args=[],
             kwonlyargs=[], kw_defaults=[], defaults=[]), body=block.body, decorator_list=[])
        module = Mock()
        module.run_attack.return_value = 'RECOVERY'
        cards = Mock()
        namespace = dict(module=module, cards=cards, adb=Mock(), vision=Mock(), cfg={})
        exec(compile(ast.fix_missing_locations(ast.Module(body=[fn], type_ignores=[])),
                     '<farming caller>', 'exec'), namespace)
        with redirect_stdout(io.StringIO()) as output:
            result = namespace['invoke']()
        self.assertEqual(result, 'RECOVERY')
        cards.stop.assert_called_once()
        cards.started.assert_not_called()
        cards.play_bar.assert_not_called()
        self.assertNotIn('Attack finished', output.getvalue())


if __name__ == '__main__':
    unittest.main()
