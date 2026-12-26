"""Ensure shipped UI images are used and included by the upstream updater."""
from pathlib import Path
import importlib.util,json,sys,unittest
ROOT=Path(__file__).resolve().parents[1];ASSETS=ROOT/'source/crb/assets'
sys.path.insert(0,str(ROOT/'source'))
from crb.game_art import PETS

class AssetTests(unittest.TestCase):
    def test_each_added_png_has_a_live_consumer(self):
        expected={f'game_art/{name}.png' for name in ('town_hall','gold_storage','builder_s_hut','clan_castle','laboratory','pet_house')}
        expected.update(f'game_art/{name}.png' for name,_ in PETS)
        expected.update(f'resources/{name}.png' for name in ('attack','dark','donated','elixir','gold','requests','walls'))
        expected.update(f'navigation/fantasy/{name}.png' for name in ('accounts','appearance','emulator','smart'))
        expected.update(f'townhalls/th{level:02}.png' for level in range(1,20))
        expected.add('upgrade_art/troop_electro_dragon.png')
        actual={str(p.relative_to(ASSETS)).replace('\\','/') for group in ('game_art','resources','navigation','townhalls','upgrade_art') for p in (ASSETS/group).rglob('*.png')}
        self.assertEqual(actual,expected)

    def test_manifest_only_references_shipped_images(self):
        manifest=json.loads((ASSETS/'game_art/manifest.json').read_text(encoding='utf-8'))
        for section in ('buildings','heroes','pets'):
            for item in manifest.get(section,{}).values():self.assertTrue((ASSETS/'game_art'/item['file']).is_file())

    def test_update_package_contains_all_ui_assets(self):
        spec=importlib.util.spec_from_file_location('asset_update_engine',ROOT/'source/updates/engine.py')
        engine=importlib.util.module_from_spec(spec);spec.loader.exec_module(engine)
        shipped=set(engine.collect_files(ROOT))
        for p in ASSETS.rglob('*'):
            if p.is_file():self.assertIn(str(p.relative_to(ROOT)).replace('\\','/'),shipped)

if __name__=='__main__':unittest.main()
