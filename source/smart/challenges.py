# smart/challenges.py - the Clan Games challenges by name, for "Which challenges" and "Which challenge first".
#
# A challenge picture in templates/clangames is called cg_goldgrab, cgarmy_dragon, cgspell_1_zap, ... and some
# challenges have several pictures (cg_destroyxbow, cg_destroyxbow2). Here every challenge has one name.
import re

GROUPS = (
    ('Loot and battles', (
        ('Gold Grab', 'cg_goldgrab'), ('Elixir Grab', 'cg_elixirgrab'), ('Dark Elixir Grab', 'cg_darkgrab'),
        ('Gold Challenge', 'cg_goldchallenge'), ('Elixir Challenge', 'cg_elixirchallenge'),
        ('Dark Elixir Challenge', 'cg_darkchallenge'), ('Star Collector', 'cg_starcollector'),
        ('Speedy Stars', 'cg_speedystars'), ('Winning Streak', 'cg_winstreak'),
        ('Destruction', 'cg_homedestrcution'), ('Building Breakdown', 'cg_buildingsmasher'),
        ('Wall Smasher', 'cg_wallsmasher'))),
    ('Destroy buildings', (
        ('Cannons', 'cg_destroycannon'), ('Archer Towers', 'cg_destroyarchertower'), ('Mortars', 'cg_destroymortar'),
        ('Air Defenses', 'cg_destroyairdefence'), ('Wizard Towers', 'cg_destroywizardtower'),
        ('Air Sweepers', 'cg_destroyairsweeper'), ('Hidden Teslas', 'cg_destroytesla'), ('X-Bows', 'cg_destroyxbow'),
        ('Inferno Towers', 'cg_destroyinferno'), ('Scattershots', 'cg_destroy_scattershot'),
        ("Builder's Huts", 'cg_destroy_builderhut'), ('Army Camps', 'cg_destroyarmycamp'),
        ('Laboratories', 'cg_destroylab'), ('Spell Factories', 'cg_destroyspell'),
        ('Dark Spell Factories', 'cg_destroydarkspell'), ('Gold Mines', 'cg_destroygoldpump'),
        ('Elixir Collectors', 'cg_destroyelixirpump'), ('Dark Elixir Drills', 'cg_darkpump'),
        ('Gold Storages', 'cg_destroygoldstorage'), ('Elixir Storages', 'cg_destroyelixirstorage'),
        ('Dark Elixir Storages', 'cg_destroydarkstorage'), ('Clan Castles', 'cg_lootcc'))),
    ('Hero hunting', (
        ('Hero Hunter', 'cg_herohunter'), ('King Hunter', 'cg_kinghunter'), ('Queen Hunter', 'cg_queenhunter'),
        ('Warden Hunter', 'cg_wardenhunter'), ('Champion Hunter', 'cg_championhunter'))),
    ('Heroes', (
        ('Barbarian King', 'cghero_king'), ('Archer Queen', 'cghero_queen'), ('Grand Warden', 'cghero_warden'),
        ('Minion Prince', 'cghero_minion_prince'), ('Dragon Duke', 'cghero_duke'))),
    ('Troops', (
        ('Barbarian', 'cgarmy_barbarian'), ('Archer', 'cgarmy_archer'), ('Giant', 'cgarmy_giant'),
        ('Goblin', 'cgarmy_goblin'), ('Wall Breaker', 'cgarmy_wall_breaker'), ('Balloon', 'cgarmy_balloon'),
        ('Wizard', 'cgarmy_wizard'), ('Healer', 'cgarmy_healer'), ('Dragon', 'cgarmy_dragon'),
        ('P.E.K.K.A', 'cgarmy_pekka'), ('Baby Dragon', 'cgarmy_baby_dragon'), ('Miner', 'cgarmy_miner'),
        ('Electro Dragon', 'cgarmy_edragon'), ('Yeti', 'cgarmy_yeti'), ('Minion', 'cgarmy_minion'),
        ('Hog Rider', 'cgarmy_hog_rider'), ('Valkyrie', 'cgarmy_valkyrie'), ('Golem', 'cgarmy_golem'),
        ('Witch', 'cgarmy_witch'), ('Lava Hound', 'cgarmy_lava_hound'), ('Bowler', 'cgarmy_bowler'),
        ('Ice Golem', 'cgarmy_ice_golem'), ('Headhunter', 'cgarmy_head_hunter'))),
    ('Spells', (
        ('Lightning Spell', 'cgspell_1_zap'), ('Healing Spell', 'cgspell_2_heal'), ('Rage Spell', 'cgspell_2_rage'),
        ('Jump Spell', 'cgspell_2_jump'), ('Freeze Spell', 'cgspell_1_freeze'), ('Clone Spell', 'cgspell_3_clone'),
        ('Invisibility Spell', 'cgspell_1_invisibility'), ('Poison Spell', 'cgspell_1_poison'),
        ('Haste Spell', 'cgspell_1_haste'), ('Skeleton Spell', 'cgspell_1_skeleton'), ('Bat Spell', 'cgspell_1_bat'))),
    ('Super Troops', (
        ('Super Barbarian', 'cgsuper_barbarian'), ('Super Archer', 'cgsuper_archer'), ('Super Giant', 'cgsuper_giant'),
        ('Sneaky Goblin', 'cgsuper_goblin'), ('Super Wall Breaker', 'cgsuper_wall_breaker'),
        ('Rocket Balloon', 'cgsuper_rocket_balloon'), ('Super Wizard', 'cgsuper_wizard'),
        ('Super Dragon', 'cgsuper_dragon'), ('Inferno Dragon', 'cgsuper_inferno_dragon'),
        ('Super Miner', 'cgsuper_miner'), ('Super Yeti', 'cgsuper_yeti'), ('Super Hog Rider', 'cgsuper_hog_rider'),
        ('Super Valkyrie', 'cgsuper_valkyrie'), ('Super Witch', 'cgsuper_witch'), ('Ice Hound', 'cgsuper_ice_hound'),
        ('Super Bowler', 'cgsuper_bowler'))),
)
FAMILY = {name: family for _title, group in GROUPS for name, family in group}
NAMES = tuple((title, tuple(name for name, _family in group)) for title, group in GROUPS)
# "Easiest first": what any army finishes in passing, then buildings every base has, then the rest. A troop or
# spell challenge changes the army, and a streak or a hero hunt can fail.
_PASSING = {'cg_goldgrab', 'cg_elixirgrab', 'cg_darkgrab', 'cg_goldchallenge', 'cg_elixirchallenge',
            'cg_darkchallenge', 'cg_starcollector', 'cg_homedestrcution', 'cg_buildingsmasher', 'cg_wallsmasher'}


def family(key):
    """The challenge a picture belongs to: cg_destroyxbow2 -> cg_destroyxbow."""
    key = str(key or '').strip().lower()
    return re.sub(r'\d+$', '', key) if key.startswith('cg_') else key


def effort(key):
    """0 easy ... 3 can fail."""
    key = family(key)
    if key in _PASSING:
        return 0
    if key.startswith(('cg_destroy', 'cg_darkpump', 'cg_lootcc')):
        return 1
    return 2 if key.startswith(('cgarmy_', 'cgspell_', 'cgsuper_')) else 3


def picked(cfg):
    """The challenges ticked under "Which challenges", as picture families. None: nothing is ticked, so all of
    them. An empty set: only names the bot does not know."""
    from smart import upgrade_names
    names = upgrade_names.wanted('CG_PICK', (cfg or {}).get('CG_PICK'))
    return {FAMILY[n] for n in names if n in FAMILY} if names else None
