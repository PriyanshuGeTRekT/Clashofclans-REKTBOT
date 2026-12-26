"""Native presentation helpers. Uses existing local artwork and existing setting rows."""
from pathlib import Path
from PySide6.QtCore import Qt,QTimer
from PySide6.QtGui import QIcon,QPixmap
from PySide6.QtWidgets import QCompleter,QLineEdit,QScrollArea,QPushButton
from crb import schema,icons
from crb.i18n import tr

ASSETS=Path(__file__).resolve().parent/'assets'
FUNCTION_ICONS={'emulator':'emulator','accounts':'accounts','appearance':'settings','smart':'star',
                'logs':'logs','schedule':'schedule'}
PAGE_ART={'dashboard':'town_hall','attack':'attack','village':'gold_storage','builder':'builder_s_hut',
          'clan':'clan_castle','schedule':'army_camp','accounts':'barbarian_king','emulator':'workshop',
          'logs':'laboratory','appearance':'blacksmith','smart':'grand_warden'}
SECTION_ART={'star':'attack','attack':'troop_electro_dragon','gold':'gold','elixir':'elixir','dark':'dark',
             'wall':'walls','village':'town_hall','builder':'builder_s_hut','clan':'clan_castle',
             'accounts':'barbarian_king','settings':'blacksmith','lab':'laboratory','pet':'pet_house',
             'clock':'army_camp','calendar':'army_camp','shield':'clan_castle','upgrade':'builder_s_hut',
             'smart':'grand_warden','info':'laboratory','logs':'laboratory','emulator':'workshop'}

def artwork_path(name):
    for folder in ('game_art','resources','upgrade_art'):
        p=ASSETS/folder/(name+'.png')
        if p.exists():return p
    return None

def game_pixmap(name,size):
    p=artwork_path(name)
    if p:return QPixmap(str(p)).scaled(size,size,Qt.KeepAspectRatio,Qt.SmoothTransformation)
    return QPixmap()

def page_pixmap(page,size):
    if page in FUNCTION_ICONS:
        image=ASSETS/'navigation'/'fantasy'/(page+'.png')
        if image.is_file():
            return QPixmap(str(image)).scaled(size,size,Qt.KeepAspectRatio,Qt.SmoothTransformation)
        return icons.logo_pixmap(str(ASSETS/'navigation'/(FUNCTION_ICONS[page]+'.svg')),size)
    return game_pixmap(PAGE_ART.get(page,'town_hall'),size)

def navigation_icon(page,scheme,size):
    if page in FUNCTION_ICONS:
        if scheme!='contrast':
            return QIcon(page_pixmap(page,size*2))
        from crb.nav_icons import navigation_icon as functional_icon
        return functional_icon(FUNCTION_ICONS[page],scheme,size)
    pix=page_pixmap(page,size*2)
    if not pix.isNull():return QIcon(pix)
    from crb.nav_icons import navigation_icon as fallback
    return fallback(page,scheme,size)

def section_pixmap(name,scheme,size):
    if name in ('accounts','settings','emulator','smart','logs','schedule','clock','calendar'):
        target='appearance' if name=='settings' else 'schedule' if name in ('clock','calendar') else name
        if scheme!='contrast':
            return page_pixmap(target,size)
        from crb.nav_icons import navigation_icon as functional_icon
        return functional_icon(FUNCTION_ICONS[target],scheme,size).pixmap(size,size)
    pix=game_pixmap(SECTION_ART.get(name,name),size)
    if not pix.isNull():return pix
    from crb import theme
    return icons.pixmap(name,theme.colors(scheme)['primary'],size)

def install_search(window,layout):
    field=QLineEdit()
    field.setObjectName('SettingsSearch')
    field.setPlaceholderText(tr('Search all settings'))
    field.setAccessibleName(tr('Search all settings'))
    field.setClearButtonEnabled(True)
    field.setMinimumWidth(160)
    field.setMaximumWidth(380)
    layout.addWidget(field,1)
    window.settings_search=field
    destinations={k:page for page,_t,_d,cards in schema.PAGES for _ct,_h,_i,keys in cards for k in keys}
    destinations.update({k:'accounts' for k in schema.ACCOUNT_KEYS})
    destinations.update({k:'emulator' for k in ('EMULATOR_SELECTION','EMULATOR_IP','EMULATOR_PORT')})
    destinations['PROFILE_MATCH_THRESHOLD']='accounts'
    labels={}
    for key,page in destinations.items():
        label=schema.title(key)
        if label in labels:label+=' · '+page
        labels[label]=(key,page)
    completer=QCompleter(sorted(labels),field)
    completer.setCaseSensitivity(Qt.CaseInsensitive)
    completer.setFilterMode(Qt.MatchContains)
    completer.setMaxVisibleItems(10)
    field.setCompleter(completer)
    window.settings_search_destinations=labels
    def activate(label):
        if label not in labels:return
        key,page=labels[label]
        window.go(page)
        field.clear()
        def focus_row():
            row=window.rows.get(key)
            if row:
                area=window.pages[page][3]
                if isinstance(area,QScrollArea):area.ensureWidgetVisible(row,20,80)
                row.control.setFocus(Qt.ShortcutFocusReason)
            elif page=='emulator':
                ctl={'EMULATOR_SELECTION':window.emu_choice,'EMULATOR_IP':window.emu_ip,'EMULATOR_PORT':window.emu_port}[key]
                ctl.setFocus(Qt.ShortcutFocusReason)
            elif key=='PROFILE_MATCH_THRESHOLD':
                window.btn_rename.setFocus(Qt.ShortcutFocusReason)
        QTimer.singleShot(0,focus_row)
    completer.activated.connect(activate)
    window.find_setting=activate
