# Changelog

The main changes in every Clash Rekt Bot release, newest first. Each version links to its full release notes.
Under *Fixed*, an entry usually names the problem that was fixed. The newest version may show up on the
[Releases page](https://github.com/PriyanshuGeTRekT/Clashofclans-REKTBOT/releases) before it is added here.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).

## [3.0.4] - 2027-01-02

There was no release 3.0.3: one of its automatic tests failed because of a mistake in the test.

### Added
- **A strip at the top of the window and of the phone page** with the ways to support the project: [Buy Me a Coffee](https://buymeacoffee.com/priyanshupa) and [other ways to help](https://clashrektbot.com/support). The bot stays free.

### Fixed
- **Loot Maxxing: "The trained army" used a saved army instead.** With Loot Maxxing switched on, the bot took the army of the other attack plans when "The trained army" was chosen. What the window shows is now what is used.
- **The bot could get stuck after choosing a saved army.** A missed tap on the X left the army window open, and the search never started. The bot now makes sure that the window is closed.
- **The game was restarted although it was in the village.** When the game was slow, for example with two emulators on one computer, it missed the tap on Battle, and the bot restarted it after 20 seconds without a base. It now checks that the battle menu opened, starts the search again from the village, and gives a slow search more time.
- **"Items Delivered" from the Supercell Store** covered the village, and the bot did not know the window. It closes it now.
- **Clan Capital: spells landed on empty ground.** The first spell card used up all the buildings, so the second was spread over the map like troops. Every spell card now has all the buildings for itself ([#83](https://github.com/PriyanshuGeTRekT/Clashofclans-REKTBOT/issues/83)).
- **Clan Capital: the bot came back although no raid attacks were left.** It did not recognise the 0 beside the sword and tried again, up to three times, ten minutes apart. It now reads the number before it chooses a district and leaves the Capital alone for hours when it is 0.

## [3.0.2] - 2027-01-02

### Fixed
- **Connecting to the website: no code came, and nothing said why** (#82). The bot now says when the website does not answer, keeps that in the window until the next try, and writes the exact reason to the log. It also tries the older kind of network address (IPv4) first: where IPv6 is switched on but leads nowhere, the time was over before the working address had its turn.
- **Windows: links that did not open**, for example "Open the website". They were started through PowerShell, and when that failed, nothing was said. Windows opens them directly now, and when no browser opens, the bot says so and writes the address to the log.

### Improved
- **Connecting to the website** shows the address of the page below the code, to copy it into any browser.
- **Text reader missing (Mac and Linux):** the check shows the command that installs it, and "Fix it" opens the guide.

## [3.0.1] - 2027-01-02

### Fixed
- **The lists of the window did nothing.** "Only attacks" and the like opened empty, so nobody could get back to "Everything", and upgrades, donations or attacks stayed faded. In every other list (army, attack script, language, colours, text size, account) a click was lost. All of them work again, and the hint about faded jobs has a button that switches everything on again (#76).
- **The search field under Jobs** grew when little was found (#76).
- **Builder Base: the hero stayed in the bar.** When the first drop is refused, in the second stage too, he is dropped again within seconds (#72).
- **Clan War: "Target popup has no Attack! button".** The button is now looked for wherever the window opens, and if it is not there, the screen is saved to the logs (#73).
- **A village without walls to upgrade** no longer spends two minutes on the list every ten minutes, only once an hour (#75).
- **The page for the phone: long lists could not be saved.** The window for choosing troops, donations or upgrades was higher than the screen, and its Save button lay below it.
- **Builder Base battles although the job was off.** With "Only Builder Base" chosen the switch of the job had no effect. Switching a job off now also ends "Only" this job; the same for donations and Clan Games (#76).
- **Taking turns between the home village and the Builder Base by minutes** never went to the Builder Base unless the storages at home were full.
- **Clan Capital: "Airship not found"** on raid weekends. While raid attacks are left, the game hangs a red sign over the airship, and the bot did not know it with that sign. It also knows the window now that covers the Capital when the clan has finished a raid; before, it thought the Capital had not opened and restarted the game.
- **An unknown window over the village** is closed after 15 seconds instead of 35, and the bot keeps a picture of it in the logs.
- **The window opens inside the screen** on small screens, for example laptops with 1366 x 768, instead of reaching over the edge.
- **Port numbers** are shown as they are typed, 1025 and not 1,025.
- Long words no longer push a page of the phone sideways (German, Traditional Chinese).

### Added
- **Report a problem** (Settings, under About, and History, under Log; also on the page for the phone): write what happened, and send the log and up to four pictures along if you like. Account names, keys and folders with your name are taken out of the log, and you can read it before. Nothing is sent before you press Send.

### Improved
- **More bots at once** is on the Accounts page now, without Advanced (#76).
- **The first start is in the language of the computer** when the bot knows it, for example Brazilian Portuguese (#80).

## [3.0.0] - 2027-01-01

The program is written new in Rust, and so is its window: no Python, no browser inside. Settings and accounts of version 2 come along.

### Added
- **A new window**, drawn by the program itself on Windows, macOS and Linux. It has five pages: Village, Jobs, Accounts, History and Settings. A drawn village shows what the bot is doing, by day or by night, and one line shows every attack with its loot and stars and what comes next. Numbers can be dragged. It shows what most people need; the **Advanced** switch shows every option. Light, dark and high contrast, text up to 150 %, 24 languages that change at once.
- **Check everything** tests the emulator, the game, the screen size and the language, and says what to do about each.
- The program keeps working from an icon near the clock when the window is closed.
- **Control it from anywhere**: connect the bot to your free account on [clashrektbot.com](https://clashrektbot.com) (Settings) to see what it does, start, pause or stop it and switch jobs from any phone or computer. Nothing is sent there until you connect it, and you can switch the control off or disconnect at any time.
- **Updates come from [clashrektbot.com](https://clashrektbot.com/download)**, and from GitHub when the website does not answer. As long as GitHub can be reached, its version and checksum decide, so nobody who breaks into the website could hand out a changed program.
- **Save power** looks at the screen less often where nothing is urgent.
- The page for the phone shows the same pages as the window.
- **Only attacks** changes between accounts when that is switched on.

### Improved
- While the bot plays, the computer does not go to sleep by itself, and macOS does not slow the bot down when its window is hidden. The screen may go dark.
- One program, no Python and no setup at the first start. The Windows installer has 38 MB instead of 61 MB.
- About 40 MB of memory with the window open and less with it closed, about 150 MB while it plays, where version 2 took about 620 MB. Open and at rest it uses no processor time at all. A screen is read about 6 times faster with less than half the processor work (one PC, 15 screenshots, against 2.1.37).
- macOS: about 65 to 145 MB of memory while it plays, where the first builds kept 450 MB and more, and about half the processor time. The window draws only what changed, pictures that are not needed go back to the system at once, and the search for pictures suits Apple Silicon better.
- With full storages the bot first does the upgrades that are switched on, and only then rests.
- Settings can be changed while the bot runs.
- Community statistics stay on by default, and the first steps say so. The switch is in Settings under About, with Advanced on. Who turned them off in version 2 stays off.
- When the emulator does not let the bot zoom out, no war or ranked attack is used up.

### Fixed
- After a battle that gives cards, the game shows a new green button, "Claim Reward". The bot did not know it, waited for four minutes and restarted the game, so it attacked once and then seemed to stop. It claims the card now and goes on with the next attack.
- macOS: an emulator that had closed was never opened again. BlueStacks is started properly now, behind the window you are using.
- A break ordered from the website or the phone stopped the bot in the middle of a battle. It finishes the battle, counts the loot and then rests.
- The loot of a base: a digit that could not be recognised was left out, so 369 943 became 36 994. Such a number is looked at again now, and snow next to the digits disturbs much less.
- After the emulator was opened, the game was started before Android was ready. The bot then looked at the emulator's own start page for a minute and a half. It waits for Android now, and opens the game again when something else is in front.
- A spell card that was chosen already counted as an unknown card, so the other copies of that spell were used late or not at all.
- A button that a game update redrew could not be learned again when it was green or red and Tesseract could not read its white letters.
- Walls: a single wall is confirmed in the large window "Upgrade Wall to Level 20?". The bot waited for a question with Okay, paid nothing and left the window open, so the next steps got stuck too ([#67](https://github.com/PriyanshuGeTRekT/Clashofclans-REKTBOT/issues/67)).
- Walls: in some villages the prices in the builder menu rise from top to bottom. The bot started with the dearest walls there. It looks which way the list goes and starts with the cheapest ([#67](https://github.com/PriyanshuGeTRekT/Clashofclans-REKTBOT/issues/67)).
- Builder Base: the ability of a troop that had lost much of its health was never used, often the one in slot 8 ([#56](https://github.com/PriyanshuGeTRekT/Clashofclans-REKTBOT/issues/56)).
- Several accounts: Tesseract without its English data stopped the bot at every start, for example on Arch Linux. It goes on without names now and says which package is missing ([#66](https://github.com/PriyanshuGeTRekT/Clashofclans-REKTBOT/issues/66)).
- Several accounts: the card "Log in to Supercell ID" was saved as an account when its text could not be read.
- Walls: the bot checks that the builder menu is open, looks again before every tap, reads the price before it confirms, and goes through the list for gold and for elixir. A menu that did not open no longer counts as "no more walls".
- A ranked battle whose window did not open was followed by taps meant for a farm attack. The bot closes it now and farms for 15 minutes.
- A war attack after a ranked battle used the army of the ranked battle.
- The loot of a base was read while the clouds were still fading. Digits were missing then, and good bases were skipped as poor ones. The bot now waits until the numbers stand still.
- A King or Queen who was fighting could be taken for a troop card. The bot tapped it at five places, about ten seconds for nothing.
- An attack script kept tapping when the battle was over already.
- A hero that no picture knows yet stayed in the bar in 50% Loot Maxxing.

## [2.1.37] - 2026-12-29

### Added
- **Buy with Raid Medals** (Village, off by default). Every 6 hours the bot visits the Trader and buys what you ticked, the three ores at first, until it is sold out for the week. You can set how many medals stay. It only presses a button that shows the medal and the price of the card, never spends gems, and stops when the medals did not go down by that price ([#28](https://github.com/PriyanshuGeTRekT/Clashofclans-REKTBOT/issues/28)). Offers, prices and the "Buy Deal?" window are recognised on real pictures of the shop; a purchase has not been made in a live game yet.
- Optional experimental Town Hall level diagnostics, off by default. It compares an already detected Town Hall against the existing bundled TH1-TH19 artwork and logs a candidate, score and separation margin. Targeting, attack filters, learning and dashboard counters are unchanged. Synthetic/reference tests are not proof of live-game accuracy.

### Security
- The web page (Smart, off by default): without a password, another website open in the same browser could press Start, Stop, Pause or Back off, and under certain conditions read the log and the emulator picture. Requests from other websites and under foreign names are refused now, and the page can't be shown inside another one.

## [2.1.36] - 2026-12-29

### Added
- **Collect the Clan Castle Treasury** (Village, off by default). Once an hour the bot looks into the Treasury and collects it when it is as full as you chose (90 % at first) and gold and elixir have room for it ([#58](https://github.com/PriyanshuGeTRekT/Clashofclans-REKTBOT/issues/58)). Read and played through on real screens; pressing Collect has not been tried in a live game yet.
- **Place new buildings first** (Village, off by default). Buildings marked "New" in the Build menu go before every upgrade, at home and on the Builder Base. The bot only presses the green tick next to a red X, and cancels when the spot is not free ([#55](https://github.com/PriyanshuGeTRekT/Clashofclans-REKTBOT/issues/55)). The rows are recognised on real screens; placing itself has not been tried in a live game yet.

### Improved
- When **Test connection** does not recognise the home village, it asks whether the game is in English and saves a picture of what the bot sees (`logs/home_not_recognised.png`).

### Fixed
- The upgrade chore tapped buildings marked "New" as if they were upgrades, which started placing them and then left again. It leaves them alone now.
- The text for "Remove obstacles" still said up to 3 per visit. It is 10 since 2.1.35.

## [2.1.35] - 2026-12-29

### Added
- The app says once, on the dashboard, that community statistics are shared, with a button to turn it off.
- Optional Home Village attack-only mode and a collapsible Builder Base dashboard with saved collapse state, session attacks, current stage, resource snapshots and the last successful cart collection ([#53](https://github.com/PriyanshuGeTRekT/Clashofclans-REKTBOT/issues/53)).
- Repeat deployed Builder Base troop abilities every 9 seconds after the configured initial delay; zero keeps the feature off. Mode-switch cards also toggle when tapped ([#53](https://github.com/PriyanshuGeTRekT/Clashofclans-REKTBOT/issues/53)).

### Improved
- Read remaining Builder Base troop counts after each deployment, retry refused drops at separated locations, and save a diagnostic when bounded retries are exhausted ([#43](https://github.com/PriyanshuGeTRekT/Clashofclans-REKTBOT/issues/43)). Detection now covers partially used blue cards and green ability ribbons; intermittent mode-card detection still needs live validation.
- Obstacles: up to 10 per visit instead of 3, and again after 5 minutes when more were seen ([#20](https://github.com/PriyanshuGeTRekT/Clashofclans-REKTBOT/issues/20)).
- Clan Capital raids: the bot finds out by itself which cards are spells and drops them on buildings. Before, that needed the position of every spell card to be entered by hand, and the others landed in the grid for troops ([#45](https://github.com/PriyanshuGeTRekT/Clashofclans-REKTBOT/issues/45)).
- With village rotation on, "Battles per visit" and "Visit every" are greyed out, because rotation replaces them ([#44](https://github.com/PriyanshuGeTRekT/Clashofclans-REKTBOT/issues/44)).
- About 60 texts that 2.1.33 and 2.1.34 showed in English only are translated into all languages.
- Verify the existing Elixir Cart interval and end-of-visit behavior in offline tests. A user-provided log confirms live cart collection; this PR does not introduce a new collection feature ([#53](https://github.com/PriyanshuGeTRekT/Clashofclans-REKTBOT/issues/53)).

### Fixed

- Event troops the bot has no picture of, such as the Cookie P.E.K.K.A with its silver card, stayed in the bar for the first 20 seconds or for the whole battle. Every unknown troop card now goes in right behind the army ([#57](https://github.com/PriyanshuGeTRekT/Clashofclans-REKTBOT/issues/57)).
- Minimum loot ([#61](https://github.com/PriyanshuGeTRekT/Clashofclans-REKTBOT/issues/61)): snow and clouds next to the loot numbers could be read as one more digit, so 381,705 became 3,817,051 and a poor base was attacked as "high loot" (thanks to mrfluffy-dev, [#52](https://github.com/PriyanshuGeTRekT/Clashofclans-REKTBOT/pull/52)). The rule that attacked every base above 2,000,000 whatever the other minimums said is gone, and a gold counter hidden by a window is no longer taken for an empty storage, which also switched the minimums off.
- Walls that never started with a full storage, because the full gold bar was read as 30 to 40 % ([#52](https://github.com/PriyanshuGeTRekT/Clashofclans-REKTBOT/pull/52), [#51](https://github.com/PriyanshuGeTRekT/Clashofclans-REKTBOT/issues/51)).
- Builder Base: troops that could not be placed when the base reaches the edge of the map. The bot now tries every side of the map, remembers where a troop went in and starts there with the next one ([#59](https://github.com/PriyanshuGeTRekT/Clashofclans-REKTBOT/issues/59), [#56](https://github.com/PriyanshuGeTRekT/Clashofclans-REKTBOT/issues/56)).
- With several accounts, collecting, donating, obstacles, the Helper Hut, Super Troops, event rewards, ranked, raids and the Builder Base visit shared one timer. The first account got them and the others were skipped. Every account has its own timers now.
- The Windows installer of 2.1.34 came without Tesseract and adb. Without Tesseract, account names, the check after an upgrade, the Clan Capital map and the free Clock Tower boost do not work. The installer can no longer be built without them.
- Keep help labels parented during startup so they do not flash as separate windows.
- Show a static startup banner until the main interface is ready.
- Request recovery when Lootmax cannot identify an army, while retaining the verified unknown-card fallback introduced in 2.1.34.
- Improve Clan Capital district and Attack-button detection, verify confirmation and battle loading, and save diagnostics on entry failure. This is for raids that never started ([#47](https://github.com/PriyanshuGeTRekT/Clashofclans-REKTBOT/issues/47)).

## [2.1.34] - 2026-12-27

### Fixed

- When a Dragon or Electro Dragon army has no usable main stack, deploy the visible army by role. Inventory logging now includes heroes and siege machines.
- Read card borders and count labels when portrait matching fails. Retry refused placements on another edge and check that heroes have deployed before using their abilities.
- Check for remaining troops and heroes sooner. Give support siege machines room on a flank and aim breach machines at the core.
- Detect the green 1x button at different sizes and confirm grey 4x on a new frame. Retry only while 1x is still visible.

## [2.1.33] - 2026-12-26

### Added
- Optional free Clock Tower boost check on arrival (#46). Requires the ready icon and a readable English Free Boost button. No second confirmation is accepted.
- Elixir Cart checks every N Builder Base battles when resource collection is enabled. Zero keeps end-of-visit collection.
- Optional Frost and Graveyard card positions for Clan Capital raids (#45). Frost looks for groups of buildings and Graveyard aims at one prominent structure. These are visual estimates, not defense levels.
- Optional [village rotation](README.md#village-rotation) with separate 15-minute timers, storage limits and account switching. Clan Capital visits do not use Home Village time ([#44](https://github.com/PriyanshuGeTRekT/Clashofclans-REKTBOT/issues/44)). Tested offline.
- SATTAM9 contributed a collapsible sidebar, dashboard sections, settings search, Arabic layout improvements and upgrade checks in [#41](https://github.com/PriyanshuGeTRekT/Clashofclans-REKTBOT/pull/41).
- A [personal use license](source/LICENSE.txt) for the maintainer's work and [third-party credits](source/THIRD_PARTY_NOTICES.txt).
- Community activity and completed-attack resource statistics, shared in the background. Sharing with clashvip.io is enabled by default and can be disabled in Appearance & Help (SATTAM9, #42).
- Website statistics and daily English Discord image reports. Offline reports are queued and repeated deliveries are deduplicated.
- Reports use an installation ID and include the app version and activity state. They do not include player names or screenshots.

### Fixed
- Search retries empty loot readings twice, then skips if Next is visible or starts recovery. A visible Next button can also corroborate a weaker battle-button match.
- Builder Base now checks for troops left on blue cards even when the swap badge is missing, and retries on fresh frames. This targets [#43](https://github.com/PriyanshuGeTRekT/Clashofclans-REKTBOT/issues/43), where some Barbarians stayed in the bar at Builder Hall 3. Tested on simulated screens only.
- On Windows, closing the app before starting the bot could cause a crash on exit.
- When an extra bot in a farm had to be stopped by force, starting it again straight away could leave it stopped. The app now waits for Windows to finish closing it before restarting it.
- Restarting the app now preserves the updater and the Python process waiting to relaunch it (SATTAM9, #41).

## [2.1.32] - 2026-12-25

### Added
- **Clan Games options** (Clan & Events → Clan Games): tick the challenges the bot may play, the fewest points one must give, most points or easiest first, what to do when none fits, how long to wait before looking again, and at how many points to stop.
- With **Only play for Clan Games**, choose what happens while no challenge can be played: close the game and rest, or keep attacking.
- **Run recovery**, below Pause and Stop, with F8 and on the web dashboard: for a bot that is stuck. It drops what it is doing and starts a new round. The game is only restarted when the village is not on the screen.
- **Use hero abilities again** (Attack → Fine tuning, on by default): equipment that can be used several times in one battle is used again as soon as it is ready.
- Ranked battles can have their own strategy, script and saved army. The bot switches back to the farming army afterwards.
- Builder Base: **Where to drop the troops** (one side or around the base) and **Use troop abilities after (seconds)**. Neither has been tried in a real Builder Base battle yet.
- Upgrade order: **Heroes first** and **Town Hall first**.

### Changed
- When nothing answers on the set port, the bot looks for the emulator on other ports, reads the ports of BlueStacks from its settings, and saves the one it finds. When more than one window could be meant, it changes nothing. It also says so when ADB is switched off in BlueStacks.
- With little gold, the bot empties every collector and then attacks for more, instead of waiting in the village.
- Hero upgrades that wait during a war include the Dragon Duke.

### Fixed
- Clan Games: a running challenge was not recognised, and the bot closed the game although there was something to play.
- Heroes stayed in the bar in some battles, because a card on grass or a grey hero looked as if it was already on the field.
- The bot waited minutes for the end of a battle when the player had already gone back to the village.
- On villages without saved armies (low Town Halls), the game was restarted again and again. The bot now attacks with the army that is trained.
- The search for a wall to upgrade could take up to 9 minutes. It stops at the end of the list now, and after about 2 minutes at the latest.
- Accounts without a league were not found when adding or switching accounts, and an account between two pages of a long list could be missed.
- A village without a Builder Base no longer looks for the boat on every visit.
- After a restart of the game, the bot gives the village more time to load before it restarts the game once more.

## [2.1.31] - 2026-12-24

### Changed
- **START** starts the extra emulators listed under Smart → Farm too, and **STOP** stops them. Until now only the **Start the farm** button did, which was easy to miss. Their windows stay open after STOP, and closing the app closes them.
- Extra bots stop properly instead of being cut off, also with **Stop the farm** and when the app closes.
- With LDPlayer, an extra bot opens its own window when it is closed, restarts it when it hangs, and sets its size and ADB once. Only MEmu could do that before.

### Fixed
- Restarting a hung LDPlayer, and its first setup, closed every LDPlayer window and opened only the first one again, so the other bots lost theirs. Only the bot's own window is closed now.
- BlueStacks, Nox and MuMu Player: when other bots play in more windows of the same emulator, the bot restarts a window only when it knows that it is its own. Otherwise it closes none and says so in the log. After the first setup of BlueStacks, every window that was open is opened again.
- The first setup of LDPlayer closes nothing when the size and ADB are right already.
- The command line tools of MEmu and LDPlayer, which start one emulator window, run without a console window of their own.
- Two bots can no longer end up on the same emulator: an entry with the main bot's port is left out, and extra bots that are still open after a crash of the app are recognised.
- Extra emulators with the same name (`LDPlayer=5557, LDPlayer=5559`) each get their own bot. Only the first one started before.

## [2.1.30] - 2026-12-24

### Added
- **Choose what is upgraded** (Village → Upgrades): tick the buildings and heroes, research, pets and hero equipment the bot may upgrade. Nothing ticked means everything, as before.
- **Which wall levels** (Village → Upgrades): only walls of the ticked levels are upgraded. The bot reads the level of the selected wall, and spends nothing when it can't read it.
- **Deploy in waves** (Attack → 50% Loot Maxxing): the troops go in as 2 to 4 waves with a pause in between. You can choose who goes first and keep up to 30 % of the troops for the end.
- **Town Halls attacked** on the Dashboard: how many bases of each Town Hall level were attacked since the start.
- The side menu can be made narrow, with the button next to the version or Ctrl+B.
- **Join our Discord** button at the top of every page. After installing or updating, the app asks once if you want to join; "Don't ask again" turns that off for good.
- The Windows installer offers to open the Discord invite on its last page.

Choosing upgrades and wall levels, waves, Town Hall counts and the narrow menu started as ideas from a user who sent in a modified copy of the bot. Thank you!

### Changed
- All of the new options are off until you use them.
- With only some upgrades chosen, the bot searches the Build menu down to its end. It used to stop after 6 swipes, so with **Only upgrade these** an upgrade far down the list could be missed.
- The menu scrolls when the window is too low for all pages.

### Fixed
- With several accounts, looking for upgrades on one account made the others wait up to 30 minutes too.
- On Windows, an extra emulator copy (Smart → multi-emulator farm) kept the pictures of the version it was made with. It gets the new ones at every start now.

## [2.1.29] - 2026-12-24

### Added
- **/builders** in the Telegram remote: which upgrades are running, how long each one still takes and about when it is done, for every account. While the remote is on, the bot looks at the Builders list every 30 minutes and right after it starts an upgrade. Thanks to the contributor of [pull request 30](https://github.com/PriyanshuGeTRekT/Clashofclans-REKTBOT/pull/30).

## [2.1.28] - 2026-12-24

### Added
- **Walls start at (% of the storage)** (Village → Upgrades): how full the gold or elixir storage must be before it goes into walls. It was always 90 %, and still is unless you change it.
- **Use the main settings** (Accounts): gives the selected account the main settings again.
- At the start, the log says which settings an account has different from the main settings.

### Changed
- Home village walls are one of the chores every time the bot looks at the village. They used to come last, after Clan Games, wars, the Clan Capital and the Builder Base.
- Walls are upgraded until the gold or elixir is used up, instead of one wall level per visit, and the whole list is searched for walls that take it.
- The log says how full the storages are and from where walls start. When walls cannot be upgraded, it says why and saves a picture in the logs folder.
- When the bot stops, the window goes back to the main settings. It used to stay on the account that was played last, so later changes counted for that account only.

### Fixed
- Obstacles were not found in December, because the game draws them with snow. Most pines were missed all year round, and tree stumps were not known at all.
- With several accounts, a change in the main settings did not reach accounts the bot already knew, and options added by an update stayed off for them, for example "Give Capital Gold to the Capital Treasury". Accounts now follow the main settings except where they have a value of their own. An option that was left off stays off until you switch it off and on again in the main settings, or press the new button.
- Builder Base walls: when the gold upgrade stopped, elixir was not tried. If too many walls were selected, the bot now upgrades them one at a time.
- The number of upgraded walls could be too high.
- Pause works during wall upgrades.
- The Forge held gold and elixir back for walls even when no wall took them.
- The Accounts page was wider than the window in some languages.

## [2.1.27] - 2026-12-23

### Added
- Town Hall 19 is recognised, in all four looks. Until now the bot had no picture of it and aimed at the middle of the base.

### Changed
- Troops and spells take turns while the army goes in, so the last troops no longer wait for the spells. Some later spells come a few seconds later than before.
- With a Town Hall near the edge of the base, spells such as Rage and Freeze go on towards the middle with the troops.

### Fixed
- The last troops could stay in the bar when a "Pick a Reward!" window opened while they were going in.
- A spell card that was selected, or the Clan Castle's copy of a spell, could be misread: a used spell was cast again, or a spell counted as gone.
- The bot swiped the troop bar again and again to look for more cards when there were none, and dropped nothing meanwhile.
- Custom Scripts tried a spell again on top of a "Pick a Reward!" window that had just opened.
- The zoom check did not work on a Town Hall 19 village.

## [2.1.26] - 2026-12-23

### Added
- **Only play for Clan Games** (Clan & Events → Clan Games, off by default): leaves out everything else and attacks only while a challenge is running.
- **Collect Capital Gold from the Forge** and **Make Capital Gold from full storages** (Clan & Events → Clan Capital, both off by default). The second one spends gold, elixir or dark elixir that your upgrades and walls do not use.

### Changed
- When the storages of every account are full, the bot rests for 30 minutes and looks again. It used to stop.
- Walls are upgraded before the bot switches accounts because the storages are full.
- Removing obstacles no longer waits for a free builder: the game does not need one any more.
- Log lines start with the time of day.

### Fixed
- Spells were still cast at the very end of a battle with the built-in E-Drag and Dragon strategies, and with every strategy on slower PCs. They are now planned before the first troop goes in and cast while the troops are being dropped.
- Reading the troop bar takes about a fifth of the time it did.
- A spell whose number could not be read was left in the bar.
- A Custom Script that does not fit your army threw its Rage on an empty field and dropped the troops after that.
- An open "Pick a Reward!" window held up spells and siege machines and took the taps meant for the hero abilities.
- Clan Games: challenges were often not recognised, so the bot started any of them, also Builder Base ones, just to throw it away. It now reads every tile and takes the home village challenge with the most points it can play; only when it knows none of them does it throw one away, a Builder Base one first.
- Clan Games: on slow PCs a challenge started only to be thrown away could stay and be played.
- "No walls left to upgrade" was remembered for all accounts instead of for that one.

## [2.1.25] - 2026-12-23

### Added
- Ten more languages: Persian, Chinese (Traditional), Dutch, Finnish, Hindi, Malay, Norwegian, Polish, Thai and Ukrainian (24 in all). Persian is shown right to left.
- Remove obstacles now works on trees, pines, bushes and trunks. Event obstacles such as Christmas trees are left alone.

### Fixed
- Custom Script attacks: spells the script does not use (Freeze, the Clan Castle's spells, extra copies) were all cast in the middle at the very end. They are now cast while the troops fight.
- The same spell in two cards (your own and the Clan Castle's) was counted and used as one.
- A reward picked during a battle moves the cards; the rest of the script then used the wrong ones.
- Spells left over in Clan War and Ranked battles were never cast.
- Clan War: "No war attacks remaining" switched war attacks off for every account until the app was restarted, and the recommended target was only looked for at the top of the enemy map. Every reason for not attacking is now in the log.
- Clan Games "Unable to start": they are now opened from the Events window.
- Clan War attacks used are remembered when the bot is restarted, so the limit per war holds.
- Clan Games troop and spell challenges were skipped as "unsupported" with a Custom Script or BArch army.
- With several accounts, the army changed for a Clan Games challenge could be put back on the wrong account.

## [2.1.24] - 2026-12-22

### Added
- Give Capital Gold to the Capital Treasury (Clan & Events → Clan Capital, off by default), for clans that have finished every Capital upgrade.

### Fixed
- "Connection lost" and "Another device is connecting" popups not recognised on emulators that show a wide dialog.
- Battles without dark elixir loot counted as 0 / 0 / 0.
- A siege machine the game refused stayed in the bar for the whole battle.
- Super Dragons and other air troops went in last when the army has no Electro Dragons.

## [2.1.23] - 2026-12-22

### Fixed
- The game was closed for 30 minutes as soon as every storage was full (since 2.1.21, with "Do not farm what is already full" on), before the account switch or a Builder Base visit could happen.
- Faster taps in the donate window.

## [2.1.22] - 2026-12-21

### Added
- Appearance & Help → Language: English, Arabic, Chinese (Simplified), French, German, Indonesian, Italian, Japanese, Korean, Portuguese (Brazil), Russian, Spanish, Turkish and Vietnamese.
- Look for requests every (minutes) (Clan & Events → Donations, default 5).
- Donation stats on the dashboard: troops and spells donated, and requests answered.

### Fixed
- Stuck after a popup restart during a Builder Base battle.
- Third MuMu Player 12 instance not found.

## [2.1.21] - 2026-12-21

### Added
- Spells by kind and at the right moment.
- Troops by kind.
- The whole battle bar, all battle long.

### Fixed
- Town Hall misread on most bases.
- Account calibration found 0 accounts without Tesseract (macOS, BlueStacks Air).
- Attacked again and again with every storage full.
- Farm: second emulators could not switch accounts.

## [2.1.20] - 2026-12-20

### Fixed
- Builder Base walls checked only every 30 minutes.
- Elixir Cart skipped while the Builder Base is being attacked.
- Quick battles stuck placing the troop.
- Account calibration said "Captured 0/3" without saying why.

## [2.1.19] - 2026-12-18

### Fixed
- Troops, spells and heroes beyond the right edge of the battle bar were never used.
- Builder Base Elixir walls were never upgraded.
- Builder Base hero left in the bar.
- Builder Base battle waiting for its timer.
- "You need to wait before using the hero ability again!" The Builder Base hero ability is now tapped every 12 seconds instead of every 5.
- Builder Base Elixir Cart.

## [2.1.18] - 2026-12-16

### Fixed
- Builder Base Elixir Cart opened and closed right away.

## [2.1.17] - 2026-12-16

### Added
- Quick battles: drop one troop, then surrender (Builder Base → Battles, off by default).

### Fixed
- Bot stopped with "cv::cvtColor !_src.empty()" errors.
- Several MEmu instances.
- Builder Base Elixir Cart closed before collecting.
- Builder Base walls only used one resource.
- The same card dropped again and again.
- Electro Dragon strategy with no Electro Dragons.

## [2.1.16] - 2026-12-12

### Added
- Upgrade Builder Base walls (Builder Base → Upgrades, off by default, with "Builder Base walls start at").
- Only upgrade these (Auto Upgrades, under "Buildings and heroes", empty by default).
- Skip upgrades cheaper than (Auto Upgrades, 0 = off).
- The upgrade price reader was rewritten.

### Fixed
- Walls stopped upgrading (home village and Builder Base).
- Account switching stopped the bot.
- Screen recording on some emulators.
- Builder Base Elixir Cart.

## [2.1.15] - 2026-12-11

### Added
- Keep this many Builder Base builders free (Builder Base → Upgrades).

### Fixed
- Builder Base Elixir Cart was never collected.
- Builder Base cards left unused.
- Troops from "Pick a Reward!" left unused.
- Stuck on the Builder Base after an upgrade.
- Clan Capital airship on the classic scenery.

## [2.1.14] - 2026-12-09

### Fixed
- Builder Base upgrades were always read as unaffordable ("no affordable Confirm").
- Builder Base battles that start zoomed in.
- Stuck after a Builder Base battle.
- Clan Capital raids on the dark scenery.

## [2.1.13] - 2026-12-07

### Changed
- Discord webhook: saving the address now sends a test message to the channel, and the log says whether Discord accepted it.

### Fixed
- The village did not zoom out (log: *"Resource assets/u2.jar not found in uiautomator2 package"*).
- Multi-account crashed without Tesseract (`TesseractNotFoundError`, then the bot stopped after 6 errors).

## [2.1.12] - 2026-12-01

### Fixed
- Troop cards the bot has no picture for stayed in the bar (a new or event troop, Clan Castle troops).
- Heroes left in the bar.
- A card next to the heroes is never taken for a spell any more (the first version of this fix tapped a hero card).

## [2.1.11] - 2026-11-22

### Added
- `max` in "What to donate".

### Fixed
- Several of one requested troop.

## [2.1.10] - 2026-11-22

### Added
- Donations give what the request asks for.

### Fixed
- 50% Loot Maxxing threw its spells away from the troops.

## [2.1.9] - 2026-11-22

### Fixed
- 50% Loot Maxxing left a troop in the bar (for example 1 of 17 Dragons, in about half the attacks).
- An attack that dropped nothing.
- Troop taps stay off buttons.

## [2.1.8] - 2026-11-21

### Fixed
- The bot stopped attacking during the "Loot Available 2x" event.
- Cards beyond the end of a scrolling battle bar (13 or more cards).

## [2.1.7] - 2026-11-21

### Fixed
- The siege machine was not deployed.

## [2.1.6] - 2026-11-21

### Fixed
- Multiple accounts: the bot could not see the Supercell ID account list (seen on MEmu, Android 9).
- Learning the accounts needs no click when the account cards are already on screen.
- Switching waits long enough.

## [2.1.5] - 2026-11-20

### Fixed
- "Welcome Back Chief!" window at login.
- Spells left unused with a big army.
- Clan Capital raids did not start, or played only spells.

## [2.1.4] - 2026-11-20

### Fixed
- MuMu Player 12 with "Keep running in the background" on.

## [2.1.3] - 2026-11-20

### Removed
- Battle speed event handling.

## [2.1.2] - 2026-11-20

### Added
- Battle speed events (4x).

### Fixed
- Battle Bake / Snack Pack reward after a battle.
- "Gold below threshold" with full storages.

## [2.1.1] - 2026-11-17

### Fixed
- Troops left in the bar.
- "Shortest real path" entry side (Smart page) could misread a base and attack from a side the base covers.

## [2.1.0] - 2026-11-17

### Added
- Smart page (all optional, off by default, no AI needed): pick bases by loot per hour, check that every attack's loot adds up, skip bases when storages are full, rest when everything is full, upgrade planner, self-repairing button pictures after game updates, update check, safe "get home" before restarting, Telegram remote, Discord messages, session replay, web dashboard / headless mode, multi-emulator farm.
- Donation-only mode: keeps the clan chat open and donates the moment a request appears.
- Another device: when you open the game on your phone, the bot waits (2 minutes by default, set it on the Schedule page) and then reconnects.

### Fixed
- Loot totals: the result screen was read before the bonus finished appearing.
- Dark elixir "5" was read as "9" when scouting bases.
- The new two-line Edit Army button in Clash of Clans 19.32.4.
- A popup restart no longer kills the game in the middle of a battle.

## [2.0.1] - 2026-11-16

### Changed
- Village check no longer depends on the Magic Items button (now Inventory): it uses Battle, Build and Shop.
- Victory screen: Return Home is found on screen (the update adds emotes next to it).
- Star Bonus: the new Snack Pack screen is opened and closed with Continue; windows left over the village are closed with their red X only.
- Town Hall 19: attacks aim at the middle of the base until a TH19 picture is added; unknown Town Halls are saved to `runtime/logs/th_unknown/`.
- 50% Loot Maxxing: plays every card in the battle bar, including Squads, the Heroic Spell and other cards it has no picture for; Squads and event troops are now counted.
- Forced game update: the bot stops after 3 restarts and tells you to update the game, instead of restarting forever.
- Test connection shows whether the home village is recognised.

## [2.0.0] - 2026-11-11

### Added
- New app: dashboard with live loot and stars, simple switches for everything, 3 colour schemes (including High Contrast), adjustable text size, full keyboard control.
- 50% Loot Maxxing: fast 1-star loot attacks (~15 s each) that use every troop, spell, hero and siege machine, with every attack varied.
- Works with any scenery: measures the village and zooms to the right level by itself.
- Installers for Windows, macOS and Linux.
- More reliable: reconnects when the emulator drops, restarts a frozen emulator, Stop is instant and safe.

[3.0.4]: https://github.com/PriyanshuGeTRekT/Clashofclans-REKTBOT/releases/tag/v3.0.4
[3.0.2]: https://github.com/PriyanshuGeTRekT/Clashofclans-REKTBOT/releases/tag/v3.0.2
[3.0.1]: https://github.com/PriyanshuGeTRekT/Clashofclans-REKTBOT/releases/tag/v3.0.1
[3.0.0]: https://github.com/PriyanshuGeTRekT/Clashofclans-REKTBOT/releases/tag/v3.0.0
[2.1.37]: https://github.com/PriyanshuGeTRekT/Clashofclans-REKTBOT/releases/tag/v2.1.37
[2.1.36]: https://github.com/PriyanshuGeTRekT/Clashofclans-REKTBOT/releases/tag/v2.1.36
[2.1.35]: https://github.com/PriyanshuGeTRekT/Clashofclans-REKTBOT/releases/tag/v2.1.35
[2.1.34]: https://github.com/PriyanshuGeTRekT/Clashofclans-REKTBOT/releases/tag/v2.1.34
[2.1.33]: https://github.com/PriyanshuGeTRekT/Clashofclans-REKTBOT/releases/tag/v2.1.33
[2.1.32]: https://github.com/PriyanshuGeTRekT/Clashofclans-REKTBOT/releases/tag/v2.1.32
[2.1.31]: https://github.com/PriyanshuGeTRekT/Clashofclans-REKTBOT/releases/tag/v2.1.31
[2.1.30]: https://github.com/PriyanshuGeTRekT/Clashofclans-REKTBOT/releases/tag/v2.1.30
[2.1.29]: https://github.com/PriyanshuGeTRekT/Clashofclans-REKTBOT/releases/tag/v2.1.29
[2.1.28]: https://github.com/PriyanshuGeTRekT/Clashofclans-REKTBOT/releases/tag/v2.1.28
[2.1.27]: https://github.com/PriyanshuGeTRekT/Clashofclans-REKTBOT/releases/tag/v2.1.27
[2.1.26]: https://github.com/PriyanshuGeTRekT/Clashofclans-REKTBOT/releases/tag/v2.1.26
[2.1.25]: https://github.com/PriyanshuGeTRekT/Clashofclans-REKTBOT/releases/tag/v2.1.25
[2.1.24]: https://github.com/PriyanshuGeTRekT/Clashofclans-REKTBOT/releases/tag/v2.1.24
[2.1.23]: https://github.com/PriyanshuGeTRekT/Clashofclans-REKTBOT/releases/tag/v2.1.23
[2.1.22]: https://github.com/PriyanshuGeTRekT/Clashofclans-REKTBOT/releases/tag/v2.1.22
[2.1.21]: https://github.com/PriyanshuGeTRekT/Clashofclans-REKTBOT/releases/tag/v2.1.21
[2.1.20]: https://github.com/PriyanshuGeTRekT/Clashofclans-REKTBOT/releases/tag/v2.1.20
[2.1.19]: https://github.com/PriyanshuGeTRekT/Clashofclans-REKTBOT/releases/tag/v2.1.19
[2.1.18]: https://github.com/PriyanshuGeTRekT/Clashofclans-REKTBOT/releases/tag/v2.1.18
[2.1.17]: https://github.com/PriyanshuGeTRekT/Clashofclans-REKTBOT/releases/tag/v2.1.17
[2.1.16]: https://github.com/PriyanshuGeTRekT/Clashofclans-REKTBOT/releases/tag/v2.1.16
[2.1.15]: https://github.com/PriyanshuGeTRekT/Clashofclans-REKTBOT/releases/tag/v2.1.15
[2.1.14]: https://github.com/PriyanshuGeTRekT/Clashofclans-REKTBOT/releases/tag/v2.1.14
[2.1.13]: https://github.com/PriyanshuGeTRekT/Clashofclans-REKTBOT/releases/tag/v2.1.13
[2.1.12]: https://github.com/PriyanshuGeTRekT/Clashofclans-REKTBOT/releases/tag/v2.1.12
[2.1.11]: https://github.com/PriyanshuGeTRekT/Clashofclans-REKTBOT/releases/tag/v2.1.11
[2.1.10]: https://github.com/PriyanshuGeTRekT/Clashofclans-REKTBOT/releases/tag/v2.1.10
[2.1.9]: https://github.com/PriyanshuGeTRekT/Clashofclans-REKTBOT/releases/tag/v2.1.9
[2.1.8]: https://github.com/PriyanshuGeTRekT/Clashofclans-REKTBOT/releases/tag/v2.1.8
[2.1.7]: https://github.com/PriyanshuGeTRekT/Clashofclans-REKTBOT/releases/tag/v2.1.7
[2.1.6]: https://github.com/PriyanshuGeTRekT/Clashofclans-REKTBOT/releases/tag/v2.1.6
[2.1.5]: https://github.com/PriyanshuGeTRekT/Clashofclans-REKTBOT/releases/tag/v2.1.5
[2.1.4]: https://github.com/PriyanshuGeTRekT/Clashofclans-REKTBOT/releases/tag/v2.1.4
[2.1.3]: https://github.com/PriyanshuGeTRekT/Clashofclans-REKTBOT/releases/tag/v2.1.3
[2.1.2]: https://github.com/PriyanshuGeTRekT/Clashofclans-REKTBOT/releases/tag/v2.1.2
[2.1.1]: https://github.com/PriyanshuGeTRekT/Clashofclans-REKTBOT/releases/tag/v2.1.1
[2.1.0]: https://github.com/PriyanshuGeTRekT/Clashofclans-REKTBOT/releases/tag/v2.1.0
[2.0.1]: https://github.com/PriyanshuGeTRekT/Clashofclans-REKTBOT/releases/tag/v2.0.1
[2.0.0]: https://github.com/PriyanshuGeTRekT/Clashofclans-REKTBOT/releases/tag/v2.0.0
