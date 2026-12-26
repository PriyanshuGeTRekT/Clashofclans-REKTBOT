"""No real HTTP calls or live bot settings in these checks."""
from pathlib import Path
from types import SimpleNamespace
from unittest.mock import patch
import importlib.util,json,sqlite3,tempfile,unittest,sys,ast
ROOT=Path(__file__).resolve().parents[1]
SRC=ROOT
spec=importlib.util.spec_from_file_location('hostinger_test_client',SRC/'source/community_stats.py')
client=importlib.util.module_from_spec(spec);spec.loader.exec_module(client)

class ClientChecks(unittest.TestCase):
    def setUp(self):
        self.temp=tempfile.TemporaryDirectory();self.folder=Path(self.temp.name)
        self.patches=[patch.object(client,'_folder',lambda:self.folder),patch.object(client,'_start'),patch.object(client,'_request')]
        self.folder_patch,self.start,self.request=[p.start() for p in self.patches]
        client._enabled=False
        self.stats=SimpleNamespace(total_attacks=0,gold_gained=0,elixir_gained=0,dark_gained=0)
        client.observe(self.stats)
    def tearDown(self):
        for p in reversed(self.patches):p.stop()
        client._enabled=False;self.temp.cleanup()
    def advance(self):
        self.stats.total_attacks+=1;self.stats.gold_gained+=600000;self.stats.elixir_gained+=500000;self.stats.dark_gained+=6000
        client.record(self.stats)
    def queue(self):
        with client._db() as db:return db.execute('SELECT id,body FROM queue ORDER BY at,id').fetchall()
    def test_opt_out_creates_no_queue_and_makes_no_network_calls(self):
        self.advance();self.assertFalse((self.folder/'community-stats.sqlite3').exists());self.request.assert_not_called();self.start.assert_not_called()
    def test_consent_does_not_backfill_earlier_attacks(self):
        self.advance()
        with patch.dict(sys.modules,{'main':SimpleNamespace(GLOBAL_STATS=self.stats)}):client.set_enabled(True)
        self.advance();rows=self.queue();self.assertEqual(len(rows),1)
        event=json.loads(rows[0][1]);self.assertEqual(event['attacks'],1);self.assertEqual(event['gold'],600000)
    def test_lost_ack_keeps_same_event_id_and_retry_only_deletes_acknowledged(self):
        client._enabled=True;self.advance();event_id=self.queue()[0][0]
        self.request.side_effect=OSError('offline')
        with self.assertRaises(OSError):client._drain(('id','token'))
        self.assertEqual(self.queue()[0][0],event_id)
        self.request.side_effect=None;self.request.return_value={'accepted':[event_id],'expired':[]}
        client._drain(('id','token'));self.assertEqual(self.queue(),[])
    def test_invalid_ack_never_deletes_local_reports(self):
        client._enabled=True;self.advance();self.request.return_value={'accepted':['other'],'expired':[]}
        with self.assertRaises(ValueError):client._drain(('id','token'))
        self.assertEqual(len(self.queue()),1)
    def test_disable_clears_queue_and_keeps_reporting_off(self):
        client._enabled=True;self.advance();client.set_enabled(False)
        self.assertEqual(self.queue(),[]);self.advance();self.assertEqual(self.queue(),[]);self.request.assert_not_called()
    def test_discontinuous_or_bad_reading_not_reported(self):
        client._enabled=True;self.stats.total_attacks=5;client.record(self.stats);self.assertEqual(self.queue(),[])
        self.stats.total_attacks+=1;self.stats.gold_gained=100000001;client.record(self.stats);self.assertEqual(self.queue(),[])
    def test_default_on_and_saved_off(self):
        client._enabled=None
        self.assertTrue(client.enabled())
        (self.folder/'community-stats.json').write_text(json.dumps({'enabled':False}))
        client._enabled=None
        self.assertFalse(client.enabled())
    def test_malformed_preferences_do_not_break_startup(self):
        (self.folder/'community-stats.json').write_text('[]')
        client._enabled=None
        self.assertTrue(client.enabled())
    def test_registration_sends_nonempty_body(self):
        self.request.return_value={'installation_id':'a'*32,'token':'b'*64}
        client._enabled=True
        self.assertEqual(client._identity(),('a'*32,'b'*64))
        action,body=self.request.call_args.args
        self.assertEqual(action,'register')
        self.assertIn('version',body)
    def test_pause_is_not_running(self):
        for running,paused,expected in [(False,False,'idle'),(True,False,'running'),(True,True,'paused')]:
            with patch.dict(sys.modules,{'control':SimpleNamespace(BotControl=SimpleNamespace(running=running,paused=paused))}):
                self.assertEqual(client._status(),expected)

if __name__=='__main__':unittest.main()
