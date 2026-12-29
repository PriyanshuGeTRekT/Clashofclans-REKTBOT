"""Builder Base leftover retries use different valid candidate locations."""
from pathlib import Path
import sys,unittest
from types import SimpleNamespace
from unittest.mock import patch
ROOT=Path(__file__).resolve().parents[1];sys.path[:0]=[str(ROOT/'source'),str(ROOT/'source/ui')]
import builder_base as bb
class RetryTests(unittest.TestCase):
 def setUp(self):
  self.state=dict(line=((400,400),(1000,400)),stage=1,zoomed=True,leftover_attempts={})
 def test_single_leftover_changes_location_on_each_retry(self):
  taps=[];x=bb.CARD_XS[3]
  with patch.object(bb,'_battle',self.state),patch.object(bb,'tap',side_effect=lambda *p:taps.append(p)), \
       patch.object(bb.time,'sleep'),patch.object(bb.random,'randint',return_value=0):
   for _ in range(7):bb._drop_unplayed([x])
  drops=[p for p in taps if p!=(x,bb.CARD_Y)]
  self.assertEqual(len(set(drops)),7)
  self.assertEqual(drops[:3],[(500,400),(700,400),(900,400)])
  self.assertEqual(drops[3:],list(bb.AROUND_SPOTS[1]))
 def test_every_place_is_tried_before_one_comes_again(self):
  taps=[];x=bb.CARD_XS[3];n=3+len(bb.AROUND_SPOTS[1])+len(bb.SPARE_SPOTS[1])
  with patch.object(bb,'_battle',self.state),patch.object(bb,'tap',side_effect=lambda *p:taps.append(p)), \
       patch.object(bb.time,'sleep'):
   for _ in range(n):bb._drop_unplayed([x])
  self.assertEqual(len({p for p in taps if p[1]!=bb.CARD_Y}),n)
 def test_base_at_the_edge_still_gets_its_troops(self):
  # issue 59: the whole left side is red. The first card finds a place, the next ones start there.
  waiting=set(bb.CARD_XS[:3]);chosen=[None];drops=[]
  def tap(a,b):
   if b==bb.CARD_Y:chosen[0]=a;return
   drops.append((chosen[0],(a,b)))
   if a>=800:waiting.discard(chosen[0])
  vision=SimpleNamespace(grab=lambda:None)
  self.state['line']=((386,327),(556,216))
  with patch.object(bb,'_battle',self.state),patch.object(bb,'tap',side_effect=tap),patch.object(bb.time,'sleep'), \
       patch.object(bb,'restarted_since',return_value=False),patch.object(bb,'_live_raid_frame',return_value=True), \
       patch.object(bb,'unplayed_cards',side_effect=lambda s:sorted(waiting)), \
       patch.object(bb,'remaining_count',return_value=None):
   for _ in range(3):bb._drop_unplayed(sorted(waiting),vision,None)
  self.assertEqual(waiting,set())
  self.assertLessEqual(len(drops),12)
 def test_each_card_has_its_own_retry_cursor(self):
  first,second=bb.CARD_XS[:2]
  with patch.object(bb,'_battle',self.state),patch.object(bb,'tap'),patch.object(bb.time,'sleep'):
   bb._drop_unplayed([first]);bb._drop_unplayed([first,second])
  self.assertEqual(self.state['leftover_attempts'],{first:2,second:1})
 def test_failed_zoom_uses_the_places_of_the_starting_view(self):
  taps=[];self.state['zoomed']=False;x=bb.CARD_XS[3]
  with patch.object(bb,'_battle',self.state),patch.object(bb,'tap',side_effect=lambda *p:taps.append(p)), \
       patch.object(bb.time,'sleep'),patch.object(bb.random,'randint',return_value=0):
   for _ in range(8):bb._drop_unplayed([x])
  drops=[p for p in taps if p!=(x,bb.CARD_Y)]
  self.assertEqual(drops[:3],[(500,400),(700,400),(900,400)])
  self.assertFalse(set(drops)&set(bb.AROUND_SPOTS[1]))
  self.assertTrue(all(230<a<1540 and 120<b<690 for a,b in drops))
 def test_new_stage_resets_retry_cursor(self):
  self.state.update(leftover_attempts={bb.CARD_XS[0]:6},retry_points=[(1,1)])
  self.state.update(plan='line',ability=0)
  with patch.object(bb,'_battle',self.state),patch.object(bb,'tap'),patch.object(bb.time,'sleep'), \
       patch.object(bb,'zoom_out',return_value=True):bb._deploy_stage(2)
  self.assertEqual(self.state['stage'],2);self.assertEqual(self.state['leftover_attempts'],{})
  self.assertIsNone(self.state['retry_points'])
if __name__=='__main__':unittest.main()
