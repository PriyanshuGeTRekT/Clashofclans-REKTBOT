# Community statistics

This directory contains the separately hosted statistics dashboard, PHP/MySQL API, download synchronization and Discord image reports. It is not part of the bot's installer or release workflow. The desktop client reports to `https://clashvip.io/bot-stats/api.php`.

## Desktop client

Community reporting is enabled by default. **Appearance → Community statistics** explains what is shared and provides a persistent off switch. English is already the app's default language; the dashboard now defaults to English too, with an Arabic toggle that remembers the visitor's preference.

The client sends an anonymous installation ID, a per-installation authentication token, bot version, running/paused/idle state and completed-battle deltas (one attack, gold, elixir and dark elixir). It does not send names, email addresses, game account details, village screenshots or account profiles. Installation IDs are not unique people. Ordinary HTTPS connection metadata is still visible to the hosting provider; temporary rate-limit keys are pseudonymized on the application server.

Network requests run in a daemon worker, with timeouts and retry backoff. Local SQLite queues preserve event IDs across retries and remove only acknowledged reports. Disabling clears pending reports and prevents subsequent requests; an already in-flight request may finish. Previously sent aggregate totals remain. There is no historical backfill of battles completed before reporting began. Invalid or discontinuous readings are skipped. Reporting failures cannot cancel an attack.

Local preferences and installation tokens are stored under the bot runtime directory in `community-stats.json` and `community-stats.sqlite3`, separately from game profiles. These files must not be distributed or committed. Farm instances use their existing independent runtime directory.

## Hostinger deployment

Requires PHP 8.2+, PDO MySQL, cURL, GD with FreeType, and a dedicated MySQL database. Keep the existing website's root files unchanged:

```
domain/
├── public_html/
│   └── bot-stats/          # the five files from public_html/bot-stats/
└── bot-stats-private/      # server code, private settings, fonts and artwork
```

1. Import `bot-stats-private/schema.sql` once into the dedicated database. It does not drop tables.
2. Run `python configure.py` locally, or copy `config.example.php` to `config.php`. Supply your own database credentials and a random rate secret, then enable the service. Keep that configuration outside `public_html` and out of Git.
3. Upload the five public runtime files and the private PHP files plus `discord-assets/`. The supplied `.htaccess` belongs only inside `bot-stats/`.
4. Visit `/bot-stats/api.php?action=health`; the configured service returns `{"status":"ok","schema":1}`. Error responses do not expose SQL or credentials.
5. Schedule `/usr/bin/php /absolute/path/bot-stats-private/cron.php` hourly at `0 * * * *`.
6. Copy `discord-config.example.php` to `discord-config.php`, set your webhook URL and enable it. Schedule `/usr/bin/php /absolute/path/bot-stats-private/discord-daily.php` at `5 * * * *`.

The Discord task checks UTC itself: only the 00:05 UTC invocation sends the previous completed day's report (03:05 Asia/Riyadh). Other hourly invocations do not send daily reports. A setup confirmation and one real current-day image preview are each sent once, with persistent delivery markers. The preview is explicitly marked in progress. PNG reports use the existing bot artwork and the bundled Inter fonts with their OFL license. If rendering fails, an English text embed is used instead. Mentions are disabled.

After setup, uploaded ZIP archives, redundant public-file copies, sample configuration files and the imported SQL file are not required at runtime. Keep `config.php`, `discord-config.php`, both scheduled tasks, `server.php`, `discord-image.php`, the asset directory, and the delivery state/lock. A preview PNG can be removed after confirmed delivery. Never remove the delivery ledger while an active webhook is configured: it prevents repeat setup/preview messages.

## Counting and reliability

- Downloads include **every published GitHub release asset**, including update archives and prereleases. Automatically generated source archives have no release-asset download counter. The job reads counters, not file contents. Per-asset maxima retain previously observed downloads if a release asset is removed later.
- Daily downloads are differences between consecutive daily cumulative snapshots. Missing history is unavailable, not zero. When migrating from installer-only counts, a new baseline prevents historical downloads from appearing as new downloads on migration day.
- Online means a running bot with a heartbeat within five minutes; idle and paused clients are excluded. Active installations are distinct within the selected period.
- Resource totals come from completed battle counters, excluding village collectors. Their accuracy depends on the bot's existing readings. Long-lived aggregates use 64-bit counters; the browser preserves exact integers using BigInt.
- Client event IDs deduplicate retries for 90 days; reports older than 30 days expire. Daily aggregates are retained. Requests are bounded and rate limited. Public reports are cached for 60 seconds.
- The client is open source, so self-reported statistics can be falsified; they are not independently verified game results.
- Discord uses a file lock, writes an attempt marker before POST, and requests confirmation with `wait=true`. Ambiguous failures are not automatically resent, since the message may already exist. Inspect the channel and private ledger before manually clearing a pending marker. This favors avoiding duplicates over guaranteed delivery.

## Validation

Portable local checks are in `tools/test_community_stats.py`, `tools/test_community_stats_ui.py`, `tools/test_community_service.php`, `tools/test_community_discord.php` and `tools/test_community_image.php` at the repository root. The PHP service checks use an isolated SQLite adapter; production uses MySQL. They do not send live telemetry or Discord messages.

On Windows, the deployed service's MySQL health endpoint, live statistics, GitHub synchronization and a genuine in-progress Discord PNG delivery were verified. A full scheduled next-day report has not yet run. macOS/Linux client operation has not been manually tested. This change leaves attack strategies, troop recognition, resource reading, version selection, the updater and release workflow unchanged.
