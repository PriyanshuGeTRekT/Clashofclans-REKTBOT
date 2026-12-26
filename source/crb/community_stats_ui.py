"""Optional reporting control, independent of bot accounts and attack settings."""
from PySide6.QtWidgets import QMessageBox
from crb import i18n
from crb.widgets import Card,SettingRow,ToggleSwitch
import community_stats

def build_card(scheme):
    ar=i18n.language()=='ar'
    card=Card('إحصائيات المجتمع' if ar else 'Community statistics','','info',scheme)
    switch=ToggleSwitch(scheme);switch.setChecked(community_stats.enabled())
    text=('مفعّلة افتراضيًا ويمكن إيقافها هنا. مشاركة إحصائيات الاستخدام والهجمات والغنائم مع clashvip.io. لا تُرسل أسماء الحسابات أو الصور. '
          'الإيقاف يحذف التقارير المعلقة؛ تبقى المجاميع المرسلة سابقًا.' if ar else
          'Enabled by default; you can disable it here. Share usage, completed attacks and loot with clashvip.io. No account names or screenshots. '
          'Disabling clears pending reports; previously sent aggregate totals remain.')
    card.add(SettingRow('المشاركة في إحصائيات المجتمع' if ar else 'Share community statistics',text,switch))
    def changed(value):
        try:community_stats.set_enabled(value)
        except Exception:
            switch.blockSignals(True);switch.setChecked(community_stats.enabled());switch.blockSignals(False)
            QMessageBox.warning(card,'Clash Rekt Bot','تعذر حفظ الإعداد.' if ar else 'Could not save the setting.')
    switch.toggled.connect(changed)
    if community_stats.enabled():community_stats._start()
    return card
