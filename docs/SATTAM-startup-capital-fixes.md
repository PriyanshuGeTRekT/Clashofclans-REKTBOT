# Startup and Clan Capital entry fixes

Based on official v2.1.34.

- Prevent help labels from appearing as temporary standalone windows during startup.
- Show a static, aspect-preserving startup banner while the main interface loads, and close it when the main window is ready.
- Cancel Lootmax deployment and request recovery when no army can be identified, instead of reporting a deployed attack and waiting for a result. Preserve v2.1.34's verified unknown-card fallback.
- Improve Clan Capital district selection, enabled Attack button detection, confirmation handling and battle-load checks. Save diagnostic screenshots when entry cannot be confirmed.

Clan Capital troop deployment and spell behavior remain identical to official v2.1.34. Existing UI, community statistics, user profiles and army settings are preserved.

## Validation

Offline Windows tests cover temporary startup windows, static-banner handoff, missing armies, unknown-card fallback, recovery propagation, moved/scaled/disabled Attack buttons, district labels, and battle-entry transitions. No live attacks are triggered by these tests. The earlier entry implementation reached live raid battles during user testing; the final entry-only combination still needs live confirmation. macOS and Linux runtime behavior has not been tested.
