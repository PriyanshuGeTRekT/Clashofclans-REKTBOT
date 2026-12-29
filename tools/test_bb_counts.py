"""Count-driven BB deployment: drain stacks, retry refused drops, stop at transitions."""
import sys, unittest
from pathlib import Path
from unittest.mock import patch
from types import SimpleNamespace
import numpy as np
import cv2
sys.path[:0] = [str(Path(__file__).resolve().parents[1]/'source'), str(Path(__file__).resolve().parents[1]/'source/ui')]
import builder_base as bb

class CountTests(unittest.TestCase):
    def test_reader_excludes_level_and_card_outline(self):
        frame=np.zeros((900,1600,3),np.uint8); x=bb.CARD_XS[0]
        cv2.rectangle(frame,(x+18,738),(x+29,760),(255,255,255),-1)
        cv2.rectangle(frame,(x+46,733),(x+48,769),(255,255,255),-1)
        cv2.rectangle(frame,(x-45,858),(x-25,880),(255,255,255),-1)
        v=SimpleNamespace(match_digit_battle=lambda glyph:'2')
        self.assertEqual(bb.remaining_count(v,frame,x),2)
        v.match_digit_battle=lambda glyph:''
        self.assertIsNone(bb.remaining_count(v,frame,x))
        self.assertIsNone(bb.remaining_count(v,np.zeros_like(frame),x))

    def test_reported_baby_dragon_stack_real_pixels(self):
        from vision import Vision
        root=Path(__file__).resolve().parents[1]
        v=Vision.__new__(Vision);v.DIGIT_BATTLE={}
        for p in (root/'runtime/templates/digits/battle').glob('*.png'):
            v.DIGIT_BATTLE.setdefault(p.stem.split('_')[0],[]).append(cv2.imread(str(p),0))
        frame=cv2.imread(str(root/'tools/fixtures/bb_partial_stack.png'))
        self.assertEqual(bb.unplayed_cards(frame),[bb.CARD_XS[3]])
        self.assertEqual(bb.remaining_count(v,frame,bb.CARD_XS[3]),2)

    def test_reported_question_mark_is_ability_not_waiting_troop(self):
        root=Path(__file__).resolve().parents[1]
        frame=cv2.imread(str(root/'tools/fixtures/bb_ability_card.png'))
        x=bb.CARD_XS[5]
        self.assertNotIn(x,bb.unplayed_cards(frame))
        self.assertIn(x,bb.deployed_cards(frame))
        self.assertEqual(bb.unplayed_cards(frame),[])

    def test_green_swap_badge_does_not_hide_waiting_blue_card(self):
        frame=cv2.imread(str(Path(__file__).parent/'fixtures/bb_partial_stack.png'))
        x=bb.CARD_XS[3]
        hsv=cv2.cvtColor(frame,cv2.COLOR_BGR2HSV)
        hsv[842:878,x+8:x+52]=(42,220,210)
        frame=cv2.cvtColor(hsv,cv2.COLOR_HSV2BGR)
        self.assertIn(x,bb.unplayed_cards(frame))
        self.assertNotIn(x,bb.deployed_cards(frame))

    def test_abilities_repeat_without_tapping_waiting_cards(self):
        x,y=bb.CARD_XS[:2];now=[100.0];taps=[]
        state={'ability_at':105.0}
        with patch.object(bb,'_battle',state),patch.object(bb.time,'time',side_effect=lambda:now[0]), \
             patch.object(bb.time,'sleep'),patch.object(bb,'tap',side_effect=lambda *p:taps.append(p)), \
             patch.object(bb,'deployed_cards',return_value=[x,y]), \
             patch.object(bb,'unplayed_cards',return_value=[y]):
            bb._use_troop_abilities(None);self.assertEqual(taps,[])
            now[0]=105;bb._use_troop_abilities(None)
            self.assertEqual(taps,[(x,bb.CARD_Y)])
            bb._use_troop_abilities(None);self.assertEqual(len(taps),1)
            now[0]=114;bb._use_troop_abilities(None)
            self.assertEqual(taps,[(x,bb.CARD_Y)]*2)
            state['ability_at']=None;now[0]=200;bb._use_troop_abilities(None)
            self.assertEqual(len(taps),2)

    def test_mode_switch_card_is_in_repeated_ability_cycle(self):
        frame=cv2.imread(str(Path(__file__).parent/'fixtures/bb_ability_card.png'))
        state={'ability_at':1};now=[2.0];taps=[]
        with patch.object(bb,'_battle',state),patch.object(bb.time,'time',side_effect=lambda:now[0]), \
             patch.object(bb.time,'sleep'),patch.object(bb,'tap',side_effect=lambda *p:taps.append(p)):
            bb._use_troop_abilities(frame)
            now[0]=11;bb._use_troop_abilities(frame)
        self.assertEqual(taps.count((bb.CARD_XS[5],bb.CARD_Y)),2)

    def run_stack(self, counts, live=True, pause=None):
        x=bb.CARD_XS[0]; state={'line':((400,400),(1000,400)), 'zoomed':True,'stage':1}
        current=[0]; taps=[]
        v=SimpleNamespace(grab=lambda:current[0])
        def tap(a,b):
            taps.append((a,b))
            if b != bb.CARD_Y:current[0]=min(current[0]+1,len(counts)-1)
        with patch.object(bb,'_battle',state),patch.object(bb,'tap',side_effect=tap),patch.object(bb.time,'sleep'), \
             patch.object(bb,'restarted_since',return_value=False), \
             patch.object(bb,'_live_raid_frame',side_effect=lambda v,s:live(s) if callable(live) else live), \
             patch.object(bb,'unplayed_cards',side_effect=lambda s:[x] if counts[s] != 0 else []), \
             patch.object(bb,'remaining_count',side_effect=lambda v,s,x:counts[s]), \
             patch.object(bb.random,'randint',return_value=0):
            bb._drop_unplayed([x],v,0,pause)
        return [p for p in taps if p[1]!=bb.CARD_Y]

    def test_drains_two_units_and_stops_without_ability_tap(self):
        self.assertEqual(len(self.run_stack([2,1,0])),2)
    def test_refused_location_changes_then_drains(self):
        drops=self.run_stack([2,2,1,0]);self.assertEqual(len(drops),3)
        self.assertNotEqual(drops[0],drops[1])          # refused there
        self.assertEqual(drops[1],drops[2])             # took one, so the next goes there as well
    def test_card_without_a_count_tries_other_places(self):
        # one camp per card shows no count: still in the bar means the game refused the place
        drops=self.run_stack([None,None]);self.assertEqual(len(drops),4)
        self.assertEqual(len(set(drops)),4)
        self.assertEqual(len(self.run_stack([None,None,0])),2)
    def test_failed_locations_are_bounded(self):
        self.assertEqual(len(self.run_stack([2,2])),4)
    def test_stops_on_stage_transition(self):
        self.assertEqual(len(self.run_stack([2,1,0],live=lambda s:s==0)),1)
    def test_no_input_outside_battle(self):
        self.assertEqual(self.run_stack([2,1,0],live=False),[])

if __name__=='__main__':unittest.main()
