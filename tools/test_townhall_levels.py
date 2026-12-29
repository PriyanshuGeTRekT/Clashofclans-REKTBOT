"""Offline classifier tests; no game input or running app is required."""
from pathlib import Path
import sys
import time
import unittest
import cv2
import numpy as np

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT/'source'))
from townhall_levels import TownHallLevels


class LevelTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.classifier = TownHallLevels(ROOT/'source/crb/assets/townhalls')

    def test_all_levels_loaded(self):
        self.assertEqual({level for level,_,_ in self.classifier.references}, set(range(1,20)))
        self.assertEqual(len(self.classifier.references),19)

    def test_transparent_artwork_on_scene(self):
        # Synthetic checks verify plumbing, not real-game recognition accuracy.
        for level in range(1,20):
            with self.subTest(level=level):
                source=cv2.imread(str(ROOT/'source/crb/assets/townhalls'/f'th{level:02}.png'),cv2.IMREAD_UNCHANGED)
                height=105; width=round(source.shape[1]*height/source.shape[0])
                art=cv2.resize(source,(width,height),interpolation=cv2.INTER_AREA)
                scene=np.full((230,230,3),(60,120,65),dtype=np.uint8)
                x,y=115-width//2,115-height//2
                alpha=art[:,:,3:4].astype(np.float32)/255
                scene[y:y+height,x:x+width]=art[:,:,:3]*alpha+scene[y:y+height,x:x+width]*(1-alpha)
                result=self.classifier.classify(scene,(115,115))
                self.assertIsNotNone(result)
                self.assertEqual(result.best_level,level)
                if result.level is not None:
                    self.assertEqual(result.level,level)

    def test_real_screens_and_no_gameplay_label_changes(self):
        for suffix,position in [('19-40-36',(801,409)),('19-56-12',(807,426))]:
            files=list((ROOT/'runtime/logs/th_unknown').glob('*'+suffix+'.png'))
            if not files:
                self.skipTest('Saved screenshot unavailable')
            image=cv2.imread(str(files[0]));start=time.monotonic()
            result=self.classifier.classify(image,position)
            self.assertEqual(result.level,19)
            print(f'{suffix}: TH{result.level}, score={result.score:.3f}, margin={result.margin:.3f}, {time.monotonic()-start:.2f}s')

    def test_blank_rejected(self):
        self.assertIsNone(self.classifier.classify(np.zeros((230,230,3),dtype=np.uint8),(115,115)))
        self.assertIsNone(self.classifier.classify(None,(115,115)))

    def test_ambiguous_levels_are_rejected(self):
        variants=self.classifier.references[0][2]
        classifier=TownHallLevels.__new__(TownHallLevels)
        classifier.references=[(1,'standard',variants),(2,'standard',variants)]
        source=cv2.imread(str(ROOT/'source/crb/assets/townhalls/th01.png'),cv2.IMREAD_UNCHANGED)
        art=cv2.resize(source,(120,105),interpolation=cv2.INTER_AREA)
        scene=np.full((230,230,3),(60,120,65),dtype=np.uint8)
        alpha=art[:,:,3:4].astype(np.float32)/255
        scene[63:168,55:175]=art[:,:,:3]*alpha+scene[63:168,55:175]*(1-alpha)
        result=classifier.classify(scene,(115,115))
        self.assertIsNotNone(result)
        self.assertIsNone(result.level)
        self.assertAlmostEqual(result.margin,0)

    def test_disable_preserves_targeting(self):
        from vision import Vision
        v=Vision.__new__(Vision)
        v.last_th_name='th18'
        v.last_th_pos=(801,409)
        v.apply_runtime_config({'TH_LEVEL_TRIAL_ENABLED':False})
        v._report_townhall_level(np.zeros((230,230,3),dtype=np.uint8),(115,115))
        self.assertEqual(v.last_th_name,'th18')
        self.assertEqual(v.last_th_pos,(801,409))
        self.assertIsNone(v.last_th_level_candidate)
        self.assertFalse(hasattr(v,'_th_level_classifier'))


class IntegrationTests(unittest.TestCase):
    def vision(self, enabled=False):
        from vision import Vision
        v=Vision.__new__(Vision)
        rng=np.random.default_rng(76)
        template=rng.integers(0,255,(30,30,3),dtype=np.uint8)
        scene=rng.integers(0,255,(300,400,3),dtype=np.uint8)
        scene[100:130,180:210]=template
        v.th_templates={'th7':{'img':template,'w':30,'h':30}}
        v.grab=lambda:scene
        v.th_inside_allowed_area=lambda *args:True
        v.apply_runtime_config({'TH_LEVEL_TRIAL_ENABLED':enabled})
        return v

    def test_feature_is_off_by_default(self):
        import defaults
        from crb import schema
        self.assertFalse(defaults.TH_LEVEL_TRIAL_ENABLED)
        self.assertFalse(schema.BY_KEY['TH_LEVEL_TRIAL_ENABLED']['default'])
        v=self.vision();v.find_townhall()
        self.assertFalse(hasattr(v,'_th_level_classifier'))
        self.assertIsNone(v.last_th_level_candidate)

    def test_candidate_does_not_replace_official_label_or_target(self):
        from types import SimpleNamespace
        from townhall_levels import LevelResult
        v=self.vision();original=v.find_townhall()
        v.apply_runtime_config({'TH_LEVEL_TRIAL_ENABLED':True})
        v._th_level_classifier=SimpleNamespace(classify=lambda *a:LevelResult(19,19,.95,.2,'standard'))
        self.assertEqual(v.find_townhall(),original)
        self.assertEqual(v.last_th_name,'th7')
        self.assertEqual(v.last_th_level_candidate,19)

    def test_classifier_failure_does_not_cancel_target_detection(self):
        from unittest.mock import Mock
        v=self.vision();original=v.find_townhall()
        v.apply_runtime_config({'TH_LEVEL_TRIAL_ENABLED':True})
        v._th_level_classifier=Mock();v._th_level_classifier.classify.side_effect=ValueError('bad reference')
        self.assertEqual(v.find_townhall(),original)
        self.assertEqual(v.last_th_name,'th7');self.assertIsNone(v.last_th_level_candidate)

    def test_packaged_artwork_loads_without_external_references_folder(self):
        v=self.vision(True)
        frame=np.zeros((230,230,3),dtype=np.uint8)
        v._report_townhall_level(frame,(115,115))
        self.assertEqual(len(v._th_level_classifier.references),19)
        self.assertIsNone(v.last_th_level_candidate)

if __name__=='__main__':
    unittest.main()
