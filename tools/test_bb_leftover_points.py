"""Builder Base leftover retries use different valid candidate locations."""
from pathlib import Path
import sys,unittest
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
 def test_each_card_has_its_own_retry_cursor(self):
  first,second=bb.CARD_XS[:2]
  with patch.object(bb,'_battle',self.state),patch.object(bb,'tap'),patch.object(bb.time,'sleep'):
   bb._drop_unplayed([first]);bb._drop_unplayed([first,second])
  self.assertEqual(self.state['leftover_attempts'],{first:2,second:1})
 def test_failed_zoom_uses_only_current_scale_line(self):
  taps=[];self.state['zoomed']=False;x=bb.CARD_XS[3]
  with patch.object(bb,'_battle',self.state),patch.object(bb,'tap',side_effect=lambda *p:taps.append(p)), \
       patch.object(bb.time,'sleep'),patch.object(bb.random,'randint',return_value=0):
   for _ in range(4):bb._drop_unplayed([x])
  drops=[p for p in taps if p!=(x,bb.CARD_Y)]
  self.assertEqual(drops,[(500,400),(700,400),(900,400),(500,400)])
 def test_new_stage_resets_retry_cursor(self):
  self.state['leftover_attempts']={bb.CARD_XS[0]:6}
  self.state.update(plan='line',ability=0)
  with patch.object(bb,'_battle',self.state),patch.object(bb,'tap'),patch.object(bb.time,'sleep'), \
       patch.object(bb,'zoom_out',return_value=True):bb._deploy_stage(2)
  self.assertEqual(self.state['stage'],2);self.assertEqual(self.state['leftover_attempts'],{})
if __name__=='__main__':unittest.main()
