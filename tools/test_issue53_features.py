"""Issue 53: home-only isolation, BB session data and cart intervals (no emulator)."""
import os, sys, unittest, contextlib
from pathlib import Path
from types import SimpleNamespace
from unittest.mock import patch
ROOT=Path(__file__).resolve().parents[1]
sys.path[:0]=[str(ROOT/'source'),str(ROOT/'source/ui'),str(ROOT/'tools')]
os.environ['QT_QPA_PLATFORM']='offscreen'
import test_fixes as fixtures
import farming, builder_base as bb, builder_status

class AttackOnly(unittest.TestCase):
    def test_side_tasks_skipped_and_saved_settings_preserved(self):
        game=fixtures.Game()
        cfg={key:True for key in farming.CG_ONLY_SKIPS}
        cfg.update(HOME_ATTACK_ONLY=True, CLAN_GAMES=True, CG_ONLY=True, BB_ROTATE=True,
                   REQUEST_DONATIONS=True, SELECTED_ARMY_SLOT=1)
        original=dict(cfg)
        with contextlib.ExitStack() as stack:
            for module,name in [(farming.donate,'run_only'),(bb,'run_only'),(bb,'run'),
                                (farming.capital,'run'),(farming.upgrades,'run'),(farming.war,'run')]:
                stack.enter_context(patch.object(module,name,side_effect=AssertionError('side task ran')))
            result,minutes,log=fixtures.Farming().play(game,cfg)
        self.assertEqual(result,'PLAYED',log);self.assertEqual(game.battles,2)
        self.assertEqual(game.chosen,[1]);self.assertEqual(game.collected,0)
        self.assertEqual(cfg,original)
    def test_low_gold_does_not_start_collectors(self):
        game=fixtures.Game(gold=100)
        result,minutes,log=fixtures.Farming().play(game,{'HOME_ATTACK_ONLY':True},minutes=10)
        self.assertEqual(game.collected,0,log)
        self.assertIn('attack-only mode skips collection',log)
    def test_scheduler_can_stop_attack_only_mode(self):
        game=fixtures.Game();game.clock=fixtures.Clock()
        with patch.object(farming.scheduler,'gate',return_value='END_CONDITION'), \
             patch.object(farming,'click_point'),patch.object(farming,'tap'), \
             patch.object(farming,'zoom_out'),patch.object(farming,'time',game.clock), \
             patch.object(bb,'on_builder_base',return_value=False):
            result=farming.run_farming(None,game,SimpleNamespace(),{'HOME_ATTACK_ONLY':True},lambda:None)
        self.assertEqual(result,'END_CONDITION')

class BuilderData(unittest.TestCase):
    def test_resources_do_not_change_home_loot_and_snapshots_are_replaced(self):
        stats=SimpleNamespace(gold_gained=42)
        builder_status.sample(SimpleNamespace(read_loot=lambda:(12345,67890)),stats)
        old=stats.builder_base
        builder_status.completed(stats)
        self.assertEqual(old['attacks'],0);self.assertEqual(stats.builder_base['attacks'],1)
        self.assertEqual(stats.gold_gained,42);self.assertEqual(stats.builder_base['elixir'],67890)
    def test_unreadable_resources_are_unknown(self):
        stats=SimpleNamespace()
        builder_status.sample(SimpleNamespace(read_loot=lambda:(0,None)),stats)
        self.assertIsNone(stats.builder_base['gold']);self.assertIsNone(stats.builder_base['resources_at'])
    def test_cart_interval_runs_between_battles_and_after_visit(self):
        view=SimpleNamespace(read_loot=lambda:(10000,20000));stats=SimpleNamespace(total_attacks=0)
        cfg={'BB_ATTACKS_PER_VISIT':3,'BB_CART_EVERY':2,'COLLECT_RESOURCES':True}
        with contextlib.ExitStack() as stack:
            for name,value in [('go_to_builder_base',True),('_wait',True),('attack_once',True)]:
                stack.enter_context(patch.object(bb,name,return_value=value))
            stack.enter_context(patch.object(bb,'_close_dialogs'));stack.enter_context(patch.object(bb,'_dismiss_bonus'))
            stack.enter_context(patch.object(bb,'_bb_chores'));stack.enter_context(patch.object(bb,'_notify_battle'))
            collect=stack.enter_context(patch.object(bb,'_collect_cart'))
            final=stack.enter_context(patch.object(bb,'_bb_collect_after'))
            self.assertEqual(bb.run_only(None,view,cfg,stats),'done')
        self.assertEqual(collect.call_count,1);final.assert_called_once_with(view,cfg,stats)
        self.assertEqual(stats.builder_base['attacks'],3)
    def test_normal_visits_count_builder_attacks_separately(self):
        view=SimpleNamespace(read_loot=lambda:(10000,20000));stats=SimpleNamespace(total_attacks=7)
        cfg={'BB_ATTACKS_PER_VISIT':2}
        with contextlib.ExitStack() as stack:
            for name in ['go_to_builder_base','_wait','attack_once','go_home']:
                stack.enter_context(patch.object(bb,name,return_value=True))
            for name in ['_save_state','_dismiss_bonus','_bb_chores','_notify_battle','_bb_collect_after']:
                stack.enter_context(patch.object(bb,name))
            stack.enter_context(patch.dict(bb._state))
            self.assertEqual(bb.run(None,view,cfg,stats=stats),'done')
        self.assertEqual(stats.builder_base['attacks'],2)
        self.assertEqual(stats.total_attacks,7)

    def test_cart_disabled_without_resource_collection(self):
        self.assertFalse(bb._cart_due(2,{'BB_CART_EVERY':2,'COLLECT_RESOURCES':False}))
        self.assertFalse(bb._cart_due(2,{'BB_CART_EVERY':0,'COLLECT_RESOURCES':True}))

class Settings(unittest.TestCase):
    def test_attack_only_is_visible_and_off_by_default(self):
        from crb import schema
        self.assertFalse(schema.BY_KEY['HOME_ATTACK_ONLY']['default'])
        page=next(p for p in schema.PAGES if p[0]=='attack')
        self.assertIn('HOME_ATTACK_ONLY',[key for card in page[3] for key in card[3]])

class Dashboard(unittest.TestCase):
    def test_snapshot_and_stopped_state(self):
        from PySide6.QtWidgets import QApplication
        from crb.builder_dashboard import BuilderDashboard
        app=QApplication.instance() or QApplication([])
        from PySide6.QtGui import QFont
        app.setFont(QFont('Segoe UI',10))
        card=BuilderDashboard();card.resize(480,380);card.show();app.processEvents()
        stats=SimpleNamespace(builder_base=dict(builder_status.initial(),gold=12345,attacks=3,status='Stage 2'))
        card.refresh(stats,True,False)
        self.assertEqual(card.values['gold'].text(),'12,345')
        self.assertEqual(card.values['attacks'].text(),'3');self.assertEqual(card.values['status'].text(),'Stage 2')
        card.refresh(stats,True,True);self.assertEqual(card.values['status'].text(),'Paused')
        card.refresh(stats,False,False);self.assertEqual(card.values['status'].text(),'Stopped')
        card.grab().save(str(ROOT/'artifacts/issue53-builder-dashboard.png'));card.close()

if __name__=='__main__':unittest.main()
