# Local feature audit before publishing

Compared the local workspace against upstream `v2.1.36` (`82e4d9f`) and searched commit history and release tags.

| Local item | Upstream evidence | Decision |
| --- | --- | --- |
| Building and hero selection | `633e2bd`, first containing release tag `v2.1.30`; `UPGRADE_PICK_BUILDINGS` and `crb/pickers.py` | Already released; do not reintroduce legacy `AUTO_UPGRADE_PICK_TYPES` controls. |
| Laboratory research selection | Same commit/tag; `UPGRADE_PICK_LAB` | Already released; do not reintroduce `LAB_PICK_TYPES` controls. |
| Wall level selection | Same commit/tag; `WALL_LEVELS` | Already released; do not reintroduce `WALL_PICK_LEVELS` controls. |
| Wave deployment and reserves | Same commit/tag; `WAVES_ENABLED`, `WAVES_COUNT`, `WAVES_PAUSE`, `WAVES_KEEP` | Already released; omit legacy `STAGED_*` controls and their stale tests. |
| Town Hall statistics and artwork | Same commit/tag; `crb/townhall_stats.py` | Already released; retain the packaged artwork path. |
| Artwork-based level diagnostic | No `townhall_levels.py` or `TH_LEVEL_TRIAL_ENABLED` implementation in upstream history | Publish only as a default-off, log-only experiment. |
| Explicit English default in UI preferences | Existing callers already fall back to English | Omit redundant change. |
| Local reference/image paths and unused translations | Developer overlays, not standalone features | Omit from the published patch. |

## Diagnostic boundaries

The experiment runs only at a location accepted by the official detector. It does not locate an otherwise unknown Town Hall, override its official label/position, modify learned decisions or add guessed labels to dashboard statistics. It adds CPU work only while explicitly enabled.

It reuses the 19 images already included under `source/crb/assets/townhalls`. No extra artwork, developer reference folder or downloaded asset is required. Missing/corrupt references cannot cancel the official attack path. Scores are similarity measures, not calibrated probabilities.

## Validation

Tests use the bundled artwork on synthetic scenes, reject blank/ambiguous input, confirm the disabled state avoids classifier initialization, preserve the official label/target even when the diagnostic disagrees, and preserve targeting on classifier failure. Optional saved-screen checks skip when local captures are unavailable. Live-game accuracy has not been established.

The legacy selector/wave tests in the development workspace target superseded settings and already fail there; they are not included or presented as new functionality. No VERSION, updater or release workflow changes.
