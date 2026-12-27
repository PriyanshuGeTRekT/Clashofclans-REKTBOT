# Issue 53: Home Village attack-only mode and Builder Base dashboard

## Controls

- Attack > Strategy > Home Village attacks only (off by default). Runtime-only overrides skip collection, upgrades, donations, Clan Games, war, Capital and Builder Base visits. Saved side-task settings are preserved. Scheduler, pause/stop, recovery, army selection and attack filters remain active. Other exclusive modes are superseded while this option is enabled.
- Dashboard > Builder Base shows completed BB battles this session, current stage/status, the last village gold/elixir readings and the last successful cart check. These are not Home Village loot gains. Unknown readings are shown as unknown. No screenshot or ADB work runs on the UI thread.
- Builder Base > Battles > Elixir Cart every N battles remains the existing option. It requires Collect resources. The interval counts completed battles within a visit/BB-only batch, resets each visit, and is followed by end-of-visit collection. Zero means end-of-visit collection only. Configure Battles per visit at least as large as the desired interval.

## Validation

Offline tests cover exclusive-mode precedence, saved-settings isolation, low-gold collection bypass, scheduler stops, resource snapshots, BB-only and normal visit counters, cart intervals and UI rendering. The real window is constructed with network/worker startup disabled and a temporary configuration directory. Existing troop-count/retry tests and the regression suite are also run.

The user's provided log confirms the existing cart was collected between battles. The new mode/dashboard have not been exercised in a live battle. Arabic strings introduced by these features are translated. The publishing-branch translation inventory reports 21 pre-existing missing strings, 144 unused entries and no broken placeholders; all newly introduced strings are translated.

No VERSION or release workflow changes; nothing published.
