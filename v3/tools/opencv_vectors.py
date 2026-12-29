"""Results of OpenCV for crates/imgproc/tests/opencv.rs. Usage: python tools/opencv_vectors.py [folder with 1600x900 frames]
The pictures stay in tests/vectors, which git ignores: frames of a real game show names."""
import json, sys, random
from pathlib import Path
import cv2, numpy as np

HERE = Path(__file__).resolve().parent.parent
OUT = HERE / 'crates/imgproc/tests/vectors'
OUT.mkdir(parents=True, exist_ok=True)
for old in OUT.glob('*'): old.unlink()
rnd, rng, cases = random.Random(7), np.random.default_rng(7), []

def put(a):
    a = np.ascontiguousarray(a); name = f'{len(list(OUT.glob("*.bin")))}.bin'
    (OUT / name).write_bytes(a.tobytes())
    return {'f': name, 'w': a.shape[1], 'h': a.shape[0], 'c': a.shape[2] if a.ndim == 3 else 1, 't': str(a.dtype)}

def case(op, src, out, **args): cases.append({'op': op, 'in': [put(s) for s in src], 'out': put(out) if isinstance(out, np.ndarray) else out, **args})

tpls = [p for p in sorted((HERE.parent / 'runtime/templates').rglob('*.png'))]
frames = [cv2.imread(str(p)) for p in sorted(Path(sys.argv[1]).glob('*.png'))[:4]] if len(sys.argv) > 1 else []
if not frames:
    base = cv2.resize(rng.integers(0, 255, (45, 80, 3), np.uint8), (1600, 900), interpolation=cv2.INTER_CUBIC)
    for p in rnd.sample(tpls, 120):
        t = cv2.imread(str(p))
        if t is None or t.shape[0] > 300 or t.shape[1] > 300: continue
        y, x = rnd.randrange(900 - t.shape[0]), rnd.randrange(1600 - t.shape[1]); base[y:y + t.shape[0], x:x + t.shape[1]] = t
    frames = [np.clip(base.astype(int) + rng.integers(-6, 7, base.shape), 0, 255).astype(np.uint8)]
I = {'nearest': cv2.INTER_NEAREST, 'linear': cv2.INTER_LINEAR, 'cubic': cv2.INTER_CUBIC, 'area': cv2.INTER_AREA}
for f in frames:
    noise = rng.integers(0, 256, (64, 200, 3), np.uint8)
    for s in (f[100:500, 300:900], noise):
        for op, code in (('gray', cv2.COLOR_BGR2GRAY), ('hsv', cv2.COLOR_BGR2HSV), ('lab', cv2.COLOR_BGR2LAB)): case(op, [s], cv2.cvtColor(s, code))
        g = cv2.cvtColor(s, cv2.COLOR_BGR2GRAY)
        for how, code in I.items():
            for k in (0.5, 0.8, 0.85, 0.9, 1.05, 1.1, 1.16, 1.6, 2.0, 3.0, 1 / 3):
                for pic in (s, g): case('scale', [pic], cv2.resize(pic, None, fx=k, fy=k, interpolation=code), k=k, how=how)
            for size in ((30, 40), (160, 90), (97, 103), (120, 90)): case('resize', [g], cv2.resize(g, size, interpolation=code), size=size, how=how)
        hsv = cv2.cvtColor(s, cv2.COLOR_BGR2HSV)
        m = cv2.inRange(hsv, np.array([0, 0, 200]), np.array([180, 60, 255])); case('white', [hsv], m)
        m2 = (g > np.median(g)).astype(np.uint8) * 255
        for m in (m, m2, cv2.medianBlur(m2, 5)):
            for op, code in (('close', cv2.MORPH_CLOSE), ('open', cv2.MORPH_OPEN)):
                for k in ((3, 3), (5, 5), (9, 9), (25, 25), (11, 1)): case(op, [m], cv2.morphologyEx(m, code, np.ones((k[1], k[0]), np.uint8)), k=k)
            for outer, mode in ((True, cv2.RETR_EXTERNAL), (False, cv2.RETR_LIST)):
                cs = cv2.findContours(m, mode, cv2.CHAIN_APPROX_SIMPLE)[0]
                case('contours', [m], [[c.reshape(-1, 2).tolist(), cv2.contourArea(c), cv2.contourArea(cv2.convexHull(c))] for c in cs], outer=outer)
            for eight in (True, False):
                n, _l, st, ce = cv2.connectedComponentsWithStats(m, connectivity=8 if eight else 4)
                case('blobs', [m], [[*map(int, st[i]), *map(float, ce[i])] for i in range(1, n)], eight=eight)
        case('median', [g], cv2.medianBlur(g, 9)); case('canny', [g], cv2.Canny(g, 60, 145))
        fl = (m2 / 255).astype(np.float32); case('box', [fl], cv2.blur(fl, (69, 53)))
        k = np.zeros((15, 15), np.float32); cv2.line(k, (0, 11), (14, 3), 1.0); k /= k.sum(); case('filter', [fl, k], cv2.filter2D(fl, -1, k))
    a = cv2.cvtColor(f[200:500, 300:1100], cv2.COLOR_BGR2GRAY); b = cv2.cvtColor(f[200:500, 291:1091], cv2.COLOR_BGR2GRAY)
    (dx, dy), r = cv2.phaseCorrelate(a.astype(np.float32), b.astype(np.float32), cv2.createHanningWindow((a.shape[1], a.shape[0]), cv2.CV_32F))
    case('shift', [a, b], [dx, dy, r])
    poly = np.array([(504, 720), (96, 416), (644, 13), (933, 8), (1475, 418), (1084, 712)], np.int32)
    mask = np.zeros((900, 1600), np.uint8); cv2.fillPoly(mask, [poly], 255); case('polygon', [], mask, poly=poly.tolist())
    pts = [(rnd.randrange(1600), rnd.randrange(900)) for _ in range(300)] + poly.tolist()
    case('inside', [], [cv2.pointPolygonTest(poly, (float(x), float(y)), False) >= 0 for x, y in pts], poly=poly.tolist(), pts=pts)
    gf = cv2.cvtColor(f, cv2.COLOR_BGR2GRAY)
    for p in rnd.sample(tpls, 45):
        t = cv2.imread(str(p))
        if t is None or t.shape[0] > 700 or t.shape[1] > 1200: continue
        th, tw = t.shape[:2]; y, x = rnd.randrange(900 - th + 1), rnd.randrange(1600 - tw + 1)
        roi = f[max(0, y - 60):y + th + 60, max(0, x - 90):x + tw + 90]; tg = cv2.cvtColor(t, cv2.COLOR_BGR2GRAY)
        case('match', [roi, t], cv2.matchTemplate(roi, t, cv2.TM_CCOEFF_NORMED), name=p.name)
        case('match', [gf, tg], cv2.matchTemplate(gf, tg, cv2.TM_CCOEFF_NORMED), name=p.name)
        case('plain', [roi, t], cv2.matchTemplate(roi, t, cv2.TM_CCORR_NORMED), name=p.name)
    for _ in range(3):
        t = cv2.resize(cv2.imread(str(rnd.choice(tpls))), (40, 36)); mk = np.zeros((36, 40), np.uint8); cv2.circle(mk, (20, 18), 15, 255, -1)
        roi = f[300:420, 400:560]; case('masked', [roi, t, mk], cv2.matchTemplate(roi, t, cv2.TM_CCOEFF_NORMED, mask=cv2.merge([mk] * 3)))
(OUT / 'cases.json').write_text(json.dumps(cases)); print(len(cases), 'cases', cv2.__version__)
