"""Quick checks that a bot opens and closes only its own emulator window (Windows). No emulator needed:
small stand-in programs with the emulators' file names are built with the C# compiler Windows comes with.

    python tools/test_emulators.py                 (all; every check runs in a process of its own)
    python tools/test_emulators.py LDPlayer.test_x  (one)
"""
import json
import os
import shutil
import subprocess
import sys
import tempfile
import time
import unittest
from pathlib import Path

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
CSC = r'C:\Windows\Microsoft.NET\Framework64\v4.0.30319\csc.exe'
FOLDER = Path(tempfile.mkdtemp(prefix='crb_emu_'))
os.environ['APP_LAUNCH_DIR'] = str(FOLDER / 'app')
os.environ.pop('CRB_INSTANCE_DIR', None)
os.environ['CRB_MAIN_RUNTIME'] = str(FOLDER / 'app')
(FOLDER / 'app').mkdir()
LD = 45001 + 200 * int(os.environ.get('CRB_TEST_NUMBER', '0'))      # every check has its own ports
BS = LD + 100
(FOLDER / 'ports.txt').write_text(f'{LD} {BS}')
sys.path[:0] = [os.path.join(ROOT, 'source'), os.path.join(ROOT, 'source', 'ui')]

import psutil                                 # noqa: E402

import adb                                    # noqa: E402
import startup                                # noqa: E402
from smart import farm                        # noqa: E402

STAND_IN = r'''
using System; using System.Diagnostics; using System.IO; using System.Net; using System.Net.Sockets; using System.Threading;
class StandIn {
    static string dir;
    static string F(string name) { return Path.Combine(dir, name); }
    static int Port(int i) { return int.Parse(File.ReadAllText(F(@"..\ports.txt")).Split(' ')[i]); }
    static bool Alive(int pid) { try { return !Process.GetProcessById(pid).HasExited; } catch { return false; } }
    static string[] Pids(string n) {                 // of window n; none while it is closed or just opening
        try { string[] p = File.ReadAllText(F("window" + n)).Split(' '); if (p.Length == 2 && Alive(int.Parse(p[0]))) return p; } catch {}
        return new string[] { "-1", "-1" };
    }
    static void Play(int port) {
        if (port > 0) new TcpListener(IPAddress.Loopback, port).Start();
        Thread.Sleep(150000);
    }
    static int Main(string[] a) {
        string me = Process.GetCurrentProcess().MainModule.FileName;
        dir = Path.GetDirectoryName(me);
        switch (Path.GetFileNameWithoutExtension(me).ToLower()) {
        case "ldconsole":
            if (a[0] == "list2")
                foreach (string row in File.ReadAllLines(F("instances.txt"))) {
                    string[] p = Pids(row.Split(',')[0]);
                    Console.WriteLine(row + "," + (p[0] != "-1" ? "132,264,1," : "0,0,0,") + p[0] + "," + p[1] + ",1600,900,300");
                }
            else if (a[0] == "launch") Process.Start(F("dnplayer.exe"), a[2]);
            else if (a[0] == "quit" && !File.Exists(F("hung" + a[2])))
                foreach (string p in Pids(a[2]))
                    try { Process.GetProcessById(int.Parse(p)).Kill(); } catch {}
            return 0;
        case "dnplayer":
            string number = a.Length > 0 ? a[0] : "0";
            Process v = Process.Start(new ProcessStartInfo(F("Ld9BoxHeadless.exe"), number) { UseShellExecute = false });
            File.WriteAllText(F("window" + number), Process.GetCurrentProcess().Id + " " + v.Id);
            Play(0); return 0;
        case "ld9boxheadless": Play(Port(0) + 2 * int.Parse(a[0])); return 0;
        case "hd-player":
            string name = a.Length > 1 ? a[1] : "Pie64";
            File.WriteAllText(F("opened " + Process.GetCurrentProcess().Id + " " + name), "");
            Play(File.Exists(F("no_ports")) ? 0 : Port(1) + (name == "Pie64" ? 0 : 10)); return 0;
        }
        return 1;
    }
}'''


def build():
    (FOLDER / 'standin.cs').write_text(STAND_IN, encoding='utf-8')
    exe = FOLDER / 'standin.exe'
    # winexe: a console program would open a console window at every start
    subprocess.run([CSC, '/nologo', '/target:winexe', f'/out:{exe}', str(FOLDER / 'standin.cs')], check=True,
                   stdout=subprocess.DEVNULL, creationflags=subprocess.CREATE_NO_WINDOW)
    for name in ('ld/ldconsole', 'ld/dnplayer', 'ld/Ld9BoxHeadless', 'bs/HD-Player'):
        path = FOLDER / f'{name}.exe'
        path.parent.mkdir(exist_ok=True)
        shutil.copy(exe, path)


def is_ours(proc):
    try:
        return proc.exe().lower().startswith(str(FOLDER).lower())
    except psutil.Error:
        return False


def ours():
    """The stand-ins that are open (psutil processes: equal only when the start time is the same too)."""
    psutil.process_iter.cache_clear()
    names = ('ldconsole.exe', 'dnplayer.exe', 'ld9boxheadless.exe', 'hd-player.exe')
    return {p for p in psutil.process_iter(['name']) if (p.info['name'] or '').lower() in names and is_ours(p)}


def end_all():
    for proc in ours():
        try:
            proc.kill()
        except psutil.Error:
            pass
    wait(lambda: not ours())


def wait(cond, seconds=15):
    end = time.time() + seconds
    while not cond():
        if time.time() > end:
            raise AssertionError('waited too long')
        time.sleep(0.05)


@unittest.skipUnless(os.name == 'nt' and os.path.exists(CSC), 'needs Windows')
class Base(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        if not (FOLDER / 'standin.exe').exists():
            build()

    def setUp(self):
        end_all()
        for left in list((FOLDER / 'ld').glob('hung*')) + list((FOLDER / 'ld').glob('window*')) \
                + list((FOLDER / 'bs').glob('opened*')) + [FOLDER / 'bs' / 'no_ports', FOLDER / 'app' / 'bot.config']:
            left.unlink(missing_ok=True)
        startup.LD_FIRST_PORT = LD
        startup._EXE_CACHE.update(ldplayer=str(FOLDER / 'ld' / 'dnplayer.exe'), bluestacks=str(FOLDER / 'bs' / 'HD-Player.exe'))
        startup.BOT_CONFIG_PATH = FOLDER / 'app' / 'bot.config'
        self.sleep, startup.time = startup.time, type('T', (), {'time': time.time, 'sleep': lambda s: time.sleep(min(s, 0.2))})
        self.farm_ports, startup._farm_ports = startup._farm_ports, lambda: {LD, BS}      # the other bots
        # never look at, let alone close, a real emulator of the person who runs this
        self.processes = real = startup._emulator_processes
        startup._emulator_processes = lambda key: tuple([p for p in part if is_ours(p)] for part in real(key))

    def tearDown(self):
        startup.time, startup._farm_ports, startup._emulator_processes = self.sleep, self.farm_ports, self.processes
        os.environ.pop('CRB_INSTANCE_DIR', None)
        end_all()


class LDPlayer(Base):
    def setUp(self):
        super().setUp()
        (FOLDER / 'ld' / 'instances.txt').write_text('0,LDPlayer\n1,second, with a comma\n2,LDPlayer-2\n', encoding='utf-8')
        self.config = FOLDER / 'ld' / 'vms' / 'config'
        self.config.mkdir(parents=True, exist_ok=True)
        for n in range(3):
            (self.config / f'leidian{n}.config').write_text(json.dumps({'basicSettings.adbDebug': 0, 'mine': n}))

    def open(self, *numbers):
        for n in numbers:
            subprocess.Popen([str(FOLDER / 'ld' / 'dnplayer.exe'), str(n)])
        wait(lambda: all(len(self.pids().get(n, [])) == 2 and startup._port_answers(LD + 2 * n) for n in numbers))
        return self.pids()

    def pids(self):
        return startup._ld_windows(str(FOLDER / 'ld' / 'ldconsole.exe'))

    def test_rows_of_both_versions(self):
        me = str(os.getpid())
        rows = f'0,LDPlayer,2032678,1704928,1,{me},{me}\n1,LDPlayer-1,0,0,0,-1,-1\n2,a,b,132,264,1,{me},{me},1600,900,300\n'
        real = startup.subprocess.run
        startup.subprocess.run = lambda *a, **k: subprocess.CompletedProcess(a, 0, rows.encode())
        try:
            self.assertEqual(self.pids(), {0: [int(me)] * 2, 1: [], 2: [int(me)] * 2})
        finally:
            startup.subprocess.run = real

    def test_recovery_restarts_only_its_own_window(self):
        for hung in (False, True):
            with self.subTest(hung=hung):
                end_all()
                before = self.open(0, 1, 2)
                if hung:
                    (FOLDER / 'ld' / 'hung1').write_text('')
                    startup_stop = startup.stop_emulator
                    startup.stop_emulator = lambda key, **k: startup_stop(key, 2, **k)
                adb.set_port(str(LD + 2))
                try:
                    self.assertTrue(startup.restart_emulator_for_recovery('ldplayer'))
                finally:
                    if hung:
                        startup.stop_emulator = startup_stop
                wait(lambda: len(self.pids()[1]) == 2)
                after = self.pids()
                self.assertEqual((after[0], after[2]), (before[0], before[2]))
                self.assertFalse(set(after[1]) & set(before[1]))
                self.assertEqual(len(ours()), 6)                     # no old window or VM is left

    def fails_after(self, answers):
        before = self.open(0, 1)
        adb.set_port(str(LD + 2))
        real, asked = startup._ld_windows, []

        def once(console):
            asked.append(1)
            return real(console) if len(asked) <= answers else {}
        startup._ld_windows = once
        try:
            for step in (startup.restart_emulator_for_recovery, startup.ensure_emulator_config_ready):
                with self.subTest(step=step.__name__):
                    asked.clear()
                    step('ldplayer')
                    self.assertEqual(real(str(FOLDER / 'ld' / 'ldconsole.exe'))[0], before[0])
                    wait(lambda: len(real(str(FOLDER / 'ld' / 'ldconsole.exe'))[1]) == 2)
        finally:
            startup._ld_windows = real

    def test_tool_fails_after_1_answer(self):
        self.fails_after(1)

    def test_tool_fails_after_2_answers(self):
        self.fails_after(2)

    def test_tool_fails_after_3_answers(self):
        self.fails_after(3)

    def test_opens_its_own_window_while_another_is_open(self):
        before = self.open(0)
        startup._set_emulator_config_applied('ldplayer', True)
        adb.set_port(str(LD + 4))
        startup.ensure_emulator_config_ready('ldplayer')
        wait(lambda: len(self.pids()[2]) == 2)
        self.assertEqual((self.pids()[0], self.pids()[1]), (before[0], []))

    def test_first_setup_leaves_the_others_alone(self):
        before = self.open(0, 1)
        adb.set_port(str(LD + 2))
        startup.ensure_emulator_config_ready('ldplayer')
        wait(lambda: len(self.pids()[1]) == 2)
        after = self.pids()
        self.assertEqual(after[0], before[0])
        self.assertNotEqual(after[1], before[1])
        read = [json.loads((self.config / f'leidian{n}.config').read_text()) for n in range(3)]
        self.assertEqual([r['basicSettings.adbDebug'] for r in read], [0, 1, 0])
        self.assertEqual((read[1]['advancedSettings.resolutionDpi'], read[1]['mine']), (300, 1))
        startup._set_emulator_config_applied('ldplayer', False)      # set up already: nothing is closed
        startup.ensure_emulator_config_ready('ldplayer')
        self.assertEqual(self.pids(), after)

    def test_extra_bot_drives_its_own_window(self):
        def selection(port):
            folder = farm.prepare('x', port, {'EMULATOR_SELECTION': 'ldplayer'})
            return json.loads((folder / 'profiles' / 'config.json').read_text(encoding='utf-8'))['EMULATOR_SELECTION']
        self.assertEqual([selection(str(p)) for p in (LD + 2, LD + 3, LD + 20, 21513)], ['ldplayer', 'other', 'other', 'other'])

    def test_extra_bot_without_a_window_touches_nothing(self):
        before = self.open(0)
        os.environ['CRB_INSTANCE_DIR'] = str(FOLDER / 'app')
        adb.set_port(str(LD + 20))                                        # no such window
        self.assertFalse(startup.restart_emulator_for_recovery('ldplayer'))
        startup.ensure_emulator_config_ready('ldplayer')
        self.assertEqual(self.pids(), before)

    def test_another_ldplayer_on_the_port(self):
        before = self.open(0)
        (FOLDER / 'ld' / 'window0').unlink()                         # ldconsole does not know this one
        self.assertIsNone(startup._ld_instance('ldplayer', LD))
        self.assertIn(before[0][0], [p.pid for p in ours()])


class BlueStacks(Base):
    def open(self):
        exe = str(FOLDER / 'bs' / 'HD-Player.exe')
        subprocess.Popen([exe, '--instance', 'Pie64'])
        subprocess.Popen([exe, '--instance', 'Pie64_1'])
        wait(lambda: len(ours()) == 2 and len(self.opened()) == 2)
        if not (FOLDER / 'bs' / 'no_ports').exists():
            wait(lambda: startup._port_answers(BS) and startup._port_answers(BS + 10))
        return set(ours())

    def opened(self, but=()):
        """{process id: instance name} of every window opened so far, without those in `but`."""
        rows = [p.name.split() for p in (FOLDER / 'bs').glob('opened *')]
        return {int(pid): name for _word, pid, name in rows if int(pid) not in {p.pid for p in but}}

    def test_recovery_knows_its_window_by_the_port(self):
        before = self.open()
        adb.set_port(str(BS + 10))
        self.assertTrue(startup.restart_emulator_for_recovery('bluestacks'))
        wait(lambda: self.opened(before))
        self.assertEqual(list(self.opened(before).values()), ['Pie64_1'])    # the same one is opened again
        self.assertEqual(len(before & set(ours())), 1)

    def test_only_the_window_of_another_bot_is_left(self):
        subprocess.Popen([str(FOLDER / 'bs' / 'HD-Player.exe'), '--instance', 'Pie64_1'])
        wait(lambda: startup._port_answers(BS + 10))
        before = ours()
        startup._farm_ports = lambda: {BS + 10}
        adb.set_port(str(BS))
        self.assertTrue(startup.restart_emulator_for_recovery('bluestacks'))
        wait(lambda: self.opened(before))
        self.assertEqual(list(self.opened(before).values()), ['Pie64'])      # the main one is opened,
        self.assertTrue(before < ours())                                     # the other one stays

    def test_its_own_single_window_is_restarted(self):
        subprocess.Popen([str(FOLDER / 'bs' / 'HD-Player.exe')])
        wait(lambda: startup._port_answers(BS))
        before = ours()
        startup._farm_ports = lambda: {BS + 10}
        adb.set_port(str(BS))
        self.assertTrue(startup.restart_emulator_for_recovery('bluestacks'))
        wait(lambda: self.opened(before))
        self.assertFalse(before & ours())

    def test_recovery_closes_nothing_when_it_is_not_sure(self):
        (FOLDER / 'bs' / 'no_ports').write_text('')
        before = self.open()
        adb.set_port(str(BS + 10))
        self.assertFalse(startup.restart_emulator_for_recovery('bluestacks'))
        self.assertEqual(set(ours()), before)
        startup._farm_ports = set                                    # no farm: all of it, as always
        self.assertTrue(startup.restart_emulator_for_recovery('bluestacks'))
        wait(lambda: self.opened(before))
        self.assertFalse(before & set(ours()))

    def test_first_setup_opens_the_other_window_again(self):
        startup.BLUESTACKS_CONF = FOLDER / 'bs' / 'bluestacks.conf'
        startup.BLUESTACKS_CONF.write_text('bst.installed_images="Pie64"\n')
        before = self.open()
        adb.set_port(str(BS))
        startup.ensure_emulator_config_ready('bluestacks')
        wait(lambda: len(self.opened(before)) == 2)
        self.assertEqual(sorted(self.opened(before).values()), ['Pie64', 'Pie64_1'])
        self.assertFalse(before & set(ours()))
        self.assertIn('fb_width="1600"', startup.BLUESTACKS_CONF.read_text())


class MEmu(Base):
    def test_recovery_restarts_only_its_own_instance(self):
        calls, state = [], {'1': 'Running', '0': 'Running'}

        def memuc(_exe, word, _i, number, timeout=60):
            if word == 'stop':
                state[number] = 'Not Running'
            if word != 'isvmrunning':
                calls.append((word, number))
            return state[number]

        def launch(exe, word, _i, number):
            calls.append((word, number))
            state[number] = 'Running'
        names = ('_memuc', '_memu_instance', '_launch_detached', '_resolve_emulator_executable')
        real = [getattr(startup, n) for n in names]
        for name, new in zip(names, (memuc, lambda key: ('memuc.exe', 1), launch, lambda key: 'MEmu.exe')):
            setattr(startup, name, new)
        try:
            self.assertTrue(startup.restart_emulator_for_recovery('memu'))
        finally:
            for name, old in zip(names, real):
                setattr(startup, name, old)
        self.assertEqual(calls, [('stop', '1'), ('start', '1')])
        self.assertEqual(state, {'0': 'Running', '1': 'Running'})


if __name__ == '__main__':
    failed = False
    try:
        if len(sys.argv) > 1:
            failed = not unittest.main(warnings='ignore', exit=False).result.wasSuccessful()
        else:
            names = [f'{c.__name__}.{t}' for c in (LDPlayer, BlueStacks, MEmu) for t in unittest.TestLoader().getTestCaseNames(c)]
            runs, waiting = {}, list(names)
            while runs or waiting:
                while waiting and len(runs) < 4:
                    name = waiting.pop(0)
                    runs[name] = (time.time(), subprocess.Popen([sys.executable, __file__, name], stdout=subprocess.PIPE,
                                                                stderr=subprocess.STDOUT, text=True,
                                                                creationflags=getattr(subprocess, 'CREATE_NO_WINDOW', 0),
                                                                env=dict(os.environ, CRB_TEST_NUMBER=str(names.index(name)))))
                for name, (start, run) in list(runs.items()):
                    if run.poll() is not None:
                        print(f'{"ok  " if not run.returncode else "FAIL"} {time.time() - start:5.1f} s  {name}')
                        if run.returncode:
                            print(run.stdout.read())
                            failed = True
                        del runs[name]
                time.sleep(0.05)
            print('FAILED' if failed else f'OK, {len(names)} checks')
    finally:
        end_all()
        shutil.rmtree(FOLDER, ignore_errors=True)
    sys.exit(failed)
