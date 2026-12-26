"""Local OCR helpers shared by ordinary upgrade verification."""
import csv
import io
import os
from pathlib import Path
import shutil
import subprocess
import cv2

def locate_tesseract(runtime):
    portable = Path(runtime) / 'Tools' / 'tesseract' / 'tesseract.exe'
    candidates = [portable, shutil.which('tesseract'),
                  Path('C:/Program Files/Tesseract-OCR/tesseract.exe')]
    return next((Path(p) for p in candidates if p and Path(p).is_file()), None)

def read_panel_text(image, executable):
    # English game text only. Keep the engine configuration local to this process
    # invocation instead of changing pytesseract's shared global command.
    roi = image[30:870, 180:1500] if image.shape[:2] == (900,1600) else image
    roi = cv2.resize(roi, None, fx=2, fy=2, interpolation=cv2.INTER_CUBIC)
    return _ocr_image(roi, executable)

def _ocr_image(roi, executable, psm=11):
    return '\n'.join(' '.join(row['text'].strip() for row in line)
                     for line in word_lines(roi, executable, psm))


def word_lines(roi, executable, psm=11):
    """Return text and bounds together so callers can verify the button they tap."""
    ok, png = cv2.imencode('.png', roi)
    if not ok:
        raise ValueError('Could not prepare the screenshot')
    args = [str(executable), 'stdin', 'stdout', '-l', 'eng', '--psm', str(psm)]
    data = Path(executable).parent / 'tessdata'
    if data.is_dir():
        args.extend(['--tessdata-dir', str(data)])
    args.append('tsv')
    result = subprocess.run(args, input=png.tobytes(), capture_output=True, check=True,
        timeout=20, creationflags=0x08000000 if os.name == 'nt' else 0)
    groups = {}
    for item in csv.DictReader(io.StringIO(result.stdout.decode('utf-8', errors='replace')), delimiter='\t'):
        word = (item.get('text') or '').strip()
        try:
            confidence = float(item.get('conf', '-1'))
        except ValueError:
            continue
        if not word or confidence < 35:
            continue
        key = (item['block_num'], item['par_num'], item['line_num'])
        groups.setdefault(key, []).append(item)
    return list(groups.values())
