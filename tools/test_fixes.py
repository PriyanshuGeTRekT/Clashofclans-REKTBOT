"""Quick checks for the fixes and options of 25 December. No game and no emulator needed: the game is a small
stand-in and the clock is simulated, so waits take no time.

    python tools/test_fixes.py                  (all)
    python tools/test_fixes.py Farming.test_x   (one)
"""
import contextlib
import io
import os
import sys
import tempfile
import threading
import types
import unittest
from pathlib import Path
from unittest import mock

import cv2
import numpy as np

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
WORK = Path(tempfile.mkdtemp(prefix='crb_fixes_'))
os.environ['APP_LAUNCH_DIR'] = str(WORK)
os.environ.pop('CRB_INSTANCE_DIR', None)
os.chdir(WORK)
sys.path[:0] = [os.path.join(ROOT, 'source'), os.path.join(ROOT, 'source', 'ui')]

import adb                                    # noqa: E402
import builder_base                           # noqa: E402
import control                                # noqa: E402
import farming                                # noqa: E402
import fixed_points as fp                     # noqa: E402
import ranked                                 # noqa: E402
import recovery                               # noqa: E402
import startup                                # noqa: E402
import upgrades                               # noqa: E402
import walls                                  # noqa: E402
from attack import attacklogic, cards         # noqa: E402
from crb import devices                       # noqa: E402
from smart import planner                     # noqa: E402


class Clock:
    """time.time() and time.sleep() without waiting."""
    def __init__(self):
        self.now = 1_800_000_000.0

    def time(self):
        self.now += 0.001
        return self.now

    def sleep(self, seconds):
        self.now += max(0.0, seconds)
        if self.now > 1_800_000_000 + 6 * 3600:
            raise AssertionError('six hours have passed: the bot hangs')


def bgr(h, s, v):
    return tuple(int(c) for c in cv2.cvtColor(np.uint8([[[h, s, v]]]), cv2.COLOR_HSV2BGR)[0, 0])


def hero(screen, x, state, health=0.9):
    """A hero card of the battle bar: 'bar' (not dropped yet), 'ready', 'used', 'siege' (a machine that is out)."""
    top = 745 if state == 'bar' else 712
    frame, face = {'used': ((0, 0, 30), (0, 0, 120)), 'siege': ((94, 200, 205), (3, 200, 160))}.get(
        state, ((131, 249, 82), (140, 180, 200)))
    cv2.rectangle(screen, (x - 54, top), (x + 54, 890), bgr(*frame), -1)
    cv2.rectangle(screen, (x - 46, top + 18), (x + 46, 880), bgr(*face), -1)
    if state != 'siege':
        cv2.rectangle(screen, (x - 54, 882), (x + 54, 890), bgr(124, 152, 254) if state != 'used' else bgr(0, 0, 110), -1)
    if state != 'bar':
        cv2.rectangle(screen, (x - 44, 717), (x + 44, 728), bgr(0, 0, 25), -1)
        colour = 50 if health > 0.5 else 22 if health > 0.25 else 2
        cv2.rectangle(screen, (x - 44, 717), (int(x - 44 + 88 * health), 728), bgr(colour, 245, 230), -1)


def battle(map_colour=(45, 190, 150)):
    screen = np.zeros((900, 1600, 3), np.uint8)
    screen[:] = bgr(*map_colour)                 # grass: green like a health bar
    return screen


class Heroes(unittest.TestCase):
    def test_what_a_card_says(self):
        for ground in ((45, 190, 150), (110, 120, 60), (0, 0, 20), (22, 200, 190)):      # grass, night, black, desert
            screen = battle(ground)
            for x, state in ((300, 'bar'), (421, 'ready'), (542, 'used'), (663, 'siege')):
                hero(screen, x, state)
            self.assertEqual([attacklogic.hero_card(screen, x) for x in (300, 421, 542, 663, 800)],
                             [None, 'ready', 'used', None, None], ground)
            self.assertEqual([attacklogic.hero_not_deployed(screen, (x, 811)) for x in (300, 421, 542)],
                             [True, False, False], ground)

    def test_low_health(self):
        for health in (0.4, 0.2):
            screen = battle()
            hero(screen, 421, 'ready', health)
            self.assertEqual(attacklogic.hero_card(screen, 421), 'ready')
            self.assertFalse(attacklogic.hero_not_deployed(screen, (421, 811)))

    def _seconds(self, state_at, seconds=60, cfg=None):
        clock, taps = Clock(), []
        attacklogic.set_attack_runtime_settings(cfg or {})
        with mock.patch('time.time', clock.time), mock.patch('time.sleep', clock.sleep), \
                mock.patch.object(cards, 'tap', lambda x, y: taps.append((x, clock.now))), \
                contextlib.redirect_stdout(io.StringIO()):
            cards.reset()
            start = clock.now
            while clock.now - start < seconds:
                screen = battle()
                hero(screen, 300, 'siege')
                hero(screen, 421, state_at(clock.now - start, len(taps)))
                cards.use_abilities(None, screen)
                clock.sleep(2)
        attacklogic.set_attack_runtime_settings({})
        return taps

    def test_used_again_when_ready_again(self):
        # ready for good after every use, 15 s later: about once per 15 s, and only on the hero
        used_at = []

        def state(now, taps):
            if taps > len(used_at):
                used_at.append(now)
            return 'used' if used_at and now - used_at[-1] < 15 else 'ready'
        taps = self._seconds(state)
        self.assertIn(len(taps), (3, 4))
        self.assertTrue(all(abs(x - 421) < 40 for x, _t in taps), taps)

    def test_not_more_than_it_should(self):
        self.assertEqual(self._seconds(lambda now, n: 'used'), [])
        self.assertEqual(self._seconds(lambda now, n: 'ready', cfg={'HERO_ABILITY_AGAIN': False}), [])
        self.assertLessEqual(len(self._seconds(lambda now, n: 'ready', seconds=400)), cards.ABILITY_TAPS)


class Shutdown(unittest.TestCase):
    def check_exit(self, platform, started, normal_exit):
        from crb import app
        window = mock.Mock()
        os_stub = mock.Mock(name='os')
        os_stub.name = platform
        with mock.patch.dict(sys.modules, {'crb.window': types.SimpleNamespace(MainWindow=lambda: window)}), \
                mock.patch.object(app, 'create_app') as create, mock.patch.object(app, 'os', os_stub), \
                mock.patch.object(app, 'cleanup_children') as cleanup, mock.patch('time.sleep'), \
                mock.patch('faulthandler.disable'):
            create.return_value.exec.return_value = 7

            def hook(w):
                if started:
                    w.worker.started.connect.call_args.args[0]()

            if normal_exit:
                with self.assertRaises(SystemExit) as exit_info:
                    app.run(hook)
                self.assertEqual(exit_info.exception.code, 7)
                os_stub._exit.assert_not_called()
            else:
                app.run(hook)
                os_stub._exit.assert_called_once_with(7)
            cleanup.assert_called_once_with()

    def test_idle_windows_exit(self):
        self.check_exit('nt', False, True)

    def test_windows_after_a_worker_ran(self):
        self.check_exit('nt', True, False)

    def test_other_platforms_unchanged(self):
        self.check_exit('posix', False, False)


class ReleaseFiles(unittest.TestCase):
    def test_notices_reach_existing_updaters(self):
        from updates import engine
        root = Path(ROOT)
        files = engine.collect_files(root)
        for name in ('source/LICENSE.txt', 'source/THIRD_PARTY_NOTICES.txt'):
            self.assertIn(name, files)
        self.assertEqual((root / 'LICENSE.txt').read_text(encoding='utf-8'),
                         (root / 'source/LICENSE.txt').read_text(encoding='utf-8'))


class BuilderBase(unittest.TestCase):
    def _bar(self, states):
        screen = battle((95, 100, 60))
        for x, state in zip(builder_base.CARD_XS, states):
            colour = {'out': (42, 169, 192), 'bar': (110, 180, 254), 'dead': (0, 0, 149)}[state]
            cv2.rectangle(screen, (x - 54, 740), (x + 54, 890), bgr(*colour), -1)
        return screen

    def _stage(self, plan, ability, stage=1, zoomed=True):
        taps = []
        with mock.patch.object(builder_base, 'zoom_out', lambda: zoomed), mock.patch('time.sleep', lambda s: None), \
                mock.patch.object(builder_base, 'tap', lambda x, y: taps.append((x, y))), \
                contextlib.redirect_stdout(io.StringIO()):
            builder_base._battle.update(plan=plan, ability=ability, ability_at=None)
            builder_base._deploy_stage(stage)
        return [p for p in taps if p[1] < 700], taps

    def test_cards_that_are_out(self):
        xs = builder_base.CARD_XS
        self.assertEqual(builder_base.deployed_cards(self._bar(['out', 'bar', 'dead', 'out'])), [xs[0], xs[3]])

    def test_partial_stack_without_swap_badge(self):
        xs = builder_base.CARD_XS
        screen = self._bar(['out', 'bar', 'dead', 'bar'])
        self.assertEqual(builder_base.unplayed_cards(screen), [xs[1], xs[3]])
        # The first position can be a troop slot if the hero isn't unlocked.
        x = builder_base.MACHINE_CARD[0]
        screen[740:890, x - 54:x + 54] = bgr(110, 180, 254)
        self.assertEqual(builder_base.unplayed_cards(screen), [x, xs[1], xs[3]])
        self.assertEqual(builder_base.unplayed_cards(battle((110, 180, 254))), [])

    def test_reinforcement_with_swap_badge(self):
        screen = self._bar(['dead', 'out'])
        x = builder_base.CARD_XS[2]
        screen[842:855, x + 8:x + 52] = bgr(60, 220, 240)
        self.assertEqual(builder_base.unplayed_cards(screen), [x])

    def test_partial_stack_stops_when_the_card_changes(self):
        """Issue 43: three units left after the initial drop, then the card turns green."""
        clock, taps = Clock(), []
        waiting, played = self._bar(['bar', 'out']), self._bar(['out', 'out'])
        final = self._bar(['dead', 'dead'])
        # Advance the simulated stack on actual field taps, not screenshot calls:
        # verified deployment now captures before and after every unit.
        selected, units, played_reads = [None], [4], [0]
        def record_tap(x, y):
            taps.append((x, y))
            if y == builder_base.CARD_Y:
                selected[0] = x
            elif y < 700 and selected[0] == builder_base.CARD_XS[0]:
                units[0] = max(0, units[0] - 1)
        def grab():
            if units[0]:
                return waiting
            played_reads[0] += 1
            return played if played_reads[0] <= 3 else final
        vision = types.SimpleNamespace(
            grab=grab,
            match_template_region=lambda *a: (1, 1),
            match_template=lambda frame, name, *a, **kw:
                ((2, 2) if frame is final and name == 'bb_return_home' else
                 (3, 3) if frame is not final and name == 'bb_end_battle_btn' else None))
        with mock.patch.object(builder_base, 'time', clock), mock.patch.object(builder_base, 'zoom_out', return_value=True), \
                mock.patch.object(builder_base, 'tap', record_tap), \
                mock.patch.object(builder_base, '_dismiss_bonus'), contextlib.redirect_stdout(io.StringIO()):
            self.assertTrue(builder_base.attack_once(vision))
        xs, y = builder_base.CARD_XS, builder_base.CARD_Y
        self.assertEqual(taps.count((xs[0], y)), 4)
        self.assertEqual(taps.count((xs[1], y)), 1)

    def test_around_the_base(self):
        for stage in (1, 2):
            points, _all = self._stage('around', 0, stage)
            self.assertEqual(len(points), len(builder_base.CARD_XS) + 1)
            self.assertGreater(max(x for x, _y in points) - min(x for x, _y in points), 700)
            for x, y in points:                    # never on Boost Army / Boost Heroes, Surrender or the clock
                self.assertFalse(200 < x < 760 and 580 < y, (x, y))
                self.assertGreater(y, 100)
        line, _all = self._stage('line', 0)
        self.assertLess(max(x for x, _y in line), 600)
        self.assertLess(max(x for x, _y in self._stage('around', 0, zoomed=False)[0]), 640)   # no zoom: the line

    def test_abilities_once(self):
        self._stage('line', 7)
        taps, screen = [], self._bar(['out', 'out', 'dead', 'bar'])
        with mock.patch.object(builder_base, 'tap', lambda x, y: taps.append(x)), mock.patch('time.sleep', lambda s: None), \
                contextlib.redirect_stdout(io.StringIO()):
            builder_base._use_troop_abilities(screen)
            self.assertEqual(taps, [])                                  # too early
            builder_base._battle['ability_at'] -= 8
            builder_base._use_troop_abilities(screen)
            builder_base._use_troop_abilities(screen)
        self.assertEqual(taps, builder_base.CARD_XS[:2])


class Game:
    """A stand-in for the game: `vision` and the taps of the bot. armies: how many saved armies there are."""
    def __init__(self, armies=3, gold=1_000_000, after_collecting=None, home_after=None, finds=True, loot=500_000):
        self.where, self.armies, self.gold, self.after = 'home', armies, gold, after_collecting
        self.home_after, self.finds, self.loot = home_after, finds, loot      # home_after: the user goes home himself
        self.battle_at, self.battles, self.collected, self.chosen, self.log = None, 0, 0, [], []
        self.templates, self.tab_templates, self.last_th_name, self.last_th_pos = {}, {}, None, None
        self.clock = None

    def __getattr__(self, name):                       # everything else sees nothing
        if name.startswith('_'):
            raise AttributeError(name)
        return lambda *a, **k: None

    def grab(self):
        return np.zeros((900, 1600, 3), np.uint8) + np.uint8(int(self.clock.now * 7) % 97)

    def is_home_village(self):
        if self.where == 'battle' and self.home_after and self.clock.now - self.battle_at > self.home_after:
            self.where = 'home'
        return self.where == 'home'

    def is_in_battle(self):
        return self.where == 'battle'

    def is_battle_end(self):
        if self.where == 'battle' and not self.home_after and self.clock.now - self.battle_at > 100:
            self.where = 'end'
        return self.where == 'end'

    def read_loot(self):
        return self.gold, 1000

    def stable_loot_read(self):
        return self.loot, self.loot, 0

    def read_battle_end_loot(self):
        return 1000, 1000, 0

    def detect_battle_end_stars(self):
        return 1

    def find_army_button(self):
        return (1, 1) if self.where == 'menu' else None

    def find_army_dropdown(self):
        return (2, 2) if self.where == 'army' and self.armies else None

    def find_army_bars(self):
        return [(100 + i, 3) for i in range(self.armies)] if self.where == 'army' else []

    def match_template_region(self, region, name, *a, **k):
        return (4, 4) if name == 'attack_button' and self.where == 'home' else None

    def match_template(self, screen, name, *a, **k):
        return None

    def tap(self, *point):
        point = tuple(point[0]) if len(point) == 1 or not isinstance(point[-1], (int, float)) else tuple(point)
        if point == (4, 4):
            self.where = 'menu'
        elif point == (1, 1):
            self.where = 'army'
        elif self.where == 'army' and 100 <= point[0] < 100 + self.armies and point[1] == 3:
            self.chosen.append(point[0] - 100)
        elif point == tuple(fp.HOME_ARMY_TAB_CLOSE) and self.where == 'army':
            self.where = 'menu'
        elif point == tuple(fp.HOME_CONFIRM_ATTACK_BUTTON) and self.where == 'menu':
            self.where = 'battle' if self.finds else 'searching'
            self.battle_at = self.clock.now


class December26(unittest.TestCase):
    def test_cluster_and_single_building(self):
        from raid_targets import target, buildings
        points = [(350, 400, .6), (440, 400, .5), (1020, 240, .9)]
        self.assertEqual(target(points, 'frost'), (350, 400))
        self.assertEqual(target(points, 'graveyard'), (1020, 240))
        self.assertEqual(target(points, 'frost', [(350, 400)]), (1020, 240))
        self.assertIsNone(target([], 'graveyard'))
        frame = np.full((900, 1600, 3), (30, 150, 70), np.uint8)
        self.assertEqual(buildings(frame), [])
        frame[325:410, 510:600] = (20, 35, 40)
        for x in range(515, 600, 9):
            cv2.line(frame, (x, 327), (x, 407), (60, 155, 225), 3)
        self.assertTrue(buildings(frame))

    def test_spell_never_uses_grid(self):
        import capital
        view = mock.Mock()
        with mock.patch.object(capital, '_live_cards', return_value=[1]), \
             mock.patch('raid_targets.buildings', return_value=[(400, 360, .8)]), \
             mock.patch.object(capital, 'tap') as tap, mock.patch.object(adb, 'tap_batch_small') as batch, \
             mock.patch.object(capital.time, 'sleep'):
            capital._deploy_all(view, {'CAPITAL_FROST_SLOT': 2})
            batch.assert_not_called()
            self.assertEqual(tap.call_args_list, [mock.call(capital.CARD_XS[1], capital.CARD_Y),
                                                  mock.call(400, 360)])
            with mock.patch.object(capital, '_aim_unknown', return_value=0) as aim:
                capital._deploy_all(view, {})
            self.assertTrue(batch.called)
            self.assertEqual(aim.call_count, 1)           # a troop is not tried on buildings every round

    def test_raid_spell_is_found_without_a_setting(self):
        """Issue 45: card 1 is a troop (refused on buildings), card 2 a spell with two charges."""
        import capital
        left = {0: 3, 1: 2}
        state = {'card': None}
        spells, troops = [], []

        def grab():
            screen = np.zeros((900, 1600, 3), np.uint8)
            screen[645:695, 35:195] = bgr(0, 220, 220)
            for i, n in left.items():
                x = capital.CARD_XS[i]
                screen[745:890, x - 50:x + 50] = 180 if n else 50
                cv2.putText(screen, f'x{n}', (x - 20, 775), 0, .9, (255, 255, 255), 3)
            return screen

        def tap(x, y):
            if y == capital.CARD_Y:
                state['card'] = capital.CARD_XS.index(x)
            elif state['card'] == 1 and left[1]:
                left[1] -= 1
                spells.append((x, y))

        def batch(points):
            if left[state['card']]:
                (troops if state['card'] == 0 else spells).append(points[0])
                left[state['card']] = 0
        with mock.patch('raid_targets.buildings', return_value=[(400, 360, .8), (900, 300, .7), (700, 500, .6)]), \
             mock.patch.object(capital, 'tap', tap), mock.patch.object(adb, 'tap_batch_small', batch), \
             mock.patch.object(capital.time, 'sleep'):
            self.assertEqual(capital._deploy_all(types.SimpleNamespace(grab=grab), {}), 0)
        self.assertEqual(sorted(spells), [(400, 360), (900, 300)])
        self.assertEqual(len(troops), 1)

    def test_clock_requires_explicit_free_action(self):
        def line(text, y, conf=93):
            return [dict(text=text, left=750, top=y, width=100, height=26, conf=conf)]
        title = line('Clock Tower (Level 7)', 104)
        free = line('Free Boost', 280)
        self.assertEqual(builder_base._free_button([title, free]), (800, 833))
        for lines in ([free], [title, free, free], [title, line('Boost', 280)],
                      [title, line('Free Boost', 280, 52)], [title, line('Boost for 20', 280)],
                      [title, line('Clock Tower Potion', 280)], [title, line('Free Boost', 90)]):
            self.assertIsNone(builder_base._free_button(lines))

    def test_clock_offer_changed(self):
        view = mock.Mock()
        view.match_template_region.return_value = (440, 310)
        view.match_template.return_value = None
        frame = np.zeros((900, 1600, 3), np.uint8)
        view.grab.side_effect = [frame, frame + 100, frame]
        with mock.patch('upgrade_ocr.locate_tesseract', return_value='test'), \
             mock.patch('upgrade_ocr.word_lines'), mock.patch.object(builder_base.time, 'sleep'), \
             mock.patch.object(builder_base, '_free_button', return_value=(810, 814)), \
             mock.patch.object(builder_base, 'tap') as tap:
            builder_base._boost_clock(view)
            tap.assert_called_once_with(440, 310)

    def test_cart_schedule(self):
        cfg = {'COLLECT_RESOURCES': True, 'BB_CART_EVERY': 2}
        self.assertEqual([i for i in range(1, 6) if builder_base._cart_due(i, cfg)], [2, 4])
        self.assertFalse(builder_base._cart_due(2, {'BB_CART_EVERY': 2}))
        self.assertFalse(builder_base._cart_due(2, {'COLLECT_RESOURCES': True}))

    def test_next_alone_does_not_start_attack(self):
        from vision import Vision
        frame = np.zeros((900, 1600, 3), np.uint8)
        view = Vision.__new__(Vision)
        view.grab = lambda: frame
        template = cv2.imread(os.path.join(ROOT, 'runtime/templates/next_button.png'), 0)
        view.templates = {'next_button': {'img': template}}
        self.assertFalse(view.has_battle_next())
        h, w = template.shape
        frame[610:610+h, 1350:1350+w] = template[:, :, None]
        self.assertTrue(view.has_battle_next())
        self.assertFalse(view.is_in_battle())


class BattleBar(unittest.TestCase):
    def test_mixed_army_without_portraits(self):
        from attack import bar, lootmax
        screen = battle()
        for x, hue, value, count in [(195, 105, 221, True), (330, 94, 210, False),
                                     (458, 126, 110, False), (592, 128, 230, True)]:
            screen[742:892, x-52:x+52] = 0
            screen[744:889, x-48:x+48] = bgr(hue, 203, value)
            if count:
                screen[749:768, x+14:x+44] = 255
        slots = bar.slots(screen)
        self.assertEqual([s.kind for s in slots], ['troop', 'siege', 'hero', 'spell'])
        tabs, matches, scores = {}, {}, {}
        bar.supplement(tabs, matches, scores, slots)
        self.assertTrue(any(k.startswith('hero_unknown') for k in tabs))
        self.assertIn('siege_unknown', tabs)
        view = types.SimpleNamespace(tab_matches=matches, read_troop_count=lambda pos, f: None)
        extras = lootmax.find_unknown_cards(view, tabs, screen)
        self.assertEqual([(n, kind) for x, y, n, kind in extras], [(1, 'troop'), (1, 'spell')])
        self.assertFalse(bar.slots(cv2.cvtColor(cv2.cvtColor(screen, cv2.COLOR_BGR2GRAY), cv2.COLOR_GRAY2BGR)))

    def _event_cards(self):
        """A silver, an orange and a used up (dark grey) event card."""
        screen = battle()
        for x, (h, s, v) in ((195, (106, 21, 245)), (330, (18, 190, 235)), (458, (0, 0, 120))):
            screen[742:892, x-52:x+52] = 0
            screen[744:889, x-48:x+48] = bgr(h, s, v)
            screen[800:889, x-48:x+48] = bgr(105, 200, 210) if v > 200 else bgr(0, 0, 90)
            screen[749:768, x+14:x+44] = 255 if v > 200 else 150          # the count
        return screen

    def test_event_card_with_its_own_header(self):
        """Issue 57: the Cookie P.E.K.K.A has a silver header and was not taken for a card."""
        from attack import bar
        self.assertEqual([(s.x // 10, s.kind) for s in bar.slots(self._event_cards())],
                         [(19, 'troop'), (33, 'troop')])

    def test_unknown_troops_follow_the_army(self):
        from attack import lootmax
        view = types.SimpleNamespace(grab=self._event_cards)
        line = attacklogic.THREE_SIDES[0]
        for ready, wanted in ((True, [(195, 811)]), (False, [])):
            with mock.patch.object(cards, '_ready', return_value=ready), \
                    mock.patch.object(lootmax, 'find_unknown_cards',
                                      return_value=[(195, 811, 30, 'troop'), (330, 811, 2, 'spell')]), \
                    mock.patch.object(attacklogic, 'wait'), contextlib.redirect_stdout(io.StringIO()), \
                    mock.patch.object(attacklogic, 'deploy_troop') as drop:
                attacklogic.deploy_unknown_troops({}, view, line, attacklogic.closest_side_midpoint((800, 400), [line]))
            self.assertEqual([c.args[0] for c in drop.call_args_list], wanted)
            if wanted:
                self.assertEqual(len(drop.call_args.args[1]), 30)

    def test_hero_retries_and_stops_when_raised(self):
        from attack import bar
        idle, raised = battle(), battle()
        hero(idle, 400, 'bar')
        hero(raised, 400, 'ready')
        view = mock.Mock()
        view.grab.side_effect = [idle, idle, raised]
        with mock.patch.object(bar, 'slots', return_value=[bar.Slot(400, 811, 'hero', 1.)]), \
             mock.patch.object(cards, '_ready', return_value=True), \
             mock.patch.object(attacklogic.time, 'sleep'), mock.patch.object(attacklogic, 'tap'), \
             mock.patch.object(attacklogic, 'tap_raw') as drop:
            self.assertTrue(attacklogic.verified_hero(view, 'hero_unknown_400', (383, 811), (400, 400)))
            self.assertEqual(drop.call_count, 2)

    def test_blocked_edge_then_another_side(self):
        cards.reset()
        view = types.SimpleNamespace(grab=lambda: battle())
        with mock.patch.object(cards, '_ready', return_value=True), mock.patch.object(cards.time, 'sleep'), \
             mock.patch.object(attacklogic, '_red_line_points', return_value=[]), \
             mock.patch.object(cards, '_remaining', side_effect=[4, 0]), \
             mock.patch.object(attacklogic, 'deploy_troop') as drop:
            cards.set_side((800, 400), attacklogic.THREE_SIDES[0], (1250, 570))
            cards.drop_troops(view, [(None, (397, 811), 4)])
            self.assertEqual(drop.call_count, 2)
            self.assertFalse(cards._s['dead'])
        cards.stop()

    def test_speed_retries_only_when_one_is_visible(self):
        from attack import speed
        tpl = cv2.imread(os.path.join(ROOT, 'runtime/templates/fastforward.png'))
        view = types.SimpleNamespace(templates={'fastforward': {'img': tpl}})
        frame = battle()
        # The map can be green too. Bound the button by a dark rim.
        frame[455:575, 1480:1590] = 0
        frame[462:565, 1487:1584] = tpl
        fast = frame.copy()
        tile = fast[462:565, 1487:1584]
        tile[:] = 171
        tile[32:61, 21:48] = 255
        tile[37:62, 50:75] = 255
        button, tap = speed.BattleSpeed(), mock.Mock()
        with mock.patch.object(cards, '_ready', return_value=True), \
             mock.patch.object(speed.time, 'monotonic', return_value=0) as now:
            button.check(view, frame, tap)
            self.assertFalse(button.confirmed)
            now.return_value = 2
            button.check(view, frame, tap)
            now.return_value = 4
            button.check(view, fast, tap)
            self.assertTrue(button.confirmed)
            button.check(view, frame, tap)
            self.assertEqual(tap.call_count, 2)
            self.assertIsNone(speed.find_one(fast, tpl))

    def test_speed_ignores_overlays(self):
        from attack import speed
        tpl = cv2.imread(os.path.join(ROOT, 'runtime/templates/fastforward.png'))
        frame = np.zeros((900, 1600, 3), np.uint8)
        frame[462:565, 1487:1584] = tpl
        view = types.SimpleNamespace(templates={'fastforward': {'img': tpl}})
        tap = mock.Mock()
        with mock.patch.object(cards, '_ready', return_value=False):
            speed.BattleSpeed().check(view, frame, tap)
        tap.assert_not_called()


class Farming(unittest.TestCase):
    def play(self, game, cfg=None, rounds=2, minutes=120, ranked_left=0):
        """run_farming until `rounds` battles were played. Returns (what it returned, minutes, the log)."""
        clock = Clock()
        game.clock = clock

        class Enough(BaseException):
            pass

        def attack(*_a, **_k):
            if game.battles >= rounds:
                raise Enough()
            game.battles += 1
            return 'edragon'

        def pause():
            if clock.now - 1_800_000_000 > minutes * 60:
                raise Enough()

        def go_home(*_a, **_k):
            game.where = 'home'

        def gather(*_a, **_k):
            game.collected += 1
            if game.after is not None:
                game.gold = game.after

        left = [ranked_left]

        def ranked_match(*_a, **_k):
            left[0] -= 1
            game.log.append(('ranked', game.chosen[-1] if game.chosen else None))
            game.where = 'home'
            return 'attacked'

        stats = types.SimpleNamespace(gold_gained=0, elixir_gained=0, dark_gained=0, total_attacks=0,
                                      update_hourly_rates=lambda: None, record_stars=lambda *a: None,
                                      record_townhall=lambda *a: None)
        module = types.SimpleNamespace(run_attack=attack)
        farming._state_gold['until'] = 0.0
        farming._state_no_armies.clear()
        out, result = io.StringIO(), None
        settings = {'SELECTED_ATTACK_STRATEGY': 'edragon', 'SELECTED_ARMY_SLOT': 1, 'ATTACK_MIN_GOLD': 100_000,
                    'ATTACK_MIN_ELIXIR': 100_000, 'ATTACK_MIN_DARK': 0, **(cfg or {})}
        nothing = lambda *a, **k: None                                       # noqa: E731
        with contextlib.ExitStack() as stack:
            for target, name, new in (
                    ('time.time', None, clock.time), ('time.sleep', None, clock.sleep),
                    (farming, 'tap', game.tap), (farming, 'click_point', lambda _adb, *p: game.tap(*p)),
                    (farming, 'swipe', nothing), (farming, 'zoom_out', nothing), (farming, 'zoom_out_home', nothing),
                    (farming, 'resolve_reward_scene', nothing), (farming, 'dismiss_home_popups', nothing),
                    (farming, 'dismiss_home_star_bonus', nothing), (farming, 'tap_return_home', go_home),
                    (farming, '_save_frame', nothing), (farming.collect, 'run', gather),
                    (farming.collect, 'due', lambda cfg: False), (farming.smart, 'on_home', nothing),
                    (farming.scheduler, 'gate', nothing), (farming.builder_base, 'on_builder_base', nothing),
                    (farming.ranked, 'handle_battle_menu', lambda *a: 'match' if left[0] > 0 else None),
                    (farming.ranked, 'run_match', ranked_match), (farming.cards, 'play_bar', nothing),
                    (farming.cards, 'in_battle', nothing), (farming.cards, 'claim_reward', nothing),
                    (farming.battle_end, 'enabled', lambda cfg: False),
                    (farming, 'ATTACK_STRATEGY_MODULES', {'edragon': module})):
                stack.enter_context(mock.patch(target, new) if name is None else mock.patch.object(target, name, new))
            stack.enter_context(contextlib.redirect_stdout(out))
            try:
                result = farming.run_farming(None, game, stats, settings, pause, recovery=recovery)
            except Enough:
                result = 'PLAYED'
            return result, (clock.now - 1_800_000_000) / 60, out.getvalue()

    def test_rotation_visits_builder_before_switching_profile(self):
        game = Game()
        game.is_loot_full = lambda: dict(gold=True, elixir=True, dark=True)
        cfg = dict(BB_ROTATE=True, BB_ATTACKS_ENABLED=True, MULTI_VILLAGE_ENABLED=True)
        main = types.SimpleNamespace(active_profiles=['A', 'B'], current_profile_index=0,
                                     loot_full_confirmed_profiles=set())
        with mock.patch.dict(sys.modules, {'main': main}), \
                mock.patch.object(builder_base, 'run', return_value='done') as visit:
            result, _, log = self.play(game, cfg)
        self.assertEqual(result, 'PROFILE_SWITCH', log)
        visit.assert_called_once()
        self.assertEqual(game.battles, 0)

    def test_rotation_does_not_cycle_through_full_accounts(self):
        game = Game()
        game.is_loot_full = lambda: dict(gold=True, elixir=True, dark=True)
        cfg = dict(BB_ROTATE=True, BB_ATTACKS_ENABLED=True, MULTI_VILLAGE_ENABLED=True)
        main = types.SimpleNamespace(active_profiles=['A', 'B'], current_profile_index=1,
                                     loot_full_confirmed_profiles={'A'})
        with mock.patch.dict(sys.modules, {'main': main}), \
                mock.patch.object(builder_base, 'run', return_value='full'), \
                mock.patch.object(farming.scheduler, '_idle', return_value=True) as rest:
            result, _, log = self.play(game, cfg)
        self.assertEqual(result, 'RECOVERY', log)
        rest.assert_called_once()
        self.assertFalse(main.loot_full_confirmed_profiles)

    def test_normal_round(self):
        game = Game()
        result, _minutes, log = self.play(game)
        self.assertEqual((result, game.battles, game.chosen), ('PLAYED', 2, [1]), log)

    def test_home_during_the_battle(self):
        """Issue 38: the user paused, finished the battle and went home; the bot waited for the battle to end."""
        game = Game(home_after=30)
        result, minutes, log = self.play(game)
        self.assertEqual((result, game.battles), ('PLAYED', 2), log)
        self.assertIn('The village is on the screen', log)
        self.assertLess(minutes, 4, log)

    def test_village_without_saved_armies(self):
        """Issue 39: the game was restarted again and again."""
        game = Game(armies=0)
        result, minutes, log = self.play(game, rounds=3)
        self.assertEqual((result, game.battles, game.chosen), ('PLAYED', 3, []), log)
        self.assertEqual(log.count('was not found. Attacking with the army'), 1, log)
        self.assertLess(minutes, 10)

    def test_little_gold(self):
        """Discord: one mine was collected, then the bot stood still for minutes."""
        for after, loot in ((200_000, 500_000), (500, 500_000), (500, 1000)):       # the last one: poor bases as well
            game = Game(gold=500, after_collecting=after, loot=loot)
            result, minutes, log = self.play(game)
            self.assertEqual((result, game.battles), ('PLAYED', 2), log)
            self.assertGreaterEqual(game.collected, 1)
            self.assertLess(minutes, 8, log)

    def test_minimum_loot_is_a_minimum(self):
        """Issue 61: every number has to reach its minimum, on the first attack and on all later ones."""
        game = Game()
        bases = [(500_000, 500_000, 0), (3_500_000, 50_000, 0), (50_000, 3_500_000, 0), (90_000, 400_000, 0),
                 (500_000, 500_000, 0)]
        seen = []

        def loot():
            seen.append(bases[min(len(seen), len(bases) - 1)])
            return seen[-1]
        game.stable_loot_read = loot
        result, _minutes, log = self.play(game)
        self.assertEqual((result, game.battles), ('PLAYED', 2), log)
        self.assertEqual(log.count('Loot bad, skipping'), 3, log)

    def test_unread_gold_counter_keeps_the_minimum_loot(self):
        """Issue 61: a window in front of the counters was taken for an empty storage."""
        game = Game(loot=1000)
        game.read_loot = lambda: (0, 0)
        result, _minutes, log = self.play(game, minutes=15)
        self.assertEqual(game.battles, 0, log)
        self.assertNotIn('Ignoring attack filters', log)
        self.assertEqual(game.collected, 0, log)

    def test_no_loot_or_next_recovers(self):
        game = Game(loot=0)
        game.has_battle_next = mock.Mock(return_value=False)
        result, minutes, log = self.play(game)
        self.assertEqual(result, 'RECOVERY', log)
        game.has_battle_next.assert_called_once()
        self.assertEqual(game.battles, 0)

    def test_repeated_zero_loot_skips_then_attacks(self):
        game = Game()
        game.has_battle_next = mock.Mock(return_value=True)
        game.stable_loot_read = mock.Mock(side_effect=[None, (0, 0, 0), (0, 0, 0)] +
                                         [(500000, 500000, 0)] * 5)
        result, minutes, log = self.play(game)
        self.assertEqual((result, game.battles), ('PLAYED', 2), log)
        game.has_battle_next.assert_called_once()
        self.assertIn('skipping this base', log)

    def test_no_gold_for_the_search(self):
        """Nothing is found because the search cannot be paid: wait for the collectors, then try again."""
        game = Game(gold=0, finds=False)
        result, minutes, log = self.play(game, minutes=30)
        self.assertEqual(result, 'RECOVERY', log)
        self.assertGreater(minutes, 3)
        self.assertLess(minutes, 8)

    def test_army_for_ranked(self):
        """Issue 27: ranked battles with a saved army of their own, then back to the farming army."""
        game = Game()
        result, _minutes, log = self.play(game, {'RANKED_ARMY_SLOT': 2}, ranked_left=2)
        self.assertEqual((result, game.log, game.chosen), ('PLAYED', [('ranked', 2), ('ranked', 2)], [1, 2, 1]), log)
        for cfg in ({'RANKED_ARMY_SLOT': 'same'}, {}, {'RANKED_ARMY_SLOT': 2, 'SELECTED_ARMY_SLOT': 8}):
            game = Game()
            result, _minutes, log = self.play(game, cfg, ranked_left=1)
            self.assertEqual((result, len(game.log), len(set(game.chosen)) <= 1), ('PLAYED', 1, True), log)


class ConnectionTest(unittest.TestCase):
    """"Home village not recognised" leaves a picture of what the bot sees."""
    def test_picture(self):
        with tempfile.TemporaryDirectory() as folder:
            vision = types.SimpleNamespace(is_home_village=lambda: False, grab=lambda: np.zeros((90, 160, 3), np.uint8))
            home, path = startup.check_home(vision, os.path.join(folder, 'logs'))
            self.assertFalse(home)
            self.assertEqual(cv2.imread(path).shape, (90, 160, 3))
            vision.is_home_village = lambda: True
            self.assertEqual(startup.check_home(vision, folder), (True, None))


class NewBuildings(unittest.TestCase):
    """Issue 55: a row marked "New" is placed with the tick; nothing else is ever confirmed."""
    @staticmethod
    def menu(new=True, cost=(255, 255, 255)):
        screen = np.full((900, 1600, 3), 40, np.uint8)
        for i in range(2):
            y = 90 + 120 * i
            screen[y:y + 90, 1180:1596] = (100, 132, 174)
            colour = (60, 250, 170) if new and i == 0 else (255, 255, 255)
            cv2.putText(screen, 'X-Bow', (1245, y + 30), cv2.FONT_HERSHEY_SIMPLEX, .9, colour, 3)
            cv2.putText(screen, 'New', (1245, y + 60), cv2.FONT_HERSHEY_SIMPLEX, .7, colour, 2)
            cv2.putText(screen, '3520', (1460, y + 60), cv2.FONT_HERSHEY_SIMPLEX, .8, cost, 3)
        return screen

    @staticmethod
    def pair(tick=(60, 200, 90), x=700, both=True):
        screen = np.full((900, 1600, 3), (70, 150, 120), np.uint8)
        cv2.rectangle(screen, (x - 4, 296), (x + 74, 374), (20, 40, 30), -1)          # the game outlines its buttons
        cv2.rectangle(screen, (x, 300), (x + 70, 370), (40, 40, 230), -1)
        cv2.line(screen, (x + 20, 320), (x + 50, 350), (255, 255, 255), 9)
        cv2.line(screen, (x + 50, 320), (x + 20, 350), (255, 255, 255), 9)
        if both:
            cv2.rectangle(screen, (x + 126, 296), (x + 204, 374), (20, 40, 30), -1)
            cv2.rectangle(screen, (x + 130, 300), (x + 200, 370), tick, -1)
            cv2.line(screen, (x + 145, 335), (x + 160, 352), (255, 255, 255), 9)
            cv2.line(screen, (x + 160, 352), (x + 187, 317), (255, 255, 255), 9)
        return screen

    def play(self, frames, free=2, builders=(2, 1)):
        import new_buildings
        import upgrades
        taps, vision = [], types.SimpleNamespace(grab=lambda: frames[0] if len(frames) == 1 else frames.pop(0))
        counts = list(builders)
        with mock.patch.object(new_buildings, 'tap', lambda *p: taps.append(p)), \
                mock.patch.object(new_buildings, 'swipe'), mock.patch.object(new_buildings.time, 'sleep'), \
                mock.patch.object(new_buildings.cv2, 'imwrite'), mock.patch.object(upgrades, 'open_menu', return_value=True), \
                mock.patch.object(upgrades, 'close_menu'), mock.patch.dict(new_buildings._state, skip=set()), \
                mock.patch.object(new_buildings.os, 'makedirs'), \
                mock.patch.object(upgrades, '_free_count', side_effect=lambda *a: counts.pop(0) if len(counts) > 1 else counts[0]), \
                contextlib.redirect_stdout(io.StringIO()):
            return new_buildings.place(vision, 'builders', free), taps

    def test_places_it_with_the_tick(self):
        done, taps = self.play([self.menu(), self.pair(), self.menu(new=False)], free=1)
        self.assertEqual(done, 1)
        self.assertTrue(any(abs(x - 865) < 6 and abs(y - 335) < 6 for x, y in taps), taps)

    def test_spot_not_free(self):
        done, taps = self.play([self.menu(), self.pair(tick=(140, 140, 140)), self.pair(tick=(140, 140, 140)), self.menu(new=False)])
        self.assertEqual(done, 0)
        self.assertTrue(any(abs(x - 735) < 6 and abs(y - 335) < 6 for x, y in taps), taps)       # the X
        self.assertFalse(any(abs(x - 865) < 20 and abs(y - 335) < 20 for x, y in taps), taps)

    def test_nothing_else_is_confirmed(self):
        import new_buildings
        window = np.full((900, 1600, 3), 60, np.uint8)       # a window: red X in its corner, wide green button below
        cv2.rectangle(window, (1100, 200), (1160, 260), (40, 40, 230), -1)
        cv2.line(window, (1115, 215), (1145, 245), (255, 255, 255), 8)
        cv2.rectangle(window, (650, 560), (950, 660), (60, 200, 90), -1)
        cv2.putText(window, '120', (740, 625), cv2.FONT_HERSHEY_SIMPLEX, 1.4, (255, 255, 255), 5)
        self.assertIsNone(new_buildings.find_pair(window))
        self.assertIsNone(new_buildings.find_pair(self.pair(both=False)))

    def test_too_expensive_or_not_new(self):
        for frame in (self.menu(cost=(90, 90, 250)), self.menu(new=False)):
            self.assertEqual(self.play([frame])[0], 0)

    def test_upgrades_leave_new_rows_alone(self):
        import upgrades
        opened, vision = [], types.SimpleNamespace(grab=lambda: self.menu())
        with mock.patch.object(upgrades, 'open_menu', return_value=True), mock.patch.object(upgrades, 'close_menu'), \
                mock.patch.object(upgrades, 'tap'), mock.patch.object(upgrades, 'swipe'), \
                mock.patch.object(upgrades.time, 'sleep'), mock.patch.object(upgrades, '_free_count', return_value=1), \
                mock.patch.object(upgrades, '_try_card', side_effect=lambda v, s, card, *a: opened.append(card[0]) or True), \
                mock.patch.dict(upgrades._state, next_run={}, skip_rows=set(), halt_tabs={}), \
                contextlib.redirect_stdout(io.StringIO()):
            upgrades.run_tab(vision, {}, 'builders', 1)
        self.assertEqual(opened, [210])


class Treasury(unittest.TestCase):
    """Issue 58: the Clan Castle Treasury is collected when it is full enough and there is room for it."""
    @staticmethod
    def window(share):
        screen = np.full((900, 1600, 3), 225, np.uint8)
        for y1, y2 in ((226, 262), (300, 334), (380, 414)):
            screen[y1:y2, 790:1257] = 90
            screen[y1 + 14:y2 - 4, 790:790 + int(467 * share)] = (40, 190, 90)
        screen[610:705, 695:930] = (50, 200, 110)
        return screen

    def play(self, share, storages, cfg=None):
        import treasury
        taps, state = [], {'open': True}
        vision = types.SimpleNamespace(grab=lambda: self.window(share if state['open'] else 0),
                                       get_loot_bar_fill_ratios=lambda: storages, find_okay_button=lambda: None)

        def tap(x, y):
            taps.append((x, y))
            if 600 < y < 710:
                state['open'] = False
        with mock.patch.object(treasury, 'tap', tap), mock.patch.object(treasury, '_open', lambda v: self.window(share)), \
                mock.patch.object(treasury, '_is_open', lambda v, s: state['open']), \
                mock.patch.object(treasury.time, 'sleep'), mock.patch.object(treasury, '_save', return_value='x'), \
                mock.patch.dict(treasury._state), contextlib.redirect_stdout(io.StringIO()):
            return treasury.run(vision, {'TREASURY_COLLECT': True, **(cfg or {})}), taps

    def test_reads_the_bars(self):
        import treasury
        for share in (0, .31, .9, 1):
            for value in treasury.fill(self.window(share)):
                self.assertAlmostEqual(value, share, delta=.01)

    def test_collects(self):
        done, taps = self.play(.95, {'gold': .5, 'elixir': .6})
        self.assertTrue(done)
        self.assertTrue(any(abs(x - 812) < 10 and abs(y - 657) < 10 for x, y in taps), taps)
        self.assertTrue(self.play(.35, {'gold': .5, 'elixir': .6}, {'TREASURY_MIN_FILL': 30})[0])

    def test_leaves_it(self):
        for share, storages in ((.6, {'gold': .1, 'elixir': .1}), (1, {'gold': .5, 'elixir': .9}), (1, {})):
            done, taps = self.play(share, storages)
            self.assertFalse(done)
            self.assertFalse([p for p in taps if 600 < p[1] < 710 and p[0] < 1000], taps)

    def test_remembers_the_castle(self):
        import collect
        import treasury
        with tempfile.TemporaryDirectory() as folder, \
                mock.patch.object(treasury, 'PLACES_FILE', os.path.join(folder, 'logs', 'castle.json')), \
                mock.patch.object(collect, '_find_all', return_value=[(376, 238)]) as label:
            vision = types.SimpleNamespace(grab=lambda: None)
            self.assertEqual(treasury._candidates(vision), [(385, 285)])
            treasury._remember((385, 285))
            label.return_value = []
            self.assertEqual(treasury._candidates(vision), [(385, 285)])


class SeveralAccounts(unittest.TestCase):
    """Issue 20: chores had one timer for all accounts, so only the first account that was due got them."""
    def test_every_account_gets_its_chores(self):
        import capital
        import collect
        import donate
        import helperhut
        import obstacles
        import rewards
        import supertroop
        main = types.SimpleNamespace(active_profiles=['A', 'B'], current_profile_index=0)
        import treasury
        chores = [(m, 'next_run') for m in (capital, collect, donate, helperhut, obstacles, rewards, supertroop,
                                            treasury)]
        chores.append((builder_base, 'next_visit'))
        with contextlib.ExitStack() as stack:
            stack.enter_context(mock.patch.dict(sys.modules, {'main': main}))
            for module, _key in chores:
                stack.enter_context(mock.patch.dict(module._state))
            for module, key in chores:
                main.current_profile_index = 0
                module._state[key] = 2_000_000_000.0
                self.assertEqual(module._state[key], 2_000_000_000.0)
                main.current_profile_index = 1
                self.assertLess(module._state[key], 2_000_000_000.0, module.__name__)
            self.assertTrue(collect.due({'COLLECT_RESOURCES': True}))
            main.current_profile_index = 0
            self.assertFalse(collect.due({'COLLECT_RESOURCES': True}))

    def test_builder_base_visits_survive_a_restart(self):
        main = types.SimpleNamespace(active_profiles=['A', 'B'], current_profile_index=0)
        with tempfile.TemporaryDirectory() as folder, mock.patch.dict(sys.modules, {'main': main}), \
                mock.patch.object(builder_base, 'STATE_FILE', os.path.join(folder, 'logs', 'bb_state.json')), \
                mock.patch.dict(builder_base._state, clear=True):
            builder_base._state.update({'next_visit': 5.0})
            builder_base._state['next_visit'] = 100.0
            builder_base._save_state()
            state = builder_base._load_state()
            self.assertEqual(state['next_visit'], 100.0)
            main.current_profile_index = 1
            self.assertEqual(state['next_visit'], 5.0)
            with open(builder_base.STATE_FILE, 'w', encoding='utf-8') as f:
                f.write('{"next_visit": 7}')                     # the file of the versions before
            self.assertEqual(builder_base._load_state()['next_visit'], 7.0)

    def test_many_obstacles(self):
        import obstacles
        seen = [('obstacle_tree', (400 + 30 * i, 300)) for i in range(25)]
        with mock.patch.object(obstacles, '_templates', return_value={'x': 1}), \
                mock.patch.object(obstacles, 'find_obstacles', return_value=seen), \
                mock.patch.object(obstacles, '_remove_selected', return_value=True), \
                mock.patch.object(obstacles, 'tap'), mock.patch.object(obstacles.time, 'sleep'), \
                mock.patch.dict(obstacles._state), contextlib.redirect_stdout(io.StringIO()):
            self.assertEqual(obstacles.run(types.SimpleNamespace(grab=lambda: None), {}), obstacles.MAX_PER_RUN)
            self.assertLess(obstacles._state['next_run'], obstacles.time.time() + obstacles.MORE_LEFT_SECONDS + 1)


class Ranked(unittest.TestCase):
    def test_strategy_and_script(self):
        seen = {}
        found = types.SimpleNamespace(grab=lambda: None, match_template=lambda *a, **k: (1, 1),
                                      match_template_region=lambda *a, **k: (1, 1), is_in_battle=lambda: True,
                                      is_home_village=lambda: True, detect_battle_end_stars=lambda: 2)

        def module(name):
            return types.SimpleNamespace(run_attack=lambda _a, _v, cfg: seen.update(module=name, cfg=cfg))
        modules = {k: module(k) for k in ('edragon', 'dragon', 'csv')}
        for cfg, name, script in (
                ({'SELECTED_ATTACK_STRATEGY': 'dragon'}, 'dragon', 'farm'),
                ({'SELECTED_ATTACK_STRATEGY': 'dragon', 'RANKED_ATTACK_STRATEGY': 'same'}, 'dragon', 'farm'),
                ({'SELECTED_ATTACK_STRATEGY': 'csv', 'RANKED_ATTACK_STRATEGY': 'same', 'RANKED_CSV_SCRIPT': 'old'},
                 'csv', 'farm'),
                ({'SELECTED_ATTACK_STRATEGY': 'dragon', 'RANKED_ATTACK_STRATEGY': 'csv', 'RANKED_CSV_SCRIPT': 'stars'},
                 'csv', 'stars')):
            cfg = dict(cfg, CSV_ATTACK_SCRIPT='farm')
            with mock.patch.object(ranked, 'tap', lambda *a: None), mock.patch.object(ranked, 'zoom_out', lambda: True), \
                    mock.patch('time.sleep', lambda s: None), \
                    mock.patch.object(ranked.cards, 'fight', lambda v, attack, *a: attack() or True), \
                    mock.patch('actions.tap_return_home', lambda *a: None), contextlib.redirect_stdout(io.StringIO()):
                self.assertEqual(ranked.run_match(None, found, cfg, modules), 'attacked')
            self.assertEqual((seen['module'], seen['cfg']['CSV_ATTACK_SCRIPT']), (name, script))
            self.assertEqual(cfg['CSV_ATTACK_SCRIPT'], 'farm')          # the farming settings stay as they are


class Recovery(unittest.TestCase):
    """Issue 38: the "Run recovery" button."""
    def tearDown(self):
        control.BotControl.recovery_requested, control.BotControl.recovery_thread = False, None

    def test_request_ends_what_runs(self):
        import main
        ran = []
        with mock.patch.object(main.recovery, 'run', lambda *a, **k: ran.append(k)), \
                mock.patch('time.sleep', lambda s: None), contextlib.redirect_stdout(io.StringIO()):
            def work():
                control.BotControl.request_recovery()
                try:
                    adb.check_stop()
                except Exception:                         # a step that swallows every error must not stop it
                    self.fail('swallowed')
                self.fail('went on')
            self.assertEqual(main._until_recovery(work, None, None), 'REQUESTED')
            self.assertEqual(main._until_recovery(lambda: 'RECOVERY', None, None), 'RECOVERY')
        self.assertEqual(ran, [{'manual': True}])
        self.assertFalse(control.BotControl.recovery_requested)
        adb.check_stop()                                  # nothing is raised afterwards

    def test_other_threads_are_left_alone(self):
        control.BotControl.recovery_thread = threading.get_ident()
        control.BotControl.request_recovery()
        errors = []

        def other():
            try:
                adb.check_stop()
            except BaseException as e:
                errors.append(e)
        t = threading.Thread(target=other)
        t.start()
        t.join()
        self.assertEqual(errors, [])
        with self.assertRaises(control.RecoveryRequested):
            adb.check_stop()

    def test_on_the_village_no_restart(self):
        calls = []
        fake = types.SimpleNamespace(launch_app=lambda p: calls.append(p), force_stop=lambda p: calls.append(p))
        vision = types.SimpleNamespace(is_home_village=lambda: True, find_error_dialog=lambda: None)
        with mock.patch('time.sleep', lambda s: None), contextlib.redirect_stdout(io.StringIO()):
            recovery.run(fake, vision, lambda: None, manual=True)
        self.assertEqual(calls, [])


CONF = '''bst.enable_adb_access="{on}"
bst.installed_images="Pie64,Rvc64"
bst.instance.Pie64.adb_port="5555"
bst.instance.Pie64.status.adb_port="{status}"
bst.instance.Rvc64.adb_port="5575"
bst.instance.Rvc64.status.adb_port="0"
'''


class Ports(unittest.TestCase):
    """Discord: "nothing answering at 127.0.0.1:5555" with ADB switched on in BlueStacks."""
    def conf(self, status='5565', on='1'):
        path = WORK / 'bluestacks.conf'
        path.write_text(CONF.format(status=status, on=on), encoding='utf-8')
        return mock.patch.object(startup, 'BLUESTACKS_CONF', path)

    def test_ports_from_the_settings_file(self):
        with self.conf():
            self.assertEqual(startup.bluestacks_ports(), ([5565, 5555, 5575], False))
            self.assertEqual(startup.bluestacks_windows(), [(5555, 5565), (5575, 0)])
        with self.conf(on='0'):
            self.assertTrue(startup.bluestacks_ports()[1])
        with mock.patch.object(startup, 'bluestacks_conf', lambda: None):
            self.assertEqual(startup.bluestacks_ports(), ([], False))

    def find(self, windows, games=(), taken=(), wrong=5555, emulator='bluestacks', known=((5555, 5565), (5575, 0))):
        def preset(serial):
            port = int(serial.split(':')[1])
            return ('bluestacks' if port < 6000 else 'memu'), '127.0.0.1', str(port)
        with mock.patch.object(devices, 'scan', lambda a: [(f'127.0.0.1:{p}', 'x') for p in windows]), \
                mock.patch.object(devices, 'preset_for', preset), \
                mock.patch.object(startup, 'bluestacks_windows', lambda: list(known)), \
                mock.patch.object(devices, '_run', lambda cmd: 'package:/x' if int(cmd[2].split(':')[1]) in games else ''):
            return devices.find_port('adb', emulator, wrong, taken)

    def test_only_without_doubt(self):
        self.assertEqual(self.find([5565]), '5565')
        self.assertEqual(self.find([5565, 21503]), '5565')                     # MEmu is another emulator
        self.assertIsNone(self.find([21503]))
        self.assertIsNone(self.find([]))
        self.assertEqual(self.find([5565, 5575], games=(5565, 5575)), '5565')  # BlueStacks says where it went
        self.assertIsNone(self.find([5565], taken=('5565',)))                  # another bot of the farm
        one = ((5555, 5585),)                                                  # a single window, an old port
        self.assertEqual(self.find([5585], wrong=5565, known=one), '5585')

    def test_never_to_another_village(self):
        """The window of the bot is closed or still starting, and another one is open."""
        self.assertIsNone(self.find([5575], known=((5555, 5555), (5575, 5575))))
        self.assertIsNone(self.find([5575], known=((5555, 0), (5575, 5575))))
        self.assertIsNone(self.find([5575], known=((5555, 5565), (5575, 5575))))
        self.assertIsNone(self.find([5575], wrong=5595, known=((5555, 5565), (5575, 5575))))
        self.assertIsNone(self.find([5565], known=()))                          # no file: it cannot be known
        self.assertIsNone(self.find([21513], wrong=21503, emulator='memu'))
        self.assertEqual(self.find([21513], wrong=5555, emulator='memu'), '21513')      # never a MEmu port
        self.assertIsNone(self.find([21503, 21513], games=(21503, 21513), wrong=5555, emulator='memu'))
        self.assertEqual(self.find([21503, 21513], games=(21513,), wrong=5555, emulator='memu'), '21513')

    def test_the_message_names_the_other_window(self):
        clock, out = Clock(), io.StringIO()
        empty = types.SimpleNamespace(returncode=0, stderr='', stdout='List of devices attached\n')
        with mock.patch.object(devices, 'find_port', lambda *a: None), mock.patch('time.time', clock.time), \
                mock.patch('time.sleep', clock.sleep), mock.patch.object(adb, '_require_adb_path', lambda: 'adb'), \
                mock.patch.object(adb, '_read_adb_device_states', lambda *a, **k: {}), \
                mock.patch.object(adb, 'connect_emulator', lambda: None), mock.patch.object(adb, '_bot_running', lambda: True), \
                mock.patch.object(adb, '_run_subprocess', lambda *a, **k: empty), contextlib.redirect_stdout(out), \
                mock.patch.object(devices, 'scan', lambda a: [('127.0.0.1:5575', 'BlueStacks #2')]):
            with self.assertRaisesRegex(RuntimeError, '127.0.0.1:5575'):
                adb.wait_for_device(timeout=60)

    def test_the_bot_goes_there_and_remembers(self):
        saved, clock, port = {}, Clock(), adb.ADB_PORT
        states = lambda *a, **k: {'127.0.0.1:5565': 'device'} if str(adb.ADB_PORT) == '5565' else {}     # noqa: E731
        listed = lambda *a, **k: types.SimpleNamespace(returncode=0, stderr='', stdout='List of devices attached\n' + ''.join(     # noqa: E731,E501
            f'{serial}\t{state}\n' for serial, state in states().items()))
        manager = types.SimpleNamespace(load=lambda: {}, save=lambda cfg: saved.update(cfg))
        name = adb.EMULATOR_NAME
        try:
            adb.set_port('5555')
            adb.EMULATOR_NAME = 'bluestacks'
            out = io.StringIO()
            with mock.patch.object(devices, 'find_port', lambda *a: '5565'), mock.patch('time.time', clock.time), \
                    mock.patch('time.sleep', clock.sleep), mock.patch.object(adb, '_require_adb_path', lambda: 'adb'), \
                    mock.patch.object(adb, '_read_adb_device_states', states), mock.patch.object(adb, 'connect_emulator', lambda: None), \
                    mock.patch.object(adb, '_bot_running', lambda: True), mock.patch.object(adb, '_run_subprocess', listed), \
                    mock.patch('profiles.config_manager.ConfigManager', lambda: manager), contextlib.redirect_stdout(out):
                try:
                    adb.wait_for_device(timeout=60)
                except RuntimeError as e:
                    self.fail(f'{e}\n{out.getvalue()}')
            self.assertEqual((str(adb.ADB_PORT), saved.get('EMULATOR_PORT')), ('5565', '5565'))
        finally:
            adb.EMULATOR_NAME = name
            adb.set_port(port)


class Walls(unittest.TestCase):
    """Discord: the search for a wall took 9 minutes."""
    def search(self, pages, minutes_per_look=0.0):
        clock, state = Clock(), {'page': 0, 'swipes': 0}

        def grab():
            clock.sleep(minutes_per_look * 60)
            screen = np.zeros((900, 1600, 3), np.uint8)
            for i in range(30):
                cv2.putText(screen, f'{state["page"]} row {i}', (500, 30 * i), 0, 1, (255, 255, 255), 2)
            return screen

        def move(step):
            state['swipes'] += 1
            state['page'] = max(0, min(pages - 1, state['page'] + step))
        vision = types.SimpleNamespace(grab=grab, find_wall_upgrade=lambda: None)
        with mock.patch('time.time', clock.time), mock.patch('time.sleep', clock.sleep), \
                mock.patch.object(walls, 'should_scroll_wall_list', lambda v: True), \
                mock.patch.object(walls, '_scroll_wall_list_down', lambda d: move(1)), \
                mock.patch.object(walls, '_scroll_wall_list_up', lambda d: move(-1)), \
                contextlib.redirect_stdout(io.StringIO()):
            result = walls.find_wall_entry(None, vision, open_menu=lambda: None)
        return result, clock.now - 1_800_000_000, state['swipes']

    def test_short_list(self):
        result, seconds, swipes = self.search(1)
        self.assertNotIsInstance(result, tuple)
        self.assertLess(seconds, 40)
        self.assertLessEqual(swipes, 8)

    def test_slow_pc(self):
        _result, seconds, _swipes = self.search(6, minutes_per_look=0.05)
        self.assertLess(seconds, walls.WALL_SEARCH_SECONDS + 60)


class Order(unittest.TestCase):
    """Issue 24: heroes or the Town Hall before everything else."""
    def test_names(self):
        heroes = planner.first_names({'SMART_UPGRADE_ORDER': 'heroes'}, 'builders')
        self.assertIn('Archer Queen', heroes)
        self.assertEqual(planner.first_names({'SMART_UPGRADE_ORDER': 'townhall'}, 'builders'), ['Town Hall'])
        for cfg, tab in (({}, 'builders'), ({'SMART_UPGRADE_ORDER': 'cheapest'}, 'builders'),
                         ({'SMART_UPGRADE_ORDER': 'heroes'}, 'lab'), ({'SMART_UPGRADE_ORDER': 'heroes'}, 'bb_builders'),
                         ({'SMART_UPGRADE_ORDER': 'heroes', 'UPGRADE_PICK_BUILDINGS': 'Cannon'}, 'builders')):
            self.assertEqual(planner.first_names(cfg, tab), [], (cfg, tab))
        self.assertEqual(planner.first_names({'SMART_UPGRADE_ORDER': 'heroes',
                                              'UPGRADE_PICK_BUILDINGS': 'Cannon, Grand Warden'}, 'builders'), ['Grand Warden'])

    def test_two_looks(self):
        for free, first, runs in ((3, 1, [('Archer', 3), ('', 2)]), (1, 1, [('Archer', 1)]), (2, 0, [('Archer', 2), ('', 2)])):
            seen = []

            def one(_vision, cfg, _kind, left=None, _dry=False):
                seen.append((cfg.get('UPGRADE_PICK_BUILDINGS', '')[15:21], left))
                return first if len(seen) == 1 else 0
            cfg = {'SMART_UPGRADE_ORDER': 'heroes'}
            with mock.patch.object(upgrades, '_run_tab', one), contextlib.redirect_stdout(io.StringIO()):
                upgrades.run_tab(None, cfg, 'builders', free)
            self.assertEqual(seen, runs)
            self.assertNotIn('UPGRADE_PICK_BUILDINGS', cfg)


class Rotation(unittest.TestCase):
    def test_off_by_default_and_only_modes_win(self):
        enabled = farming.village_rotation.enabled
        self.assertFalse(enabled({'BB_ATTACKS_ENABLED': True}))
        cfg = dict(BB_ROTATE=True, BB_ATTACKS_ENABLED=True)
        self.assertTrue(enabled(cfg))
        for mode in (dict(BB_ONLY=True), dict(DONATE_ONLY=True), dict(CLAN_GAMES=True, CG_ONLY=True),
                     dict(BB_ATTACKS_ENABLED=False)):
            self.assertFalse(enabled(dict(cfg, **mode)))

    def test_separate_timers_exclude_capital(self):
        now = [0]
        with mock.patch('time.monotonic', lambda: now[0]):
            rotation = farming.village_rotation.Rotation(dict(BB_HOME_MINUTES=15, BB_VISIT_MINUTES=10))
            now[0] += 300
            with rotation.capital_visit():
                now[0] += 1200
            now[0] += 599
            self.assertFalse(rotation.home_due())
            now[0] += 1
            self.assertTrue(rotation.home_due())
            rotation.start_builder()
            now[0] += 599
            self.assertFalse(rotation.builder_due())
            now[0] += 1
            self.assertTrue(rotation.builder_due())

    def test_both_configured_capacities_must_be_reached(self):
        rotation = farming.village_rotation.Rotation(dict(BB_GOLD_CAP=3000, BB_ELIXIR_CAP=2000))
        vision = mock.Mock()
        vision.read_loot.side_effect = [None, (3000, 1999), (3100, 2000)]
        self.assertFalse(rotation.builder_full(vision))
        self.assertFalse(rotation.builder_full(vision))
        self.assertTrue(rotation.builder_full(vision))
        self.assertFalse(farming.village_rotation.Rotation({}).builder_full(vision))

    def test_timed_battles_finish_before_returning_home(self):
        now = [0]
        def attack(*args, **kwargs):
            now[0] += 35
            return True
        cfg = dict(BB_VISIT_MINUTES=1, BB_ATTACKS_PER_VISIT=1)
        stats = types.SimpleNamespace(total_attacks=0)
        with contextlib.ExitStack() as stack:
            stack.enter_context(mock.patch('time.monotonic', lambda: now[0]))
            stack.enter_context(contextlib.redirect_stdout(io.StringIO()))
            stack.enter_context(mock.patch.object(farming.scheduler, 'gate', return_value=None))
            for name in ('go_to_builder_base', '_save_state', '_dismiss_bonus', '_bb_chores',
                         '_notify_battle', '_wait', '_bb_collect_after', 'go_home'):
                stack.enter_context(mock.patch.object(builder_base, name, return_value=True))
            stack.enter_context(mock.patch.object(builder_base, 'attack_once', attack))
            stack.enter_context(mock.patch.dict(builder_base._state))
            rotation = farming.village_rotation.Rotation(cfg)
            self.assertEqual(builder_base.run(None, None, cfg, rotation=rotation, stats=stats), 'done')
            self.assertEqual(stats.total_attacks, 2)
            self.assertEqual(now[0], 70)
            self.assertEqual(builder_base.run(None, None, cfg), 'done')
            self.assertEqual(now[0], 105)  # ordinary visits still respect the count


class Settings(unittest.TestCase):
    def test_every_new_setting_is_complete(self):
        import defaults
        from crb import schema
        shown = {k for page in schema.PAGES for k in str(page).replace("'", ' ').replace(',', ' ').split()}
        for key in ('CG_PICK', 'CG_MIN_POINTS', 'CG_FIRST', 'CG_NOTHING', 'CG_WAITING', 'CG_LOOK_MINUTES', 'CG_STOP_AT',
                    'HERO_ABILITY_AGAIN', 'RANKED_ATTACK_STRATEGY', 'RANKED_CSV_SCRIPT', 'RANKED_ARMY_SLOT', 'BB_DEPLOY',
                    'BB_TROOP_ABILITY_SECONDS', 'BB_ROTATE', 'BB_HOME_MINUTES', 'BB_VISIT_MINUTES',
                    'BB_GOLD_CAP', 'BB_ELIXIR_CAP'):
            meta = schema.BY_KEY[key]
            self.assertIn(key, shown)
            self.assertTrue(meta['help'], key)
            if key != 'RANKED_CSV_SCRIPT':
                self.assertEqual(getattr(defaults, key), meta['default'], key)
            if meta.get('choices'):
                self.assertIn(meta['default'], [value for value, _label in meta['choices']], key)


if __name__ == '__main__':
    unittest.main(verbosity=2)
