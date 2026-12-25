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


class Settings(unittest.TestCase):
    def test_every_new_setting_is_complete(self):
        import defaults
        from crb import schema
        shown = {k for page in schema.PAGES for k in str(page).replace("'", ' ').replace(',', ' ').split()}
        for key in ('CG_PICK', 'CG_MIN_POINTS', 'CG_FIRST', 'CG_NOTHING', 'CG_WAITING', 'CG_LOOK_MINUTES', 'CG_STOP_AT',
                    'HERO_ABILITY_AGAIN', 'RANKED_ATTACK_STRATEGY', 'RANKED_CSV_SCRIPT', 'RANKED_ARMY_SLOT', 'BB_DEPLOY',
                    'BB_TROOP_ABILITY_SECONDS'):
            meta = schema.BY_KEY[key]
            self.assertIn(key, shown)
            self.assertTrue(meta['help'], key)
            if key != 'RANKED_CSV_SCRIPT':
                self.assertEqual(getattr(defaults, key), meta['default'], key)
            if meta.get('choices'):
                self.assertIn(meta['default'], [value for value, _label in meta['choices']], key)


if __name__ == '__main__':
    unittest.main(verbosity=2)
