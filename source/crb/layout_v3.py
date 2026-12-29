"""Responsive native presentation. No worker, config, ADB or attack logic lives here."""
import os
from PySide6.QtCore import QEvent,QSize,QTimer,Qt
from PySide6.QtWidgets import (QWidget,QFrame,QLabel,QPushButton,QHBoxLayout,QVBoxLayout,
                               QGridLayout,QBoxLayout,QStackedWidget,QPlainTextEdit,QSizePolicy)
from crb import theme,schema,i18n,icons
from crb.i18n import N_,tr
from crb.widgets import Card,StatTile,SettingRow,ToggleSwitch
from crb.fold_card import FoldCard


def font_scale():
    from PySide6.QtWidgets import QApplication
    return max(.9,QApplication.font().pointSizeF()/10.5)


class AdaptiveGrid(QWidget):
    def __init__(self,widgets,maximum=4,cell_width=190,parent=None):
        super().__init__(parent)
        self.widgets=widgets;self.maximum=maximum;self.cell_width=cell_width;self.columns=0
        self.grid=QGridLayout(self);self.grid.setContentsMargins(0,0,0,0);self.grid.setSpacing(12)
        self.reflow(1)

    def minimumSizeHint(self):return QSize(0,self.layout().minimumSize().height())

    def reflow(self,columns=None):
        if columns is None:
            available=self.width();need=self.cell_width*font_scale()
            columns=self.maximum if available>=self.maximum*need else 2 if self.maximum>=2 and available>=2*need else 1
        if columns==self.columns:return
        for widget in self.widgets:self.grid.removeWidget(widget)
        for col in range(max(self.maximum,self.columns)):self.grid.setColumnStretch(col,0)
        self.columns=columns
        for i,widget in enumerate(self.widgets):self.grid.addWidget(widget,i//columns,i%columns)
        for col in range(columns):self.grid.setColumnStretch(col,1)
        self.updateGeometry()

    def resizeEvent(self,event):
        super().resizeEvent(event);self.reflow()


class DashboardColumns(QWidget):
    def __init__(self,primary,secondary):
        super().__init__();self.columns=[]
        self.box=QHBoxLayout(self);self.box.setContentsMargins(0,0,0,0);self.box.setSpacing(16)
        self.box.setDirection(QBoxLayout.TopToBottom)
        for widgets in (primary,secondary):
            col=QWidget();lay=QVBoxLayout(col);lay.setContentsMargins(0,0,0,0);lay.setSpacing(14)
            for widget in widgets:lay.addWidget(widget)
            lay.addStretch(1);self.columns.append(col);self.box.addWidget(col)

    def minimumSizeHint(self):return QSize(0,self.layout().minimumSize().height())

    def resizeEvent(self,event):
        super().resizeEvent(event)
        wide=self.width()>=850*font_scale()
        self.box.setDirection(QBoxLayout.LeftToRight if wide else QBoxLayout.TopToBottom)
        self.box.setStretch(0,3 if wide else 0);self.box.setStretch(1,2 if wide else 0)


class FooterGrid(AdaptiveGrid):
    def sizeHint(self):
        buttons=[b for b in self.widgets if not b.isHidden()]
        return QSize(max((b.minimumSizeHint().width() for b in buttons),default=110)*len(buttons)+7*max(0,len(buttons)-1),
                     max((b.sizeHint().height() for b in buttons),default=38))

    def reflow(self,columns=None):
        if columns is None:
            buttons=[b for b in self.widgets if not b.isHidden()]
            needed=max((b.minimumSizeHint().width() for b in buttons),default=110)
            count=max(1,len(buttons));available=self.width()
            columns=count if available>=needed*count+7*(count-1) else 2 if available>=2*needed+7 else 1
        super().reflow(columns)


def dashboard(w):
    page=QWidget();lay=QVBoxLayout(page);lay.setContentsMargins(0,0,0,0);lay.setSpacing(15)
    # Preserve the official hero bindings, with commands exposed once in the permanent footer.
    w.hero_status=QLabel(w);w.hero_detail=QLabel(w);w.hero_start=QPushButton(w)
    for widget in (w.hero_status,w.hero_detail,w.hero_start):widget.hide()
    w.hero_start.clicked.connect(w._hero_clicked)
    c=theme.colors(w.scheme);art=os.path.join(os.path.dirname(__file__),'assets','resources')
    specs=[('gold',N_('Gold'),'gold',c['gold']),('elixir',N_('Elixir'),'elixir','#D85CFF'),
           ('dark',N_('Dark elixir'),'dark',c['muted']),('attacks',N_('Attacks'),'attack',c['primary']),
           ('runtime',N_('Runtime'),'clock',c['info']),('donated',N_('Donated'),'donated',c['info']),
           ('requests',N_('Requests answered'),'requests',c['success']),('walls',N_('Walls upgraded'),'walls',c['success'])]
    w.tiles={}
    for key,label,image,color in specs:
        path=os.path.join(art,image+'.png')
        w.tiles[key]=StatTile(tr(label),image,color,artwork=path if os.path.isfile(path) else None)
    if hasattr(w,'store'):
        from crb.community_stats_ui import build_notice
        w.community_notice=build_notice(w.scheme,getattr(w,'prefs',{}),lambda:w.store.save_ui_prefs(community_notice_seen=True),
                                        lambda:getattr(w,'community_switch',None))
        if w.community_notice is not None:lay.addWidget(w.community_notice)
    w.kpi_grid=AdaptiveGrid([w.tiles[key] for key in ('gold','elixir','dark','attacks')])
    lay.addWidget(w.kpi_grid)
    w.session_stats_card=w._dashboard_fold(N_('Session support'),'clan','dashboard_stats_collapsed')
    w.session_stats_card.details_layout.addWidget(AdaptiveGrid([w.tiles[k] for k in ('runtime','donated','requests','walls')],4,170))
    lay.addWidget(w.session_stats_card)
    w.stars_card=w._dashboard_fold(N_('Stars per attack'),'star','dashboard_stars_collapsed')
    w.star_tiles=[StatTile(tr('1 star') if n==1 else tr('{0} stars').format(n),'star',c['gold'] if n else c['faint']) for n in range(4)]
    w.stars_card.details_layout.addWidget(AdaptiveGrid(w.star_tiles,4,130))
    from crb.townhall_stats import TownHallStatsCard
    w.townhall_stats_card=TownHallStatsCard(w.scheme)
    w.townhall_stats_card.set_collapsed(bool(getattr(w,'prefs',{}).get('townhall_stats_collapsed',False)),emit=False)
    if hasattr(w,'store'):
        w.townhall_stats_card.collapsedChanged.connect(lambda value:w.store.save_ui_prefs(townhall_stats_collapsed=value))
    # Dense summary metrics: keep all totals visible without three tall tiles.
    for label in w.townhall_stats_card.metric_labels.values():label.setObjectName('CompactValue')
    for cell in w.townhall_stats_card.cells.values():
        cell.layout().setContentsMargins(10,5,10,5);cell.layout().setSpacing(8)
    w.quick_card=w._dashboard_fold(N_('Quick switches'),'settings','dashboard_quick_collapsed')
    quick_rows=[]
    for key in schema.QUICK_KEYS:
        sw=ToggleSwitch(w.scheme);row=SettingRow(schema.title(key),'',sw)
        row.help.hide();sw.setToolTip(schema.help_text(key));sw.setAccessibleDescription(schema.help_text(key))
        sw.toggled.connect(lambda value,k=key:w._changed(k,value));w.rows[f'quick:{key}']=row;quick_rows.append(row)
    w.quick_grid=AdaptiveGrid(quick_rows,2,340)
    w.quick_card.details_layout.addWidget(w.quick_grid)
    recent=FoldCard(tr('Recent activity'),'logs',w.scheme,False)
    recent.summary.hide()
    w.mini_log=QPlainTextEdit();w.mini_log.setObjectName('Log');w.mini_log.setReadOnly(True)
    w.mini_log.setMaximumBlockCount(6);w.mini_log.setFixedHeight(115)
    w.mini_log.setAccessibleName(tr('Recent activity log'));recent.details_layout.addWidget(w.mini_log)
    view_log=QPushButton(tr('Open full log'));view_log.setObjectName('Ghost');view_log.clicked.connect(lambda:w.go('logs'))
    recent.details_layout.addWidget(view_log,0,Qt.AlignTrailing)
    from crb.builder_dashboard import BuilderDashboard
    w.builder_dashboard=BuilderDashboard(w.scheme, bool(getattr(w,'prefs',{}).get('builder_dashboard_collapsed',False)))
    if hasattr(w,'store'):
        w.builder_dashboard.collapsedChanged.connect(lambda value:w.store.save_ui_prefs(builder_dashboard_collapsed=value))
    w.dashboard_columns=DashboardColumns([w.builder_dashboard,w.townhall_stats_card,recent],[w.stars_card,w.quick_card])
    lay.addWidget(w.dashboard_columns);lay.addStretch(1)
    w._refresh_dashboard_summaries()
    return w._scroll(page),tr('Session overview and important activity.')


def update_summaries(w):
    if not hasattr(w,'quick_card'):return
    enabled=[schema.title(k) for k in schema.QUICK_KEYS if w.rows[f'quick:{k}'].control.isChecked()]
    w.quick_card.set_summary(tr('Enabled options: {0}/{1}').format(len(enabled),len(schema.QUICK_KEYS))
        + ('  ·  '+' · '.join(enabled[:2]) if enabled else '')
        + ('  ·  '+tr('+{0} more').format(len(enabled)-2) if len(enabled)>2 else ''))
    w.session_stats_card.set_summary('  ·  '.join(tr(label)+': '+w.tiles[key].value.text()
        for key,label in [('donated','Donated'),('requests','Requests answered'),('walls','Walls upgraded')]))
    try:counts=[int(tile.value.text().replace(',','')) for tile in w.star_tiles]
    except ValueError:counts=[0]*4
    attacks=sum(counts);stars=sum(i*n for i,n in enumerate(counts))
    w.stars_card.set_summary(tr('Total stars: {0} · Attacks: {1} · Average: {2}').format(stars,attacks,f'{stars/attacks:.1f}' if attacks else '0'))
    if hasattr(w,'session_time'):w.session_time.setText(tr('Session time: {0}').format(w.tiles['runtime'].value.text()))


def footer(w):
    panel=QFrame();panel.setObjectName('ControlBar')
    w.footer_layout=QHBoxLayout(panel);w.footer_layout.setContentsMargins(13,9,13,9);w.footer_layout.setSpacing(10)
    meta=QWidget();ml=QVBoxLayout(meta);ml.setContentsMargins(0,0,0,0);ml.setSpacing(2)
    w.session_time=QLabel(tr('Session time: {0}').format('00:00:00'));w.session_time.setObjectName('Help')
    ml.addWidget(w.session_time);ml.addWidget(w.target_label)
    w.footer_layout.addWidget(meta,1)
    items=[w.btn_start,w.btn_pause,w.btn_stop,w.btn_recover]
    for button in items:button.setMinimumHeight(38)
    buttons=FooterGrid(items,4,110);buttons.grid.setSpacing(7)
    w.footer_buttons=buttons;w.footer_layout.addWidget(buttons)
    return panel


def build(w):
    w._v3_ready=False;w._sidebar_preference=bool(w.prefs.get('sidebar_collapsed',False));w._drawer_open=False
    root=QWidget();root.setObjectName('Root');w.setCentralWidget(root)
    outer=QHBoxLayout(root);outer.setContentsMargins(0,0,0,0);outer.setSpacing(0)
    w.sidebar_slot=QWidget();slot=QVBoxLayout(w.sidebar_slot);slot.setContentsMargins(0,0,0,0)
    slot.addWidget(w._build_sidebar());outer.addWidget(w.sidebar_slot)
    w.content_frame=QWidget();w.content_frame.setObjectName('Content');outer.addWidget(w.content_frame,1)
    w.content_layout=QVBoxLayout(w.content_frame);w.content_layout.setContentsMargins(22,14,22,12);w.content_layout.setSpacing(10)
    bar=QHBoxLayout();bar.setSpacing(12)
    from crb.design import install_search
    install_search(w,bar)
    bar.addStretch(1);bar.addWidget(w.side_status)
    language=QPushButton(dict(i18n.available()).get(i18n.language(),'English'))
    language.setObjectName('Ghost');language.clicked.connect(lambda:w.go('appearance'));bar.addWidget(language)
    w.community_button=w.community.build_button();w.community_button.setObjectName('Ghost')
    w.community_button.setText('');w.community_button.setStyleSheet('padding: 5px;')
    w.community_button.setFixedWidth(38);bar.addWidget(w.community_button)
    w.content_layout.addLayout(bar)
    heading=QHBoxLayout();heading.setSpacing(12)
    w.page_art=QLabel();w.page_art.setFixedSize(38,38);w.page_art.hide()
    labels=QVBoxLayout();labels.setSpacing(2)
    w.page_title=QLabel();w.page_title.setObjectName('PageTitle');w.page_title.setWordWrap(True)
    w.page_sub=QLabel();w.page_sub.setObjectName('PageSubtitle');w.page_sub.setWordWrap(True)
    labels.addWidget(w.page_title);labels.addWidget(w.page_sub);heading.addLayout(labels,1)
    w.editing_label=QLabel();w.editing_label.setObjectName('ProfileBadge');w.editing_label.setWordWrap(True)
    w.editing_label.setMaximumWidth(260);heading.addWidget(w.editing_label)
    w.content_layout.addLayout(heading)
    w.lock_banner=QLabel(tr('Settings are locked while it runs. Stop it to change them.'))
    w.lock_banner.setObjectName('Help');w.lock_banner.setWordWrap(True);w.lock_banner.hide()
    w.content_layout.addWidget(w.lock_banner)
    w.stack=QStackedWidget();w.stack.setSizePolicy(QSizePolicy.Ignored,QSizePolicy.Expanding)
    w.content_layout.addWidget(w.stack,1)
    w.compact_controls=w._build_footer();w.compact_buttons=[];w.content_layout.addWidget(w.compact_controls)
    w.pages={};builders={'dashboard':w._page_dashboard,'accounts':w._page_accounts,'emulator':w._page_emulator,'logs':w._page_logs,'appearance':w._page_appearance}
    from crb.window import NAV
    w._button_rows=[]
    for key,title,_icon in NAV:
        page,sub=builders[key]() if key in builders else w._page_settings(key)
        w.pages[key]=(w.stack.addWidget(page),title,sub,page)
        register_button_rows(w,page)
    w.drawer_backdrop=QPushButton(root);w.drawer_backdrop.setObjectName('DrawerBackdrop');w.drawer_backdrop.hide()
    w.drawer_backdrop.clicked.connect(lambda:set_sidebar(w,True,True))
    w._v3_ready=True;w._relayout_v3()


def register_button_rows(w,page):
    for layout in page.findChildren(QHBoxLayout):
        widgets=[layout.itemAt(i).widget() for i in range(layout.count()) if layout.itemAt(i).widget()]
        if len(widgets)>1 and all(isinstance(item,QPushButton) for item in widgets):
            layout.setDirection(QBoxLayout.TopToBottom);w._button_rows.append((layout,widgets))


def set_sidebar(w,collapsed,save=True):
    narrow=w.width()<1280*max(1,min(w.scale,1.2))
    if save and narrow:
        w._drawer_open=not bool(collapsed);w._sidebar_preference=False
    else:
        w._sidebar_preference=bool(collapsed)
        if not narrow:w._drawer_open=False
    if save:w.store.save_ui_prefs(sidebar_collapsed=w._sidebar_preference)
    if getattr(w,'_v3_ready',False):w._relayout_v3()


class ResponsiveWindowMixin:
    def resizeEvent(self,event):
        super().resizeEvent(event)
        if getattr(self,'_v3_ready',False):self._relayout_v3()

    def _relayout_v3(self):
        if not getattr(self,'_v3_ready',False):return
        narrow=self.width()<1280*max(1,min(self.scale,1.2))
        if not narrow:self._drawer_open=False
        rail=narrow or self._sidebar_preference
        width=72 if rail else round(238*max(1,min(self.scale,1.25)))
        self.sidebar_slot.setFixedWidth(width)
        expanded=self._drawer_open or not rail
        side_width=round(238*max(1,min(self.scale,1.25))) if self._drawer_open else width
        if self._drawer_open:
            self.sidebar.setParent(self.centralWidget());self.sidebar.setFixedWidth(side_width)
            x=self.centralWidget().width()-side_width if i18n.is_rtl() else 0
            self.sidebar.setGeometry(x,0,side_width,self.centralWidget().height())
            self.drawer_backdrop.setGeometry(self.centralWidget().rect());self.drawer_backdrop.show();self.drawer_backdrop.raise_()
            self.sidebar.show();self.sidebar.raise_()
        else:
            if self.sidebar.parentWidget()!=self.sidebar_slot:
                self.sidebar.setParent(self.sidebar_slot);self.sidebar_slot.layout().addWidget(self.sidebar)
            self.drawer_backdrop.hide();self.sidebar.setFixedWidth(side_width);self.sidebar.show()
        self.sidebar_collapsed=not expanded
        self.collapsed=not expanded  # upstream update-badge sizing contract
        self.sidebar.layout().setContentsMargins(8 if not expanded else 14,14,8 if not expanded else 14,12)
        self.wordmark.setVisible(expanded);self.version_label.setVisible(expanded)
        from crb.window import NAV
        for key,label,_icon in NAV:
            self.nav_buttons[key].setText('  '+tr(label).replace('&','&&') if expanded else '')
            icon_size=round(32*self.scale) if expanded else 30
            self.nav_buttons[key].setIconSize(QSize(icon_size,icon_size))
        from crb.window import LOGO_PATH
        self.logo.setPixmap(icons.logo_pixmap(LOGO_PATH,round(44*self.scale) if expanded else 40))
        self.btn_sidebar_toggle.blockSignals(True);self.btn_sidebar_toggle.setChecked(not expanded);self.btn_sidebar_toggle.blockSignals(False)
        text=tr('Hide sidebar') if expanded else tr('Show sidebar')
        self.btn_sidebar_toggle.setText(text if expanded else '')
        self.btn_sidebar_toggle.setToolTip(text+' (Ctrl+M)');self.btn_sidebar_toggle.setAccessibleName(text)
        if hasattr(self,'updates'):self.updates.fit_badge(not expanded)
        available=self.width()-width-2*(14 if narrow else 25)
        needed=self.footer_buttons.minimumSizeHint().width()+210*min(self.scale,1.2)
        self.footer_layout.setDirection(QBoxLayout.TopToBottom if available<needed else QBoxLayout.LeftToRight)
        self.content_layout.setContentsMargins(14 if narrow else 25,12 if narrow else 18,14 if narrow else 25,10)
        for layout,buttons in self._button_rows:
            need=sum(b.minimumSizeHint().width() for b in buttons)+max(0,len(buttons)-1)*layout.spacing()
            parent=layout.parentWidget();room=min(parent.width()-44,available-90) if parent else available-90
            layout.setDirection(QBoxLayout.LeftToRight if room>=need else QBoxLayout.TopToBottom)
        if hasattr(self,'kpi_grid'):self.kpi_grid.reflow()
