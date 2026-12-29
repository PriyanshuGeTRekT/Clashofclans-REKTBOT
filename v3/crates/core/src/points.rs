//! Places on the 1600x900 screen: (x, y) to tap, (x1, y1, x2, y2) an area, (x1, y1, x2, y2, ms) a swipe.
#![allow(dead_code)]

pub const HOME_UPGRADES_BUTTON: (i32, i32) = (753, 57);
pub const HOME_ATTACK_BUTTON: (i32, i32) = (104, 791);
pub const HOME_FIND_BATTLE_BUTTON: (i32, i32) = (265, 662);
pub const HOME_ATTACK_TIMEOUT_REGION: (i32, i32, i32, i32) = (77, 595, 471, 732);
pub const HOME_ATTACK_BUTTON_REGION: (i32, i32, i32, i32) = (10, 703, 197, 888);
pub const HOME_CONFIRM_ATTACK_BUTTON: (i32, i32) = (1421, 799);
pub const HOME_ARMY_TAB_CLOSE: (i32, i32) = (1547, 81);
pub const HOME_SEND_TROOP_REQUEST: (i32, i32) = (985, 625);
pub const HOME_OPEN_SETTINGS: (i32, i32) = (85, 100);
pub const HOME_SETTINGS_TAB: (i32, i32) = (1265, 75);
pub const HOME_OPEN_PROFILES: (i32, i32) = (1054, 172);
pub const HOME_CLOSE_SETTINGS: (i32, i32) = (1398, 70);
pub const HOME_CLOSE_PROFILES: (i32, i32) = (54, 60);
pub const SAFE_CLOSE_POINT: (i32, i32) = (1544, 578);
pub const ERROR_POPUP_CHECK_REGION: (i32, i32, i32, i32) = (290, 200, 1310, 700);
pub const COLLECTOR_SEARCH_REGION: (i32, i32, i32, i32) = (112, 111, 1488, 877);
pub const HOME_ACTIVATE_SUPER_REGION: (i32, i32, i32, i32) = (691, 232, 1563, 374);
pub const HOME_ACTIVATE_SUPER_DARK: (i32, i32) = (949, 669);
pub const UPGRADE_ZONE_REGION: (i32, i32, i32, i32) = (1420, 635, 1488, 683);
pub const HOME_BUILDER_COUNT_REGION: (i32, i32, i32, i32) = (1418, 671, 1493, 714);
pub const BUILDER_SWIPE_DOWN: (i32, i32, i32, i32, i32) = (900, 300, 800, 300, 250);
pub const BUILDER_SWIPE_LEFT: (i32, i32, i32, i32, i32) = (600, 300, 600, 450, 150);
pub const LEAGUE_OVERVIEW_CLOSE: (i32, i32) = (1548, 89);
pub const BATTLE_NEXT_BUTTON: (i32, i32) = (1476, 642);
pub const BATTLE_END_BUTTON: (i32, i32) = (117, 673);
pub const BATTLE_END_CONFIRM_BUTTON: (i32, i32) = (982, 583);
pub const BATTLE_RETURN_HOME_BUTTON: (i32, i32) = (807, 770);
pub const BATTLE_FASTFORWARD_REGION: (i32, i32, i32, i32) = (0, 0, 1600, 900);
pub const PICK_BATTLE_REWARD_ENABLED: bool = true;
pub const PICK_BATTLE_REWARD_REGION: (i32, i32, i32, i32) = (503, 120, 1101, 272);
pub const PICK_BATTLE_REWARD_THRESHOLD: f32 = 0.85;
pub const PICK_BATTLE_REWARD_TAP: (i32, i32) = (1122, 428);
pub const PICK_END_BATTLE_REWARD_TAP: (i32, i32) = (466, 464);
pub const WALL_UPGRADE_GOLD_BUTTON: (i32, i32) = (975, 699);
pub const WALL_UPGRADE_ELIXIR_BUTTON: (i32, i32) = (1160, 699);
pub const WALL_UPGRADE_MORE_BUTTON: (i32, i32) = (801, 692);
pub const WALL_CONFIRM_BUTTON: (i32, i32) = (1115, 784);
pub const WALL_CHAIN_CONFIRM_BUTTON: (i32, i32) = (972, 584);
pub const WALL_ADD_BUTTON: (i32, i32) = (800, 698);
pub const WALL_REMOVE_BUTTON: (i32, i32) = (444, 698);
pub const WALL_COST_GOLD_REGION: (i32, i32, i32, i32) = (821, 638, 936, 656);
pub const WALL_COST_ELIXIR_REGION: (i32, i32, i32, i32) = (998, 638, 1113, 656);
pub const WALL_LEVEL_CHECK_REGION: (i32, i32, i32, i32) = (367, 624, 1237, 780);
pub const WALL_BUTTON_REGION: (i32, i32, i32, i32) = (207, 614, 1407, 791);
pub const WALL_UPGRADE_BOTTOM_SEARCH_REGION: (i32, i32, i32, i32) = (643, 167, 979, 701);
pub const EVENT_CHEST_CONTINUE_BUTTON: (i32, i32) = (813, 815);
pub const CHEST_CONTINUE_SEARCH_REGION: (i32, i32, i32, i32) = (0, 0, 1600, 900);
pub const CHEST_CONTINUE_MATCH_THRESHOLD: f32 = 0.85;
pub const TROOP_BAR_REGION: (i32, i32, i32, i32) = (17, 733, 1584, 884);
pub const HOME_BUTTONS_LEFT_REGION: (i32, i32, i32, i32) = (3, 3, 551, 893);
pub const HOME_BUTTONS_RIGHT_REGION: (i32, i32, i32, i32) = (1275, 465, 1593, 891);
pub const UPGRADE_LIST_REGION: (i32, i32, i32, i32) = (1175, 60, 1597, 800);
pub const HOME_BUILD_BUTTON: (i32, i32) = (1495, 800);
pub const HOME_MENU_BUILDERS_TAB: (i32, i32) = (1222, 850);
pub const HOME_MENU_CLOSE: (i32, i32) = (1572, 28);
pub const HOME_MENU_OPEN_CHECK_REGION: (i32, i32, i32, i32) = (1556, 12, 1590, 46);
pub const HOME_MENU_OPEN_MIN_RED_FRACTION: f32 = 0.15;
pub const HOME_LIST_SCROLL_UP_SHORTEN_PX: i32 = 30;
pub const HOME_STAR_BONUS_OKAY: (i32, i32) = (808, 765);
pub const HOME_GOLD_REGION: (i32, i32, i32, i32) = (1340, 33, 1524, 60);
pub const HOME_ELIXIR_REGION: (i32, i32, i32, i32) = (1340, 95, 1524, 122);
pub const LOOT_BAR_GOLD_REGION: (i32, i32, i32, i32) = (1250, 30, 1536, 36);
pub const LOOT_BAR_ELIXIR_REGION: (i32, i32, i32, i32) = (1250, 92, 1536, 98);
pub const LOOT_BAR_DARK_REGION: (i32, i32, i32, i32) = (1332, 153, 1536, 159);
pub const ENEMY_GOLD_REGION: (i32, i32, i32, i32) = (79, 112, 228, 143);
pub const ENEMY_ELIXIR_REGION: (i32, i32, i32, i32) = (78, 159, 228, 190);
pub const ENEMY_DARK_REGION: (i32, i32, i32, i32) = (78, 207, 228, 246);
pub const ENEMY_LOOT_ANCHOR_TOP_LEFT: (i32, i32) = (82, 85);
pub const ENEMY_LOOT_ANCHOR_SEARCH_REGION: (i32, i32, i32, i32) = (0, 40, 360, 200);
pub const ENEMY_LOOT_ANCHOR_THRESHOLD: f32 = 0.8;
pub const BATTLE_GOLD_TOP_REGION: (i32, i32, i32, i32) = (630, 393, 838, 433);
pub const BATTLE_ELIXIR_TOP_REGION: (i32, i32, i32, i32) = (630, 453, 838, 493);
pub const BATTLE_DARK_TOP_REGION: (i32, i32, i32, i32) = (655, 512, 838, 552);
pub const BATTLE_GOLD_TWO_ROWS_REGION: (i32, i32, i32, i32) = (630, 421, 838, 461);
pub const BATTLE_ELIXIR_TWO_ROWS_REGION: (i32, i32, i32, i32) = (630, 488, 838, 528);
pub const BATTLE_GOLD_BOTTOM_REGION: (i32, i32, i32, i32) = (1130, 440, 1255, 468);
pub const BATTLE_ELIXIR_BOTTOM_REGION: (i32, i32, i32, i32) = (1130, 486, 1255, 514);
pub const BATTLE_DARK_BOTTOM_REGION: (i32, i32, i32, i32) = (1130, 531, 1255, 559);
pub const TROOP_COUNT_BOX_WIDTH: i32 = 55;
pub const TROOP_COUNT_BOX_HEIGHT: i32 = 34;
pub const TROOP_COUNT_Y_OFFSET: i32 = 35;
pub const TROOP_COUNT_X_OFFSET: i32 = 45;
pub const TROOP_COUNT_BOX_WIDTH_SMALL: i32 = 55;
pub const TROOP_COUNT_BOX_HEIGHT_SMALL: i32 = 34;
pub const TROOP_COUNT_Y_OFFSET_SMALL: i32 = 25;
pub const TROOP_COUNT_X_OFFSET_SMALL: i32 = 45;
pub const BATTLE_STAR_POINTS: [(i32, i32); 3] = [(685, 190), (835, 190), (955, 175)];
pub const TH_ZONE_POLY: [(i32, i32); 6] = [(504, 720), (96, 416), (644, 13), (933, 8), (1475, 418), (1084, 712)];
pub const HOME_UPGRADE_LIST_TOP_REGION: (i32, i32, i32, i32) = (1218, 126, 1558, 211);
pub const HOME_UPGRADE_LIST_BOTTOM_REGION: (i32, i32, i32, i32) = (1221, 580, 1550, 722);
pub const HOME_UPGRADE_LIST_UP_START_REGION: (i32, i32, i32, i32) = (1218, 126, 1558, 211);
pub const BUILDER_SWIPE_UP: (i32, i32, i32, i32, i32) = (800, 300, 800, 400, 300);
pub const CLAN_GAMES_CLOSE: (i32, i32) = (1421, 59);
pub const CLAN_GAMES_REGION: (i32, i32, i32, i32) = (503, 141, 1443, 683);
pub const CLAN_GAMES_FINISHED_REGION: (i32, i32, i32, i32) = (161, 765, 468, 847);
pub const CLAN_GAMES_SWIPE: (i32, i32, i32, i32, i32) = (975, 638, 974, 287, 300);
pub const CLAN_GAMES_ACTIVE_REGION: (i32, i32, i32, i32) = (587, 157, 781, 390);
pub const CLAN_GAMES_COLOR_TEST: (i32, i32) = (620, 327);
pub const CC_TRASH: (i32, i32) = (1225, 672);
pub const CC_REQUEST: (i32, i32) = (1497, 725);
pub const CC_EDIT: (i32, i32) = (1111, 170);
pub const CC_CONFIRM: (i32, i32) = (1174, 774);
pub const CC_SWIPE: (i32, i32, i32, i32, i32) = (1206, 494, 660, 500, 700);
pub const CC_SWIPE_BACK: (i32, i32, i32, i32, i32) = (660, 500, 1206, 494, 700);
pub const CC_REQUEST_REGION: (i32, i32, i32, i32) = (277, 318, 1330, 678);
pub const EDIT_ARMY_TROOP: (i32, i32) = (757, 301);
pub const EDIT_ARMY_TROOP_SWIPE: (i32, i32, i32, i32, i32) = (1180, 700, 528, 700, 200);
pub const EDIT_ARMY_TROOP_SWIPE_BACK: (i32, i32, i32, i32, i32) = (528, 700, 1180, 700, 200);
pub const EDIT_ARMY_TROOP_STEP_SWIPE: (i32, i32, i32, i32, i32) = (1100, 700, 600, 700, 600);
pub const EDIT_ARMY_SEARCH_MAX_SWIPES: i32 = 8;
pub const EDIT_ARMY_TROOP_REMOVE1: (i32, i32) = (797, 265);
pub const EDIT_ARMY_TROOP_REMOVE2: (i32, i32) = (924, 263);
pub const EDIT_ARMY_SPELL: (i32, i32) = (764, 526);
pub const EDIT_ARMY_SPELL_REMOVE1: (i32, i32) = (797, 379);
pub const EDIT_ARMY_SPELL_REMOVE2: (i32, i32) = (925, 380);
pub const EDIT_ARMY_DONE: (i32, i32) = (322, 91);
pub const EDIT_ARMY_REGION: (i32, i32, i32, i32) = (25, 519, 1581, 885);
pub const NEW_UI_MATCH_THRESHOLD: f32 = 0.85;

/// Taps and swipes through the first-start tour: (wait in ms, points of the tap or swipe).
pub const NEW_UI_INTRO_STEPS: [(i32, &[i32]); 31] = [
    (3144, &[1495, 800]),
    (2189, &[1219, 42]),
    (1518, &[1215, 31]),
    (1410, &[1445, 860]),
    (950, &[1527, 852]),
    (1240, &[1098, 693]),
    (1043, &[1527, 80]),
    (1244, &[1334, 835]),
    (1238, &[1247, 142]),
    (745, &[1209, 837]),
    (1938, &[1514, 571]),
    (2307, &[96, 132]),
    (3141, &[1098, 525]),
    (1199, &[1401, 75]),
    (1882, &[96, 460]),
    (3147, &[1117, 657]),
    (1555, &[667, 402]),
    (1134, &[115, 808]),
    (1134, &[180, 203]),
    (654, &[178, 203]),
    (1088, &[174, 201]),
    (1043, &[1477, 42]),
    (729, &[215, 843]),
    (948, &[1552, 88]),
    (1340, &[1525, 569]),
    (1285, &[1251, 737, 781, 1, 1580]),
    (2090, &[324, 615]),
    (1706, &[891, 705]),
    (2311, &[709, 582]),
    (2905, &[855, 477]),
    (1353, &[858, 458]),
];
