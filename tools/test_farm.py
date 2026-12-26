"""Quick checks for the extra bots of a farm (START, STOP, closing). No game or emulator needed: small
stand-in programs play the extra bots.

    python tools/test_farm.py
"""
import json
import os
import shutil
import sys
import tempfile
import threading
import time
import unittest
from pathlib import Path

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, os.path.join(ROOT, 'source'))
os.environ.pop('CRB_INSTANCE_DIR', None)

from smart import farm                        # noqa: E402

BOT = '''import os, sys, time
sys.path.insert(0, {source!r})
from smart import farm
inst = os.environ['CRB_INSTANCE_DIR']
def note(text):
    with open(os.path.join(inst, 'heard.txt'), 'a') as f:
        f.write(text + '\\n')
note('open ' + ' '.join(sys.argv[1:]))
end = time.time() + 60
while time.time() < end:
    word = farm.take_command()
    if word and not os.path.exists(os.path.join(inst, 'deaf')):
        note(word)
        if word == 'close':
            break
    time.sleep(0.05)
'''


class Farm(unittest.TestCase):
    def setUp(self):
        self.root = Path(tempfile.mkdtemp(prefix='crb_farm_'))
        (self.root / 'run_bot.py').write_text(BOT.format(source=os.path.join(ROOT, 'source')), encoding='utf-8')
        os.environ['CRB_MAIN_RUNTIME'] = str(self.root)
        farm._procs.clear()

    def tearDown(self):
        farm.close_all(1)
        os.environ.pop('CRB_MAIN_RUNTIME', None)
        shutil.rmtree(self.root, ignore_errors=True)

    def heard(self, name, count):
        """The first `count` things this bot noted (waits for them)."""
        path, end = self.root / 'instances' / name / 'heard.txt', time.time() + 15
        lines = []
        while time.time() < end:
            lines = path.read_text().split('\n')[:-1] if path.exists() else []
            if len(lines) >= count:
                break
            time.sleep(0.05)
        return lines

    def test_names_and_ports(self):
        self.assertEqual(farm.parse('second=5557, Mumu Player 12=16416; bad', quiet=True),
                         [('second', '5557'), ('Mumu_Player_12', '16416')])
        self.assertEqual(farm.parse('LDPlayer=5557, ldplayer=5559, LDPlayer=5561'),
                         [('LDPlayer', '5557'), ('ldplayer_2', '5559'), ('LDPlayer_3', '5561')])

    def test_start_stop_start_close(self):
        first = farm.launch('a=5557, b=5559')
        self.assertTrue(all(isinstance(r, int) for _n, _p, r in first), first)
        self.assertEqual(self.heard('a', 1), ['open --autostart'])
        self.heard('b', 1)
        self.assertEqual(farm.stop_all(), ['a', 'b'])
        self.assertEqual(self.heard('a', 2)[1:], ['stop'])
        again = farm.launch('a=5557, b=5559')                   # the same bots go on, no second ones
        self.assertTrue(all('already running' in str(r) for _n, _p, r in again), again)
        self.assertEqual(self.heard('b', 3)[1:], ['stop', 'start'])
        farm.close_all()
        self.assertEqual(self.heard('a', 4)[-1], 'close')
        self.assertEqual(farm.running(), [])

    def test_app_opened_again_knows_its_bots(self):
        farm.launch('a=5557')
        self.heard('a', 1)
        farm._procs.clear()                                     # what a new main app knows: nothing
        self.assertIn('already running', farm.launch('a=5557')[0][2])
        self.assertEqual(farm.running(), ['a'])

    def test_number_of_an_ended_bot_given_to_another_program(self):
        folder = self.root / 'instances' / 'a'
        folder.mkdir(parents=True)
        (folder / 'running').write_text(json.dumps({'pid': os.getpid(), 'port': '5557', 'created': 1.0}))
        self.assertEqual(farm.running(), [])
        self.assertIsInstance(farm.launch('a=5557')[0][2], int)

    def test_one_bot_per_emulator(self):
        out = farm.launch('main=5555, a=5557, same=5557', main_port='5555')
        self.assertEqual([isinstance(r, int) for _n, _p, r in out], [False, True, False])
        self.assertEqual(farm.running(), ['a'])

    def test_changed_port(self):
        farm.launch('a=5557')
        self.heard('a', 1)
        self.assertIsInstance(farm.launch('a=5561')[0][2], int)
        self.assertEqual(self.heard('a', 3), ['open --autostart', 'close', 'open --autostart'])
        cfg = json.loads((self.root / 'instances' / 'a' / 'profiles' / 'config.json').read_text(encoding='utf-8'))
        self.assertEqual(cfg['EMULATOR_PORT'], '5561')

    def test_stop_while_still_starting(self):
        started, go_on, real = threading.Event(), threading.Event(), farm.prepare

        def slow(*a):
            inst = real(*a)
            started.set()
            go_on.wait(10)
            return inst
        farm.prepare = slow
        try:
            out = []
            t = threading.Thread(target=lambda: out.extend(farm.launch('a=5557, b=5559')))
            t.start()
            started.wait(10)
            farm.stop_all()
            go_on.set()
            t.join(15)
        finally:
            farm.prepare = real
        self.assertEqual((out, farm.running()), ([], []))

    def test_bot_that_does_not_listen_is_ended(self):
        farm.launch('a=5557')
        self.heard('a', 1)
        (self.root / 'instances' / 'a' / 'deaf').write_text('')
        t = time.time()
        farm.close_all(1)
        self.assertLess(time.time() - t, 6)
        self.assertEqual(farm.running(), [])

    def test_forced_close_waits_for_process_exit(self):
        from unittest.mock import MagicMock, patch
        import psutil
        process = MagicMock()
        process.children.return_value = []
        # Model the interval on Windows between requesting termination and exit.
        waits = [([], [process]), ([process], [])]
        with patch.object(farm, '_alive', return_value=(123, '5557', False)), \
                patch.object(farm, 'tell'), patch.object(psutil, 'Process', return_value=process), \
                patch.object(psutil, 'wait_procs', side_effect=waits) as wait:
            farm._end(['a'], seconds=1)
        process.kill.assert_called_once()
        self.assertEqual(wait.call_count, 2)
        self.assertEqual(wait.call_args.args[0], [process])
        self.assertGreater(wait.call_args.kwargs['timeout'], 0)

    def test_changed_port_cannot_replace_a_process_that_survived_kill(self):
        from unittest.mock import MagicMock, patch
        import psutil
        process = MagicMock()
        process.children.return_value = []
        farm._procs['a'] = process
        with patch.object(farm, '_alive', return_value=(123, '5557', False)), \
                patch.object(farm, 'tell'), patch.object(psutil, 'Process', return_value=process), \
                patch.object(psutil, 'wait_procs', return_value=([], [process])), \
                patch.object(farm, 'prepare') as prepare:
            result = farm.launch('a=5561')
        prepare.assert_not_called()
        self.assertIn('still closing', result[0][2])
        self.assertIs(farm._procs['a'], process)

    def test_start_while_the_old_ones_still_close(self):
        first = farm.launch('a=5557')[0][2]
        self.heard('a', 1)
        (self.root / 'instances' / 'a' / 'deaf').write_text('')      # takes the full second to close
        t = threading.Thread(target=farm.close_all, args=(1,))
        t.start()
        time.sleep(0.3)
        second = farm.launch('a=5557')[0][2]
        t.join(10)
        self.assertIsInstance(second, int)
        self.assertNotEqual(first, second)
        self.assertEqual(farm.running(), ['a'])

    def test_extra_bot_is_not_in_charge(self):
        farm.launch('a=5557')
        self.heard('a', 1)
        farm._procs.clear()
        os.environ['CRB_INSTANCE_DIR'] = str(self.root / 'instances' / 'b')
        try:
            farm.stop_all()
            farm.close_all(1)
        finally:
            del os.environ['CRB_INSTANCE_DIR']
        self.assertEqual(farm.running(), ['a'])


if __name__ == '__main__':
    unittest.main(warnings='ignore')
