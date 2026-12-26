"""Classify upgrade dialogs from visible English text, without game input."""
from dataclasses import dataclass
import re


@dataclass(frozen=True)
class UpgradeStatus:
    state: str
    detail: str
    title: str = ''
    level: object = None


def parse_status(text):
    lines=[re.sub(r'\s+',' ',line).strip() for line in text.splitlines() if line.strip()]
    flat=' '.join(lines)
    # A success notification is stronger evidence than the Upgrade button beneath it.
    completed=re.search(r'(.{1,80}?)\bupgraded\s+to\s+level\s*(\d+)\b',flat,re.I)
    if completed:
        return UpgradeStatus('completed',completed.group(0))
    title=lines[0] if lines else ''
    if re.search(r'\bupgrading\b',title,re.I) or re.search(r'\bfinish\s+now\b|\bcancel upgrade\b',flat,re.I):
        return UpgradeStatus('in_progress',title or 'Finish Now is visible')
    locked=next((line for line in lines if re.search(r'\blocked\b|\brequired\b|not enough|insufficient',line,re.I)),None)
    if locked:
        return UpgradeStatus('blocked',locked)
    if re.search(r'\bupgrade\b|\bconfirm\b',flat,re.I):
        level=re.search(r'^(.*?)\s+level\s*(\d+)\b',title,re.I)
        return UpgradeStatus('available',title,title=level.group(1).strip().lower() if level else '',
                             level=int(level.group(2)) if level else None)
    return UpgradeStatus('unknown',title or 'No readable upgrade text')


def read_status(image):
    from pathlib import Path
    import cv2
    from upgrade_ocr import locate_tesseract,read_panel_text,_ocr_image
    from utils.runtime_paths import app_root
    executable=(locate_tesseract(app_root()) or
                locate_tesseract(Path(__file__).resolve().parent.parent/'runtime'))
    if executable is None:
        return UpgradeStatus('unknown','OCR engine unavailable; automatic confirmation skipped')
    try:
        if image.shape[:2] == (900,1600):
            # Read isolated heading and success banner before the busy stats panel.
            heading = _ocr_image(cv2.resize(image[32:88,250:1300],None,fx=2,fy=2),executable,7)
            banner = _ocr_image(cv2.resize(image[585:650,300:1350],None,fx=2,fy=2),executable,7)
            focused = parse_status(heading+'\n'+banner)
            if focused.state in ('completed','in_progress','blocked'):
                return focused
            return parse_status(heading+'\n'+read_panel_text(image,executable))
        return parse_status(read_panel_text(image,executable))
    except Exception as exc:
        return UpgradeStatus('unknown',f'Cannot verify dialog: {type(exc).__name__}')


def verified_change(before,after):
    if after.state in ('completed','in_progress'):
        return True
    return bool(before.title and before.title==after.title and before.level is not None
                and after.level is not None and after.level==before.level+1)
