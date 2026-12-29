"""The bot's web page: other websites and other host names may not use it (real server on this computer)."""
import http.client
import os
import sys
import unittest
from pathlib import Path
from unittest import mock

ROOT = Path(__file__).resolve().parents[1]
sys.path[:0] = [str(ROOT / 'source')]
os.chdir(ROOT / 'runtime')

from smart import service, webdash          # noqa: E402


class WebPage(unittest.TestCase):
    password = ''

    def setUp(self):
        self.done = []
        for name, value in (('do', lambda a: self.done.append(a) or True), ('back_off', lambda m: self.done.append(m) or m),
                            ('status', dict), ('status_text', lambda: 'Idle'), ('log_tail', lambda n: 'secret log')):
            patch = mock.patch.object(service, name, value)
            patch.start()
            self.addCleanup(patch.stop)
        webdash._server['password'] = self.password
        self.server = webdash.ThreadingHTTPServer(('127.0.0.1', 0), webdash.Handler)
        self.port = self.server.server_address[1]
        webdash.threading.Thread(target=self.server.serve_forever, daemon=True).start()
        self.addCleanup(self.server.server_close)
        self.addCleanup(self.server.shutdown)
        self.addCleanup(webdash._server.update, password='')

    def ask(self, method, path, **headers):
        conn = http.client.HTTPConnection('127.0.0.1', self.port, timeout=5)
        sent = {'Host': f'127.0.0.1:{self.port}', **{k.replace('_', '-'): v for k, v in headers.items()}}
        conn.request(method, path, headers=sent)
        answer = conn.getresponse()
        body = answer.read().decode('utf-8', 'replace')
        conn.close()
        return answer.status, body, answer.headers


class NoPassword(WebPage):
    def test_own_page_works(self):
        own = f'http://127.0.0.1:{self.port}'
        self.assertEqual(self.ask('GET', '/')[0], 200)
        self.assertEqual(self.ask('GET', '/api/log', Sec_Fetch_Site='same-origin')[:2], (200, 'secret log'))
        self.assertEqual(self.ask('POST', '/api/start', Origin=own, Sec_Fetch_Site='same-origin')[0], 200)
        self.assertEqual(self.ask('POST', '/api/stop')[0], 200)                     # a script such as curl
        self.assertEqual(self.ask('POST', '/api/pause', Host=f'localhost:{self.port}',
                                  Origin=f'http://localhost:{self.port}')[0], 200)
        self.assertEqual(self.done, ['start', 'stop', 'pause'])

    def test_another_website(self):
        for headers in ({'Origin': 'https://example.com'}, {'Origin': 'null'}, {'Sec_Fetch_Site': 'cross-site'},
                        {'Origin': 'http://127.0.0.1:1'}, {'Sec_Fetch_Site': 'same-site'}):
            for path in ('/api/start', '/api/stop', '/api/backoff?minutes=600'):
                self.assertEqual(self.ask('POST', path, **headers)[0], 403, (path, headers))
            self.assertEqual(self.ask('GET', '/api/screenshot.png', **headers)[0], 403, headers)
        self.assertEqual(self.done, [])

    def test_a_link_to_the_page_still_opens_it(self):
        self.assertEqual(self.ask('GET', '/', Sec_Fetch_Site='cross-site')[0], 200)

    def test_foreign_host_name(self):
        """A website can point its own name at 127.0.0.1 and then counts as the same page."""
        for host in ('example.com', f'example.com:{self.port}', '127.0.0.1.example.com', ''):
            status, body, _ = self.ask('GET', '/api/log', Host=host, Sec_Fetch_Site='same-origin')
            self.assertEqual(status, 403, host)
            self.assertNotIn('secret', body)
        self.assertEqual(self.ask('GET', '/api/log', Host=f'[::1]:{self.port}')[0], 200)

    def test_not_inside_another_page(self):
        headers = self.ask('GET', '/')[2]
        self.assertEqual(headers['X-Frame-Options'], 'DENY')
        self.assertEqual(headers['Referrer-Policy'], 'no-referrer')
        self.assertEqual(headers['X-Content-Type-Options'], 'nosniff')


class WithPassword(WebPage):
    password = 'pass word'

    def test_network(self):
        phone = {'Host': '192.168.1.20:8765', 'Origin': 'http://192.168.1.20:8765'}
        self.assertEqual(self.ask('POST', '/api/start?t=pass%20word', **phone)[0], 200)
        self.assertEqual(self.ask('POST', '/api/start?t=wrong', **phone)[0], 403)
        self.assertEqual(self.ask('POST', '/api/start?t=pass%20word', Host='192.168.1.20:8765',
                                  Origin='https://example.com')[0], 403)
        self.assertEqual(self.ask('POST', '/api/stop?t=pass%20word', Host='bot.home', Origin='https://bot.home')[0], 200)
        self.assertEqual(self.done, ['start', 'stop'])


del WebPage                 # the base class has no tests of its own

if __name__ == '__main__':
    unittest.main(verbosity=2)
