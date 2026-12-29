# farming.py -- reconstructed from statically-decrypted Pyarmor bytecode (ACBot Basic v1.6.7)
# Python 3.10. Pyarmor enter/exit wrappers stripped; local names re-chosen from usage.
# Nested helper names (R, s, F, t, Z) are the real (minified) co_names from the binary.
import time
from attack import cards
from adb import tap, save_treasure_screenshot, swipe
from actions import (click_point, resolve_chest_reward_sequence, dismiss_home_star_bonus,
                     dismiss_home_popups, resolve_reward_scene, tap_return_home)
import fixed_points as fp
from walls import upgrade_walls
import random  # imported but unused in this module
from ui2_zoom import zoom_out, zoom_out_home
from attack import edragon as attack_edragon
from attack import dragon as attack_dragon
from attack import csv_script as attack_csv
import war
import builder_base
import village_rotation
from contextlib import nullcontext
import ranked
import scheduler
import battle_end
import control
import collect
import upgrades
import capital
import donate
import rewards
import obstacles
import trader
import treasury
import forge
import supertroop
import helperhut
import smart
from smart import builder_timers

from attack import scripted as attack_scripted
from attack import lootmax as attack_lootmax
ATTACK_STRATEGY_MODULES = {'edragon': attack_edragon, 'dragon': attack_dragon, 'csv': attack_csv,
                           **attack_scripted.strategy_modules()}
MIN_HOME_GOLD_BEFORE_ATTACK = 1700
LOW_GOLD_RECHECK_SECONDS = 180
CURRENT_ARMY_SLOT_INDEX = 8
BATTLE_END_KEYS = ('return_home', 'claim_reward', 'card_claim')
SEARCH_UNABLE_REGION = (420, 440, 1180, 550)
SEARCH_UNABLE_RETURN_HOME = (105, 800)
SEARCH_UNABLE_WAIT_SECONDS = 60
LEFTOVER_SWEEP_SECONDS = 12          # while waiting for the battle end: play cards that appeared later
SEARCH_CLOUD_REGION = (0, 700, 300, 900)       # "Return Home" on the "Searching for opponents..." screen
_state_cloud = {'count': 0}
_state_gold = {'until': 0.0}         # with little gold: when the collectors are looked at again
_state_no_armies = {}                # {account: until when it is played without choosing a saved army}
NO_ARMIES_RECHECK_SECONDS = 3600
HOME_WAIT_SECONDS = 45               # for the village to show; twice as long right after the game was restarted


def counted_gold(vision):
    """The home village gold, or None when the counters cannot be read (a window in front of them).
    FIX (29 Dec, issue 61): an unread counter came back as 0, was taken for an empty storage, and the next
    base was then attacked whatever the minimum loot said. Little gold now has to be read twice."""
    gold, elixir = vision.read_loot()
    if gold >= MIN_HOME_GOLD_BEFORE_ATTACK:
        return gold
    again, elixir2 = vision.read_loot()
    if again >= MIN_HOME_GOLD_BEFORE_ATTACK:
        return again
    return gold if gold == again and (gold or elixir or elixir2) else None


# FIX: the original returned 'RECOVERY' on a battle timeout without recording what was on screen.
# Save the frame and score the end-of-battle buttons on the whole screen (is_battle_end only looks
# at the bottom-centre region). Returns True when one of them is visible after all.
def _save_frame(vision, tag):
    # FIX: write the current screen to logs/<tag>_<time>.png before a recovery; returns the frame.
    import os
    import cv2
    screen = vision.grab()
    stamp = time.strftime('%Y-%m-%d_%H-%M-%S')
    os.makedirs('logs', exist_ok=True)
    path = os.path.join('logs', f'{tag}_{stamp}.png')
    cv2.imwrite(path, screen)
    print(f'[WATCHDOG] Screen saved to {path}')
    return screen


def _battle_timeout_snapshot(vision):
    import cv2
    try:
        screen = _save_frame(vision, 'battle_timeout')
        gray = cv2.cvtColor(screen, cv2.COLOR_BGR2GRAY)
        found = False
        for key in BATTLE_END_KEYS:
            res = cv2.matchTemplate(gray, vision.templates[key]['img'], cv2.TM_CCOEFF_NORMED)
            _mn, score, _ml, loc = cv2.minMaxLoc(res)
            print(f'[WATCHDOG] Timeout screen saved; {key} best={score:.3f} at {loc}')
            found = found or score >= 0.85
        return found
    except Exception as e:
        print(f'[WATCHDOG] Timeout snapshot failed: {e.__class__.__name__}: {e}')
        return False


# What "Only play for Clan Games" leaves out.
CG_ONLY_SKIPS = (
    'COLLECT_RESOURCES', 'CLAIM_EVENT_REWARDS', 'REMOVE_OBSTACLES', 'TREASURY_COLLECT', 'RAID_MEDALS_BUY',
    'HELPER_HUT_ENABLED',
    'SUPER_TROOP_ENABLED',
    'AUTO_UPGRADE_BUILDINGS', 'AUTO_UPGRADE_LAB', 'AUTO_UPGRADE_PETS', 'AUTO_UPGRADE_EQUIPMENT', 'UPGRADE_WALLS',
    'BB_ATTACKS_ENABLED', 'BB_ONLY', 'DONATE_ENABLED', 'DONATE_ONLY', 'WAR_ATTACKS_ENABLED', 'RANKED_ATTACKS_ENABLED',
    'CAPITAL_RAIDS_ENABLED', 'CAPITAL_CONTRIBUTE', 'FORGE_COLLECT', 'FORGE_CRAFT', 'SMART_ECON_IDLE_WHEN_FULL',
    'SMART_SPEND_AWARE', 'SWITCH_ON_LOOT_FULL', 'SWITCH_ON_BUILDERS_BUSY')


def _spend_on_walls(adb, vision, stats, cfg, pause_if_needed=None):
    """Upgrade walls when a builder is free."""
    if vision.read_builders_free() == 0 or vision.match_template_region(fp.UPGRADE_ZONE_REGION, 'upgrade_goblin_helper'):
        print('[WALLS]Builders busy, skipping wall upgrade')
        return
    upgrade_walls(adb, vision, stats, cfg, pause_if_needed)


def run_farming(adb, vision, stats, active_config, pause_if_needed,
                profile_manager=None, global_config=None, recovery=None, clan_games=None):
    # Runtime overlay only: turning this mode off restores the saved side tasks.
    cfg = active_config
    if cfg.get('HOME_ATTACK_ONLY', False):
        cfg = dict(cfg, **{key: False for key in CG_ONLY_SKIPS},
                   CLAN_GAMES=False, CG_ONLY=False, BB_ROTATE=False,
                   REQUEST_DONATIONS=False)
        print('[FARMING] Home Village attack-only mode: skipping side tasks')
    import walls as _walls
    _walls.SHARED_STATS = stats            # Builder Base walls count in the session stats too
    # 50% Loot Maxxing trains its own saved army (the replay's army) when a slot is set for it.
    if cfg.get('LOOTMAX_ENABLED', False) and int(cfg.get('LOOTMAX_ARMY_SLOT', CURRENT_ARMY_SLOT_INDEX)) != CURRENT_ARMY_SLOT_INDEX:
        cfg = dict(cfg, SELECTED_ARMY_SLOT=int(cfg['LOOTMAX_ARMY_SLOT']))
    cg = clan_games
    cg_only = bool(cg and cfg.get('CLAN_GAMES', False) and cfg.get('CG_ONLY', False))
    if cg_only:                            # NEW (23 Dec, issue 19): nothing but Clan Games
        cfg = dict(cfg, **{key: False for key in CG_ONLY_SKIPS})

    rotation = village_rotation.Rotation(cfg) if village_rotation.enabled(cfg) else None
    HOME = 'HOME'
    CHOOSE_ARMY = 'CHOOSE_ARMY'
    ARMY_DROPDOWN = 'ARMY_DROPDOWN'
    ARMY_BARS = 'ARMY_BARS'
    READY_TO_ATTACK = 'READY_TO_ATTACK'
    SEARCHING = 'SEARCHING'
    ATTACKING = 'ATTACKING'
    IN_BATTLE = 'IN_BATTLE'
    BATTLE_END = 'BATTLE_END'
    MAX_UI_RETRIES = 4
    MAX_SEARCH_FAILS = 11
    zero_reads = 0

    state = HOME
    army_for = 'farm'                    # which saved army is chosen: 'farm' or 'ranked'
    army_selected = False
    attack_menu_opened = False
    from attack.speed import BattleSpeed
    retry_count = 0
    skip_count = 0
    home_wait_start = None
    next_wait_log = 0.0
    home_close_next = 0.0  # FIX: rate-limits the close-X attempts in the home wait loop
    home_back_pressed = False
    low_gold_recovery = False
    vision.cached_siege_tab = None

    def _account_key():
        from smart.economy import _account
        return _account()[0]

    def _relaunched_at():
        return getattr(recovery, 'relaunched_at', 0.0)

    def R():
        # Run the error-popup watcher once, if the vision object provides it.
        checker = getattr(vision, 'check_error_popup_once', None)
        if not callable(checker):
            return None
        return checker()

    def s():
        # With little gold: empty the collectors first, then take the next base for its loot. Not looked at
        # again for LOW_GOLD_RECHECK_SECONDS.
        nonlocal low_gold_recovery

        def F():
            click_point(adb, fp.SAFE_CLOSE_POINT)
            click_point(adb, fp.SAFE_CLOSE_POINT)
            return counted_gold(vision)

        low_gold_recovery = False
        gold = F()
        if gold is not None and time.time() < _state_gold['until']:   # looked and collected a moment ago
            low_gold_recovery = gold < MIN_HOME_GOLD_BEFORE_ATTACK
            return True
        if gold is None or gold < MIN_HOME_GOLD_BEFORE_ATTACK:
            # a full-screen reward scene (Star Bonus Snack Pack: it opens a moment after the village was
            # confirmed) hides the gold counter, which then reads 0: open the reward and read again
            if resolve_reward_scene(adb, vision, allow_hits=True) is not None:
                time.sleep(1.0)
                gold = F()
        if gold is None:
            print('[STATUS] The gold counter could not be read, attacking with the minimum loot as set')
            return True
        if gold >= MIN_HOME_GOLD_BEFORE_ATTACK:
            return True
        # FIX (25 Dec, Discord: "it collects one mine and then waits"): one collector was tapped, then the bot
        # stood still for 3 minutes, twice, and attacked anyway. Now it collects everything there is to collect
        # and goes: a search costs far less than the threshold, and the next base is attacked whatever it holds.
        low_gold_recovery = True
        if cfg.get('HOME_ATTACK_ONLY', False):
            # Keep the normal low-gold search/recovery path, but do not start
            # collector chores in a mode that explicitly skips them.
            print(f'[STATUS] Only {gold} gold; attack-only mode skips collection')
            _state_gold['until'] = time.time() + LOW_GOLD_RECHECK_SECONDS
            return True
        print(f'[STATUS] Only {gold} gold, collecting from every collector before the next attack')
        try:
            zoom_out_home(vision)
            collect.run(vision, cfg)
            time.sleep(0.5)
        except Exception as e:
            print(f'[STATUS] Collecting failed: {e.__class__.__name__}: {e}')
        gold = F()
        _state_gold['until'] = time.time() + LOW_GOLD_RECHECK_SECONDS
        if gold is None or gold >= MIN_HOME_GOLD_BEFORE_ATTACK:
            low_gold_recovery = False
            print('[STATUS] Enough gold now, attacking')
        else:
            print(f'[STATUS] {gold} gold after collecting. Attacking the next base to get more')
        return True

    def t():
        # Open the attack ("Find a Match") screen from the home village.
        zoom_out()
        print('[SEARCH]Finding battle')
        attack_btn = vision.match_template_region(fp.HOME_ATTACK_BUTTON_REGION, 'attack_button')
        if attack_btn:
            tap(*attack_btn)
            time.sleep(0.5)
        else:
            print('[SEARCH] Attack button not found, ensure game language is set to English')
            tap(*fp.HOME_ATTACK_BUTTON)
            time.sleep(0.5)
        league = vision.match_template(vision.grab(), 'league_overview', 0.85)
        if league:
            tap(*fp.LEAGUE_OVERVIEW_CLOSE)
            time.sleep(0.3)
            tap(*fp.HOME_ATTACK_BUTTON)
            time.sleep(0.3)
            return None
        return None

    def Z():
        # True when the configured army slot is the "current army" slot (index 8) -> no army switch.
        return (int(cfg.get('SELECTED_ARMY_SLOT', 0) or 0) == CURRENT_ARMY_SLOT_INDEX
                or time.time() < _state_no_armies.get(_account_key(), 0.0))

    def no_saved_armies(what):
        """FIX (25 Dec, issue 39): a young village has no saved armies, so the list never opened and the bot
        restarted the game again and again. Attack with the army that is trained; look again in an hour."""
        _state_no_armies[_account_key()] = time.time() + NO_ARMIES_RECHECK_SECONDS
        print(f'[ARMY]{what}. Attacking with the army that is trained now. To let the bot choose an army, save '
              'one in the game (Army, then the save button), or set "Army to use" to the current army')
        for _ in range(3):
            if vision.is_home_village() or vision.find_army_button():
                break
            click_point(adb, fp.HOME_ARMY_TAB_CLOSE)
            time.sleep(0.8)

    while True:
        pause_if_needed()
        if getattr(vision, '_hard_popup_reset_requested', False):
            vision._hard_popup_reset_requested = False
            retry_count = 0
            skip_count = 0
            army_selected = False
            state = HOME
            print('[ERROR] Resuming from HOME')
            continue

        # ------------------------------------------------------------ HOME
        if state == HOME:
            if vision.match_template(vision.grab(), 'bb_detection', 0.85):
                print('[HOME]Detected Builder Base, returning to home village')
                swipe(*fp.BUILDER_SWIPE_DOWN)
                time.sleep(0.5)
                swipe(*fp.BUILDER_SWIPE_LEFT)
                time.sleep(0.5)
                bb_home = vision.match_template(vision.grab(), 'bb_home', 0.6)
                if bb_home:
                    tap(*bb_home)
                continue
            popup = R()
            if popup and popup.get('is_hard'):
                continue
            if not vision.is_home_village():
                now = time.time()
                if home_wait_start is None:
                    home_wait_start = now
                    next_wait_log = 0.0
                    home_back_pressed = False
                if now - home_wait_start > (HOME_WAIT_SECONDS if now - _relaunched_at() > 180 else HOME_WAIT_SECONDS * 2):
                    print('[HOME]Village wait timeout, triggering recovery')
                    return 'RECOVERY'
                # FIX: a CoC window left open (army, picker, info panel) hides the home markers;
                # try the standard top-right close X before falling back to a full CoC restart.
                # reward scene right after a battle (Snack Pack / Battle Bake): no reason to wait for it
                if 1.5 < now - home_wait_start <= 6 and now >= home_close_next:
                    if resolve_reward_scene(adb, vision, allow_hits=True) is not None:
                        home_close_next = time.time() + 0.5
                        continue
                    home_close_next = time.time() + 1.5
                if now - home_wait_start > 6 and now >= home_close_next:
                    waited = now - home_wait_start
                    if dismiss_home_popups(adb, vision) is not None:      # red X first
                        pass
                    # UPDATE: Star Bonus Snack Pack / chest scene: Continue, or open the pack first
                    elif resolve_reward_scene(adb, vision, allow_hits=True) is not None:
                        home_close_next = time.time() + 0.5
                        time.sleep(0.5)
                        continue
                    elif waited > 30 and not home_back_pressed:
                        # last step before a full restart: Android Back closes most windows
                        print('[HOME]Still not home, pressing Back')
                        adb.back()
                        home_back_pressed = True
                    else:
                        print('[HOME]Not home yet, tapping window close')
                        click_point(adb, fp.HOME_ARMY_TAB_CLOSE)
                    home_close_next = time.time() + 4.0
                if now >= next_wait_log:
                    print('[HOME]Waiting for home village')
                    next_wait_log = now + 2.0
                time.sleep(0.5)
                continue
            home_wait_start = None
            next_wait_log = 0.0
            if cg and cg.cached_cg_edit_challenge and getattr(cg, 'cg_army_temp_active', False):
                print('[ARMY]Resetting army to remove CG challenge troops')
                cg.reset_army_slot(adb, cfg)
                cg.cg_army_temp_active = False
                time.sleep(0.5)
            # FIX: is_home_village() also matches the Builder Base, and CoC reopens on the village that
            # was open last (e.g. a recovery relaunch right after a Builder Base visit). Sail home first.
            if cfg.get('DONATE_ONLY', False):
                # Donation-only mode: no attacks; keep the clan chat open and answer requests at once.
                gate = scheduler.gate(stats, cfg, pause_if_needed)
                if gate:
                    return gate
                if donate.run_only(adb, vision, cfg, stats, pause_if_needed) == 'RECOVERY':
                    return 'RECOVERY'
                continue
            if cfg.get('BB_ONLY', False):
                # new (Pro): Builder Base only mode - no home village attacks, stay on the BB.
                gate = scheduler.gate(stats, cfg, pause_if_needed)
                if gate:
                    return gate
                bb_result = builder_base.run_only(adb, vision, cfg, stats, pause_if_needed)
                if bb_result == 'RECOVERY':
                    return 'RECOVERY'
                if bb_result == 'skipped':
                    time.sleep(5)
                continue
            if builder_base.on_builder_base(vision):
                print('[HOME]On the Builder Base, taking the boat home')
                if not builder_base.go_home(vision):
                    return 'RECOVERY'
                continue
            click_point(adb, fp.SAFE_CLOSE_POINT)
            print('[HOME]Home Village confirmed')
            gate = scheduler.gate(stats, cfg, pause_if_needed)   # new: active hours / breaks / end conditions
            if gate:
                return gate
            if cfg.get('HOME_ATTACK_ONLY', False):
                # Keep scheduler, pause/stop, popup recovery and the chosen army
                # and attack filters. Everything below is optional village work.
                zoom_out()
                if not army_selected:
                    if Z():
                        army_selected = True
                        state = READY_TO_ATTACK
                    else:
                        state = CHOOSE_ARMY
                else:
                    state = READY_TO_ATTACK
                continue
            gate = smart.on_home(cfg, vision, stats, pause_if_needed)   # Smart page (all optional)
            full_action = None                  # every home storage full (issue 16): after the chores
            if gate in ('BUILDER_BASE', 'PROFILE_SWITCH'):
                full_action, gate = gate, None
            if gate:
                return gate
            print('[ZOOM] Zooming out')
            # Village-object chores need the reference zoom (zoomnorm.py: ~6 s on sceneries that zoom
            # out further); a plain zoom-out is enough when none of them is due.
            if (collect.due(cfg) or helperhut.due(cfg) or supertroop.due(cfg) or obstacles.due(cfg)
                    or forge.due(cfg) or treasury.due(cfg) or trader.due(cfg)):
                zoom_out_home(vision)
            else:
                zoom_out()
            if collect.due(cfg):                  # new: collectors, loot cart, gem box
                collect.run(vision, cfg)
                time.sleep(0.5)
            if helperhut.due(cfg):                # new: Builder's Apprentice / Lab Assistant
                helperhut.run(vision, cfg)
            if supertroop.due(cfg):               # new: boost super troops
                supertroop.run(vision, cfg)
            if obstacles.due(cfg):                # new: remove obstacles
                obstacles.run(vision, cfg)
            if treasury.due(cfg):                 # NEW (29 Dec, issue 58): the Clan Castle Treasury
                treasury.run(vision, cfg)
            if trader.due(cfg):                   # NEW (29 Dec, issue 28): buy with Raid Medals
                trader.run(vision, cfg)
            if rewards.due(cfg):                  # new: claim free event rewards
                rewards.run(vision, cfg)
            if donate.due(cfg):                   # new: donate to clan requests
                donate.run(vision, cfg, stats)
            started = 0
            if any(upgrades.due(cfg, k) for k in ('builders', 'lab', 'pets', 'equipment')):
                started = upgrades.run(vision, cfg)   # new: builder / lab / pet / equipment upgrades
                zoom_out()
                time.sleep(0.5)
            if cfg.get('UPGRADE_WALLS', False):
                # FIX (24 Dec, issue 25 "walls not upgrading"): this was the very last step before an attack,
                # after Clan Games, war, the Clan Capital and a whole Builder Base visit, and each of those
                # starts the round again. Now it is one of the chores of every look at the home village.
                _spend_on_walls(adb, vision, stats, cfg, pause_if_needed)
            if builder_timers.due(cfg, changed=bool(started)):
                builder_timers.run(vision, cfg)   # NEW (24 Dec, issue 14 / PR 30): times for Telegram /builders
            if forge.due(cfg):                    # NEW (23 Dec, issue 22): the Clan Capital Forge
                with rotation.capital_visit() if rotation else nullcontext():
                    forge.run(vision, cfg)
                if not full_action:
                    continue                      # storages may have room now: look at everything again
                zoom_out()                        # a switch or Builder Base visit is already decided
                time.sleep(0.5)
            if cg and cg.consume_cg_army_restore_pending():
                army_selected = False
            if rotation:
                full = rotation.home_full(vision)
                if full or rotation.home_due():
                    import main
                    result = builder_base.run(adb, vision, cfg, pause_if_needed, rotation=rotation, stats=stats)
                    if result in ('RECOVERY', 'END_CONDITION'):
                        return result
                    if result == builder_base.RESTARTED:
                        continue
                    blocked = full and result in ('full', 'skipped')
                    if cfg.get('MULTI_VILLAGE_ENABLED') and len(main.active_profiles) > 1:
                        name = main.active_profiles[main.current_profile_index]
                        if blocked:
                            main.loot_full_confirmed_profiles.add(name)
                        else:
                            main.loot_full_confirmed_profiles.discard(name)
                        if not set(main.active_profiles) <= main.loot_full_confirmed_profiles:
                            return 'PROFILE_SWITCH'
                        main.loot_full_confirmed_profiles.clear()
                    if blocked:
                        # No available village. Don't loop on the boat while both are full.
                        minutes = max(1, int(cfg.get('SMART_ECON_IDLE_MINUTES', 30) or 30))
                        rested = scheduler._idle(minutes * 60, 'No village has storage space available', pause_if_needed)
                        return 'RECOVERY' if rested else 'END_CONDITION'
                    rotation.restart_home()
                    continue
            if not rotation and full_action == 'PROFILE_SWITCH':
                return 'PROFILE_SWITCH'
            if not rotation and full_action == 'BUILDER_BASE':
                bb_result = builder_base.run(adb, vision, cfg, pause_if_needed, stats=stats)
                if bb_result in ('RECOVERY', 'skipped'):
                    from smart import economy as _economy
                    _economy.bb_unavailable()          # not again while this account stays full
                if bb_result == 'RECOVERY':
                    return 'RECOVERY'
                continue
            if not rotation and profile_manager and global_config and recovery:
                import main
                if cfg.get('MULTI_VILLAGE_ENABLED', False) and main.active_profiles and main.last_profile_switch:
                    should_switch = False
                    if cfg.get('SWITCH_ON_LOOT_FULL', False):
                        # (23 Dec, issue 21: walls come before the switch; they are one of the chores above)
                        loot_full = vision.is_loot_full()
                        if all(loot_full.values()):
                            profile_name = None
                            if 0 <= main.current_profile_index < len(main.active_profiles):
                                profile_name = main.active_profiles[main.current_profile_index]
                            if profile_name:
                                main.loot_full_confirmed_profiles.add(profile_name)
                            confirmed = len(main.loot_full_confirmed_profiles)
                            total = len(main.active_profiles)
                            if total > 0 and confirmed >= total:
                                # FIX (23 Dec, issue 21): this stopped the bot; now it rests and looks again
                                main.loot_full_confirmed_profiles.clear()
                                minutes = int(cfg.get('SMART_ECON_IDLE_MINUTES', 30) or 30)
                                rested = scheduler._idle(minutes * 60, 'Every storage of every account is full',
                                                         pause_if_needed)
                                return 'RECOVERY' if rested else 'END_CONDITION'
                            print('[FARMING] All loot storages full, switching profile')
                            should_switch = True
                        else:
                            if 0 <= main.current_profile_index < len(main.active_profiles):
                                main.loot_full_confirmed_profiles.discard(
                                    main.active_profiles[main.current_profile_index])
                            not_full = [name for name, full in loot_full.items() if not full]
                            print(f"[FARMING] Loot not full yet: {', '.join(not_full)}")
                    elif cfg.get('SWITCH_ON_BUILDERS_BUSY', False):
                        # new (Pro): leave a village once all its builders are working and it
                        # has been played for the minimum time (VILLAGE_SWITCH_MINUTES).
                        builders_free = vision.read_builders_free()
                        played = time.time() - main.last_profile_switch
                        if (builders_free == 0 and
                                played >= cfg.get('VILLAGE_SWITCH_MINUTES', 30) * 60):
                            print('[FARMING] All builders busy, switching profile')
                            should_switch = True
                    else:
                        now = time.time()
                        switch_interval = cfg.get('VILLAGE_SWITCH_MINUTES', 30) * 60
                        if now - main.last_profile_switch >= switch_interval:
                            print('[FARMING] Profile switch timer reached, returning to main loop')
                            should_switch = True
                    if should_switch:
                        return 'PROFILE_SWITCH'
            if cfg.get('CLAN_GAMES', False):
                print('[CLAN GAMES]Checking challenges')
                if cg:
                    cg.run()
                time.sleep(1.0)
                if cg_only:
                    gate = cg.only_gate(cfg, pause_if_needed)
                    if gate == 'AGAIN':
                        continue
                    if gate:
                        return gate
            if war.due(cfg):  # new: Clan War / CWL attack when one is available (WAR_ATTACKS_ENABLED)
                war_result = war.run(adb, vision, cfg, ATTACK_STRATEGY_MODULES, pause_if_needed)
                if war_result == 'RECOVERY':
                    return 'RECOVERY'
                if war_result == 'attacked':
                    continue
            if capital.contribute_due(cfg):  # NEW (22 Dec, issue 11): Capital Gold into the Capital Treasury
                with rotation.capital_visit() if rotation else nullcontext():
                    if capital.contribute(vision) == 'RECOVERY':
                        return 'RECOVERY'
                continue
            if capital.due(cfg):  # new: Clan Capital raid attacks (raid weekends)
                with rotation.capital_visit() if rotation else nullcontext():
                    if capital.run(adb, vision, cfg, pause_if_needed) == 'RECOVERY':
                        return 'RECOVERY'
                continue
            if not rotation and builder_base.due(cfg):  # new: Builder Base battles every BB_INTERVAL_MINUTES
                if builder_base.run(adb, vision, cfg, pause_if_needed, stats=stats) == 'RECOVERY':
                    return 'RECOVERY'
                continue
            if (cfg.get('CLAN_GAMES', False) and cg and cg.cached_cg_edit_challenge
                    and cg.has_pending_non_exempt_edit(cfg) and army_selected):
                print('[ARMY]Resetting base army before army edit')
                army_selected = False
            if not army_selected:
                if Z():
                    print('[ARMY]Army selection OFF')
                    army_selected = True
                    state = READY_TO_ATTACK
                    continue
                state = CHOOSE_ARMY
                continue
            state = READY_TO_ATTACK
            continue

        # ------------------------------------------------------------ CHOOSE_ARMY
        elif state == CHOOSE_ARMY:
            if Z():
                print('[ARMY]army selection off attacking')
                army_selected = True
                state = READY_TO_ATTACK
                continue
            if not attack_menu_opened:
                pause_if_needed()
                s()  # return value (True / 'RECOVERY') is discarded
                click_point(adb, fp.SAFE_CLOSE_POINT)
                t()
                attack_menu_opened = True
            btn = None
            for _ in range(10):
                btn = vision.find_army_button()
                if btn:
                    break
                time.sleep(0.2)
            if not btn:
                if smart.heal(cfg, vision, 'army_button'):    # Smart page: re-learn a redrawn button
                    continue
                print('[ARMY]Edit Army button not found, triggering recovery')
                return 'RECOVERY'
            print('[ARMY]Opening army menu')
            click_point(adb, btn)
            time.sleep(0.5)
            state = ARMY_DROPDOWN
            continue

        # ------------------------------------------------------------ ARMY_DROPDOWN
        elif state == ARMY_DROPDOWN:
            btn = vision.find_army_dropdown()
            if btn:
                retry_count = 0
                click_point(adb, btn)
                state = ARMY_BARS
                continue
            retry_count += 1
            if retry_count >= MAX_UI_RETRIES * 3:        # about 6 s: the army window opens slowly on a slow PC
                retry_count = 0
                no_saved_armies('The list of saved armies was not found')
                army_selected = True
                attack_menu_opened = bool(vision.find_army_button())      # still in the attack menu
                state = READY_TO_ATTACK
                continue
            time.sleep(0.4)
            continue

        # ------------------------------------------------------------ ARMY_BARS
        elif state == ARMY_BARS:
            if Z():
                print('[ARMY]army selection off attacking')
                click_point(adb, fp.HOME_ARMY_TAB_CLOSE)
                army_selected = True
                time.sleep(0.2)
                state = READY_TO_ATTACK
                continue
            bars = vision.find_army_bars()
            if not bars:
                retry_count += 1
                if retry_count < MAX_UI_RETRIES * 2:
                    time.sleep(0.4)
                    continue
                retry_count = 0
                no_saved_armies('No saved army in the list')
                army_selected = True
                attack_menu_opened = bool(vision.find_army_button())
                state = READY_TO_ATTACK
                continue
            retry_count = 0
            slot = cfg.get('SELECTED_ARMY_SLOT', 0)
            if army_for == 'ranked' and ranked.army_slot(cfg) is not None:
                slot = ranked.army_slot(cfg)
            strategy_name = cfg.get('SELECTED_ATTACK_STRATEGY', 'unknown')
            print(f'[ARMY]Setting army to ({strategy_name})')
            if slot < len(bars):
                click_point(adb, bars[slot])
                print(f'[ARMY]({strategy_name}) Successfully selected')
                time.sleep(0.1)
            okay = vision.find_okay_button()
            if okay:
                click_point(adb, okay)
                time.sleep(0.1)
            okay2 = vision.find_okay_button()
            if okay2:
                click_point(adb, okay2)
                time.sleep(0.1)
            click_point(adb, fp.HOME_ARMY_TAB_CLOSE)
            army_selected = True
            time.sleep(0.5)
            state = READY_TO_ATTACK
            continue

        # ------------------------------------------------------------ READY_TO_ATTACK
        elif state == READY_TO_ATTACK:
            pause_if_needed()
            if not attack_menu_opened:
                s()  # return value discarded
                t()
            attack_menu_opened = False
            ranked_action = ranked.handle_battle_menu(vision, cfg)  # new: Ranked Battle sign-up / attacks
            # NEW (25 Dec, issue 27): ranked battles can use a saved army of their own
            army = 'ranked' if ranked_action == 'match' and ranked.army_slot(cfg) is not None else 'farm'
            if ranked_action != 'signup' and army != army_for and not Z():
                army_for = army
                print(f"[ARMY]Switching to the army for {'ranked battles' if army == 'ranked' else 'farming'}")
                attack_menu_opened = True
                state = CHOOSE_ARMY
                continue
            if ranked_action == 'match':
                ranked_result = ranked.run_match(adb, vision, cfg, ATTACK_STRATEGY_MODULES, pause_if_needed)
                if ranked_result == 'RECOVERY':
                    return 'RECOVERY'
                if ranked_result == 'attacked':
                    state = HOME
                    continue
            elif ranked_action:
                time.sleep(1.0)
            if vision.match_template_region(fp.HOME_ATTACK_TIMEOUT_REGION, 'attack_timeout'):
                print('[SEARCH]Attack unavailable, waiting')
                while vision.match_template_region(fp.HOME_ATTACK_TIMEOUT_REGION, 'attack_timeout'):
                    time.sleep(5)
                    pause_if_needed()
            click_point(adb, fp.HOME_FIND_BATTLE_BUTTON)
            time.sleep(0.5)
            if cg and not cfg.get('CLAN_GAMES', False):
                if (cg.cached_cg_super or cg.cg_super_selected or cg.cached_cg_edit_challenge
                        or cg.cg_army_temp_active or cg.cg_army_restore_pending):
                    cg.cached_cg_super = None
                    cg.cg_super_selected = False
                    cg.cached_cg_edit_challenge = None
                    cg.cg_army_temp_active = False
                    cg.cg_army_restore_pending = False
            # FIX: with "Current Army" (slot 8) undo the previous challenge edit before attacking again
            if cg and getattr(cg, 'slot8_restore', None) and not cg.cg_army_temp_active:
                cg.restore_slot8_edit()
                time.sleep(0.3)
            if cfg.get('CLAN_GAMES', False) and cg and cg.cached_cg_edit_challenge:
                cg.apply_cg_edit_if_needed(adb, cfg)
                if getattr(cg, 'cg_army_restore_pending', False):
                    print('[ARMY]CG edit failed after removal, restoring base army before attacking')
                    army_selected = False
                    # FIX: SAFE_CLOSE_POINT lands inside the full-screen "My Army" window and closes
                    # nothing, so the home check then waited 45 s and force-restarted CoC. The red X
                    # closes the troop picker first, then the army window.
                    for _ in range(3):
                        click_point(adb, fp.HOME_ARMY_TAB_CLOSE)
                        time.sleep(0.8)
                        if vision.is_home_village():
                            break
                    state = HOME
                    continue
                time.sleep(0.4)
            if cfg.get('CLAN_GAMES', False) and cg and cg.cached_cg_super:
                print('[FARMING]Handling CG troop request')
                cg._handle_cg_troops()
                time.sleep(0.5)
            elif cfg.get('REQUEST_DONATIONS', False):
                request_btn = vision.find_request_available()
                if request_btn:
                    print('[CC]Requesting donations')
                    tap(*request_btn)
                    time.sleep(0.1)
                    tap(*fp.HOME_SEND_TROOP_REQUEST)
                    time.sleep(0.6)
            click_point(adb, fp.HOME_CONFIRM_ATTACK_BUTTON)
            zero_reads = 0
            print('[SEARCH]Searching')
            state = SEARCHING
            continue

        # ------------------------------------------------------------ SEARCHING
        elif state == SEARCHING:
            if vision.is_in_battle():
                retry_count = 0
                gold, elixir, dark = vision.stable_loot_read() or (0, 0, 0)
                print(f'[SEARCH]G:{gold} E:{elixir} D:{dark}')
                if gold == 0 and elixir == 0 and dark == 0:
                    R()
                    zero_reads += 1
                    if zero_reads >= 3:
                        if not vision.has_battle_next():
                            print('[SEARCH] Three empty loot reads without Next, recovering')
                            return 'RECOVERY'
                        print('[SEARCH] Three empty loot reads, skipping this base')
                        click_point(adb, fp.BATTLE_NEXT_BUTTON)
                        zero_reads = 0
                        time.sleep(2)
                    else:
                        time.sleep(1)
                    continue
                zero_reads = 0
                if low_gold_recovery:
                    low_gold_recovery = False
                    skip_count = 0
                    print('[SEARCH]Low-gold recovery active. Ignoring attack filters for this attack')
                    state = ATTACKING
                    time.sleep(1.5)
                    continue
                if smart.on_search_loot(cfg, vision, gold, elixir, dark,
                                        'lootmax' if cfg.get('LOOTMAX_ENABLED', False)
                                        else str(cfg.get('SELECTED_ATTACK_STRATEGY', '')).strip()) == 'skip':
                    # Smart page: full storages / a base this army fails on -> Next, like "Loot bad"
                    R()
                    skip_count += 1
                    click_point(adb, fp.BATTLE_NEXT_BUTTON)
                elif cfg.get('XP_FARMING', False):
                    # new (Pro): XP farming - attack every base regardless of loot (experience
                    # comes from destroyed buildings, not loot; pair with END_BATTLE_* to keep
                    # attacks short).
                    skip_count = 0
                    print('[SEARCH]XP farming: attacking regardless of loot')
                    state = ATTACKING
                # FIX (29 Dec, issue 61): 2,000,000 gold or elixir used to be attacked whatever the other two
                # minimums said, and a number read ten times too high was enough for it
                elif (gold >= cfg.get('ATTACK_MIN_GOLD', 0)
                        and elixir >= cfg.get('ATTACK_MIN_ELIXIR', 0)
                        and dark >= cfg.get('ATTACK_MIN_DARK', 0)):
                    skip_count = 0
                    print('[SEARCH]Loot good. Attacking')
                    state = ATTACKING
                else:
                    R()
                    skip_count += 1
                    if skip_count > 5:
                        R()
                    print('[SEARCH]Loot bad, skipping')
                    click_point(adb, fp.BATTLE_NEXT_BUTTON)
            else:
                zero_reads = 0
                retry_count += 1
                # FIX: "Unable to attack Village! Try again later." (shown while the server still
                # holds a previous battle, e.g. after CoC was killed mid-attack). Go home and wait
                # instead of relaunching CoC, which only restarts the same wait.
                if vision.match_template_region(SEARCH_UNABLE_REGION, 'search_unable_to_attack', 0.8):
                    print(f'[SEARCH] Unable to attack right now, returning home and waiting {SEARCH_UNABLE_WAIT_SECONDS} s')
                    tap(*SEARCH_UNABLE_RETURN_HOME)
                    retry_count = 0
                    time.sleep(SEARCH_UNABLE_WAIT_SECONDS)
                    state = HOME
                    continue
                if retry_count >= MAX_SEARCH_FAILS:
                    # FIX: most "stuck" searches (5 of 7 saved screens) are the game's own "Searching
                    # for opponents..." cloud taking long. Its Return Home button gets us out without
                    # killing the game; only a third cloud in a row still restarts it.
                    cloud = vision.match_template_region(SEARCH_CLOUD_REGION, 'search_cloud_return_home', 0.85)
                    if cloud and _state_cloud['count'] < 2:
                        _state_cloud['count'] += 1
                        print(f"[SEARCH] Opponent search is hanging, returning home and searching again "
                              f"({_state_cloud['count']}/2)")
                        tap(*cloud)
                        retry_count = 0
                        time.sleep(5)
                        state = HOME
                        continue
                    _state_cloud['count'] = 0
                    if low_gold_recovery:            # most likely the game wants gold for the search
                        print(f'[SEARCH] No battle was found and there is little gold. Waiting '
                              f'{LOW_GOLD_RECHECK_SECONDS // 60} min for the collectors')
                        for _ in range(LOW_GOLD_RECHECK_SECONDS):
                            pause_if_needed()
                            if not control.BotControl.running:
                                break
                            time.sleep(1)
                        _state_gold['until'] = 0.0
                        return 'RECOVERY'
                    print('[SEARCH] Stuck searching, triggering recovery')
                    try:  # FIX: record what CoC was showing instead of restarting it blind
                        _save_frame(vision, 'search_stuck')
                    except Exception as e:
                        print(f'[WATCHDOG] Screen save failed: {e.__class__.__name__}: {e}')
                    return 'RECOVERY'
            time.sleep(1.5)
            continue

        # ------------------------------------------------------------ ATTACKING
        elif state == ATTACKING:
            _state_cloud['count'] = 0
            strategy = str(cfg.get('SELECTED_ATTACK_STRATEGY', '')).strip()
            module = ATTACK_STRATEGY_MODULES.get(strategy)
            if cfg.get('LOOTMAX_ENABLED', False):      # "50% Loot Maxxing" switch overrides the strategy
                strategy, module = 'lootmax', attack_lootmax
            if not module:
                strategy = 'edragon'
                module = ATTACK_STRATEGY_MODULES[strategy]
                print('[ATTACK] Locked strategy selected in config; using edragon fallback')
            restarts = getattr(vision, '_game_restarts', 0)   # issue 4: a restart from here on ends the battle
            cards.reset()
            vision.last_th_pos = None            # this base's Town Hall, or the base centre: never the last one
            vision.last_th_name = None
            attack_start = time.time()
            try:
                used = module.run_attack(adb, vision, cfg)
                if used == 'RECOVERY':
                    cards.stop()
                    print('[ATTACK] Deployment cancelled; recovering instead of waiting for a battle result')
                    return 'RECOVERY'
                if isinstance(used, str):        # a strategy handed the attack to another one
                    strategy = used
                # NEW (20 Dec): every card left in the bar (every page of a scrolling bar) is used for
                # what it is: troops by role, spells queued for their moment (attack/cards.py). Loot
                # Maxxing places its own cards and ends the battle itself.
                if strategy == 'lootmax':
                    cards.stop()
                else:
                    cards.started(seconds_ago=max(0.0, time.time() - attack_start - 4))
                    try:
                        cards.play_bar(vision, 'left over or beyond the end of the bar')
                    except Exception as e:
                        print(f'[ATTACK] Cards left in the bar were not played: {e.__class__.__name__}: {e}')
                print('[BATTLE] Attack finished, waiting for battle to end')
            except Exception as e:
                print(f"[ATTACK] Strategy '{strategy}' crashed: {e.__class__.__name__}: {e}")
                return 'RECOVERY'
            speed = BattleSpeed()
            state = IN_BATTLE
            continue

        # ------------------------------------------------------------ IN_BATTLE
        elif state == IN_BATTLE:
            battle_start = time.time()
            battle_end.reset()
            home_looks = 0
            frozen = builder_base._FreezeCheck()   # new: a hung game (dimmed, clock stopped) -> recover now
            while True:
                pause_if_needed()
                if builder_base.restarted_since(vision, restarts):   # FIX (issue 4): the battle is gone
                    print('[BATTLE] The game was restarted during the battle, going back to the village')
                    cards.stop()
                    state = HOME
                    break
                frame = vision.grab()            # FIX (23 Dec, forum): one screenshot for every check of this round
                if frozen.update(frame):
                    print(f'[WATCHDOG] Game frozen for {builder_base.FROZEN_SECONDS} s during the battle, recovering')
                    _save_frame(vision, 'battle_frozen')
                    return 'RECOVERY'
                # FIX (25 Dec, issue 38): after a pause the user can have finished the battle and be home already.
                # Nothing on the village says "battle ended", so the bot waited 4 minutes and restarted the game.
                home_looks = home_looks + 1 if vision.is_home_village() else 0
                if home_looks >= 2:
                    print('[BATTLE] The village is on the screen, so the battle is over')
                    cards.stop()
                    state = HOME
                    break
                if home_looks:
                    time.sleep(0.7)
                    continue
                if battle_end.enabled(cfg) and battle_end.check(vision, cfg):
                    time.sleep(1.0)        # new: ended early (stars / damage / no progress)
                    continue               # the screenshot of this round is from before that
                if time.time() - battle_start > 240:
                    popup = R()
                    if builder_base.restarted_since(vision, restarts):     # R() ran the restart itself
                        print('[BATTLE] The game was restarted during the battle, going back to the village')
                        cards.stop()
                        state = HOME
                        break
                    if popup:
                        if popup.get('is_hard'):
                            print('[WATCHDOG] Battle timeout: hard error, resetting')
                            break
                        print('[WATCHDOG] Battle timeout: error dismissed, retrying')
                        battle_start = time.time()
                        continue
                    print('[WATCHDOG] Battle timeout with no popup handled')
                    if _battle_timeout_snapshot(vision):
                        print('[BATTLE] End screen found outside the expected region')
                        retry_count = 0
                        state = BATTLE_END
                        break
                    return 'RECOVERY'
                with cards.still(vision, frame):
                    ended = vision.is_battle_end()
                    picked = False if ended else cards.claim_reward(vision)
                if ended:
                    retry_count = 0
                    state = BATTLE_END
                    break
                if picked:
                    # FIX (11 Dec, seen live): a reward can be troops (an x21 card appeared at the
                    # start of the bar after the attack had finished) and they were never used.
                    try:                         # reward troops / spells right away
                        cards.play_bar(vision, 'from the reward')
                    except Exception as e:
                        print(f'[DEPLOY] Reward cards not played: {e.__class__.__name__}: {e}')
                # A stale spell queue must not suppress the last-minute button.
                if not picked and (not cards.pending() or time.time() - attack_start >= 120):
                    speed.check(vision, frame, tap)
                # spells that are due, and every few seconds the whole bar: cards that appeared later
                cards.in_battle(vision, None if picked else frame)
                time.sleep(1.5)
            continue

        # ------------------------------------------------------------ BATTLE_END
        elif state == BATTLE_END:
            cards.stop()
            print('[BATTLE]Battle ended')
            gold, elixir, dark = vision.read_battle_end_loot()
            stats.gold_gained += gold
            stats.elixir_gained += elixir
            stats.dark_gained += dark
            stats.update_hourly_rates()
            stars = vision.detect_battle_end_stars()
            stats.total_attacks += 1
            stats.record_stars(stars)
            stats.record_townhall(vision.last_th_name)
            # new: per-battle result line, so strategies can be compared from the session log
            print(f"[BATTLE] Result: {stars} star(s), loot {gold}/{elixir}/{dark} "
                  f"({strategy or '?'})")
            smart.on_battle_end(cfg, vision, stats, strategy, stars, gold, elixir, dark)
            chest = None
            if vision.templates.get('claim_reward'):
                chest = vision.match_template(vision.grab(), 'claim_reward', 0.85)
            card = None
            if vision.templates.get('card_claim'):
                card = vision.match_template(vision.grab(), 'card_claim', 0.85)
            if card:
                print('[CARD] Card Detected')
                tap(*card)
                time.sleep(5)
                for _ in range(5):
                    tap(832, 584)
                    time.sleep(0.1)
                time.sleep(4)
                tap(832, 784)
            elif chest:
                print('[TREASURE] Treasure Chest detected')
                tap(*chest)
                resolve_chest_reward_sequence(vision, tap, save_treasure_screenshot)
            else:
                tap_return_home(adb, vision)
            time.sleep(3)
            dismiss_home_star_bonus(adb, vision)
            vision.cached_siege_tab = None
            if cg:
                if stars >= 1:
                    cg.mark_cg_army_attack_completed()
            state = HOME
            continue
