"""Shows the page without the bot: python demo.py, then http://127.0.0.1:8790/?phase=running&theme=dark"""
import http.server, pathlib
UI = pathlib.Path(__file__).resolve().parent; RUNTIME = UI.parents[1] / 'runtime'
class H(http.server.SimpleHTTPRequestHandler):
    def translate_path(self, path):
        p = path.split('?')[0].lstrip('/')
        if p.startswith('pic/'): return str(RUNTIME / p[4:])
        if p.startswith('font/'): return str(RUNTIME / 'assets' / p[5:])
        if p.startswith('lang/'): return str(UI.parents[1] / 'source/crb' / p)
        if p.startswith('crates/'): return str(UI.parent / p)
        if p == 'live.jpg': return str(UI.parents[1] / 'docs/screenshots/day_attack.png')
        return str(UI / (p or 'index.html'))
    def do_GET(self):
        if self.path.split('?')[0] == '/':
            page = (UI / 'index.html').read_text(encoding='utf-8').replace('<script src="app.js">', '<script src="demo.js"></script><script src="app.js">').encode()
            self.send_response(200); self.send_header('Content-Type', 'text/html; charset=utf-8'); self.send_header('Content-Length', str(len(page))); self.end_headers(); self.wfile.write(page); return
        super().do_GET()
    def end_headers(self): self.send_header('Cache-Control', 'no-store'); super().end_headers()
    def log_message(self, *a): pass
http.server.ThreadingHTTPServer(('127.0.0.1', 8790), H).serve_forever()
