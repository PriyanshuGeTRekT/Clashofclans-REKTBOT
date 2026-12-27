"""Offline Clan Capital navigation regressions; no emulator input is sent."""
from contextlib import ExitStack, redirect_stdout
import io
from pathlib import Path
import sys
from types import SimpleNamespace
import unittest
from unittest.mock import Mock, patch
import cv2
import numpy as np
ROOT=Path(__file__).resolve().parents[1]
sys.path[:0]=[str(ROOT/'source'),str(ROOT/'source/ui')]
import capital
import capital_navigation as nav


def word(text,x=100,y=100,w=60,h=24,conf=95):
    return dict(text=text,left=str(x),top=str(y),width=str(w),height=str(h),conf=str(conf))


def frame():return np.zeros((900,1600,3),dtype=np.uint8)


class NavigationTests(unittest.TestCase):
    def setUp(self):
        self.no_ocr=patch.object(nav,'_words',return_value=[]);self.no_ocr.start();self.addCleanup(self.no_ocr.stop)
        self.tpl=cv2.imread(str(ROOT/'runtime/templates/capital/capital_attack_grey.png'))
        self.templates={'capital_attack_grey':{'img':self.tpl}}

    def paste_button(self,image,x,y,scale=1,colour='red'):
        button=cv2.resize(self.tpl,None,fx=scale,fy=scale)
        gray=cv2.cvtColor(button,cv2.COLOR_BGR2GRAY)
        button=cv2.cvtColor(gray,cv2.COLOR_GRAY2BGR)
        if colour!='grey':
            channels=(0,1) if colour=='red' else (0,2)
            for c in channels:button[...,c]//=2
        h,w=button.shape[:2];image[y:y+h,x:x+w]=button
        return x+w//2,y+h//2

    def test_moved_enabled_button_outside_legacy_region(self):
        image=frame();expected=self.paste_button(image,500,690)
        actual=nav.find_attack_button(image,self.templates)
        self.assertIsNotNone(actual);self.assertLess(np.linalg.norm(np.array(actual)-expected),5)

    def test_supported_scales(self):
        for scale in (.8,1.2):
            with self.subTest(scale=scale):
                image=frame();expected=self.paste_button(image,1100,780,scale)
                actual=nav.find_attack_button(image,self.templates)
                self.assertIsNotNone(actual);self.assertLess(np.linalg.norm(np.array(actual)-expected),5)

    def test_grey_button_is_not_attackable(self):
        image=frame();self.paste_button(image,870,765,colour='grey')
        self.assertIsNone(nav.find_attack_button(image,self.templates))

    def test_grey_best_match_does_not_hide_enabled_button(self):
        image=frame();self.paste_button(image,450,690,colour='grey');expected=self.paste_button(image,1000,780)
        self.assertEqual(nav.find_attack_button(image,self.templates),expected)

    def test_colour_without_attack_label_is_not_a_button(self):
        image=frame();image[700:800,500:800]=(0,0,200)
        self.assertIsNone(nav.find_attack_button(image,self.templates))

    def test_ocr_label_and_local_red_colour_work_without_template(self):
        image=frame();image[740:820,700:900]=(0,0,200)
        region=nav.PANEL_BUTTON_REGION
        words=[[word('Attack',2*(760-region[0]),2*(760-region[1]),120,50)]]
        with patch.object(nav,'_words',return_value=words):
            self.assertIsNotNone(nav.find_attack_button(image,{}))
            image[740:820,700:900]=(100,100,100)
            self.assertIsNone(nav.find_attack_button(image,{}))

    def test_unrelated_attack_phrase_is_not_tapped(self):
        image=frame();image[640:885,360:1450]=(0,0,200)
        with patch.object(nav,'_words',return_value=[[word('Attack'),word('Log')]]):
            self.assertIsNone(nav.find_attack_button(image,{}))

    def test_confirmation_requires_green_enabled_button(self):
        original=cv2.imread(str(ROOT/'runtime/templates/capital/capital_attack_confirm.png'))
        gray=cv2.cvtColor(original,cv2.COLOR_BGR2GRAY)
        green=cv2.cvtColor(gray,cv2.COLOR_GRAY2BGR)
        green[...,0]//=2;green[...,2]//=2
        h,w=green.shape[:2];image=frame();image[450:450+h,1100:1100+w]=green
        templates={'capital_attack_confirm':{'img':original}}
        self.assertIsNotNone(nav.find_attack_button(image,templates,confirm=True))
        image[450:450+h,1100:1100+w]=cv2.cvtColor(gray,cv2.COLOR_GRAY2BGR)
        self.assertIsNone(nav.find_attack_button(image,templates,confirm=True))

    def test_loaded_battle_still_deploys_and_returns_to_map(self):
        view=Mock();view.match_template_region.return_value=(800,800)
        with patch.object(capital,'_confirm_attack',return_value=True), \
             patch.object(capital,'_wait',return_value=True),patch.object(capital.time,'sleep'), \
             patch.object(capital,'tap'), \
             patch.object(capital,'_deploy_all',return_value=0) as deploy:
            self.assertTrue(capital._raid_battle(view,{}))
        self.assertEqual(deploy.call_args.args[:2],(view,{}))

    def test_map_percentages_skip_destroyed_ambiguous_and_low_confidence(self):
        lines=[[word('25%',x=300,y=600)], [word('100%',x=500,y=800)],
               [word('00%',x=700,y=1000)], [word('0%',x=900,y=1100)],
               [word('12%',x=100,y=100,conf=40)], [word('150%',x=500,y=100)]]
        with patch.object(nav,'_words',return_value=lines):points=nav.district_candidates(frame())
        self.assertEqual(len(points),2);self.assertGreater(points[0][1],points[1][1])

    def test_split_percent_token_is_supported(self):
        with patch.object(nav,'_words',return_value=[[word('35'),word('%',x=165,w=20)]]):
            self.assertEqual(len(nav.district_candidates(frame())),1)

    def test_selection_uses_current_label_and_retries_fresh_frames(self):
        vision=SimpleNamespace(grab=Mock(return_value=frame()),templates={})
        with patch.object(nav,'district_candidates',return_value=[(500,500)]), \
             patch.object(nav,'find_attack_button',side_effect=[None,(620,770)]), \
             patch.object(capital,'tap') as tap,patch.object(capital.time,'sleep'):
            self.assertTrue(capital._select_raid_district(vision))
        self.assertEqual(tap.call_args_list, [unittest.mock.call(500,500),unittest.mock.call(620,770)])

    def test_missing_confirmation_never_taps_fallback(self):
        vision=Mock();vision.grab.return_value=frame()
        with patch.object(capital,'_wait',return_value=False),patch.object(capital,'tap') as tap:
            self.assertFalse(capital._confirm_attack(vision));tap.assert_not_called()

    def test_unrecognised_confirmation_never_taps_fallback(self):
        vision=Mock();vision.grab.return_value=frame();vision.templates={}
        with patch.object(capital,'_wait',return_value=True),patch.object(capital.time,'sleep'), \
             patch.object(nav,'find_attack_button',return_value=None),patch.object(capital,'tap') as tap:
            self.assertFalse(capital._confirm_attack(vision));tap.assert_not_called()

    def test_battle_not_loaded_never_deploys_or_claims_success(self):
        with patch.object(capital,'_confirm_attack',return_value=True), \
             patch.object(capital,'_wait',return_value=False),patch.object(capital,'_save',return_value='offline.png'), \
             patch.object(capital,'_deploy_all') as deploy,redirect_stdout(io.StringIO()) as output:
            self.assertFalse(capital._raid_battle(Mock(),{}))
        deploy.assert_not_called();self.assertNotIn('Everything deployed',output.getvalue())




    def test_unrecognised_district_requests_recovery_not_four_hour_skip(self):
        vision=Mock();vision.grab.return_value=frame();vision.match_template.return_value=None
        state=dict(capital._state,said_off=set())
        with ExitStack() as stack:
            for obj,name,value in [(capital,'_village',Mock(return_value='offline')),
                 (capital,'go_to_capital',Mock(return_value=True)),(capital,'_next_raid_if_offered',Mock()),
                 (capital,'_wait',Mock(return_value=True)),(capital,'_select_raid_district',Mock(return_value=False)),
                 (capital,'_save',Mock(return_value='offline.png')),(capital,'tap',Mock()),
                 (capital.time,'sleep',Mock()),(capital.time,'time',Mock(return_value=1000))]:
                stack.enter_context(patch.object(obj,name,value))
            stack.enter_context(patch.object(capital,'_state',state))
            battle=stack.enter_context(patch.object(capital,'_raid_battle'))
            with redirect_stdout(io.StringIO()) as output:result=capital.run(Mock(),vision,{})
        self.assertEqual(result,'RECOVERY');battle.assert_not_called()
        self.assertEqual(state['next_run'],1000+capital.RETRY_SECONDS)
        self.assertNotIn('all destroyed',output.getvalue())

if __name__=='__main__':unittest.main()
