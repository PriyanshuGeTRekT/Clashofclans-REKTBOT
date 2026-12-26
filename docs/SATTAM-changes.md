# SATTAM changes

Upstream v2.1.32 remains the baseline. This branch refreshes the native desktop
presentation and includes narrowly scoped compatibility and restart fixes.

## User interface

- Charcoal and gold theme with the official application logo.
- Collapsible navigation; narrow windows use an overlay drawer.
- Responsive settings, dashboard cards and permanent bot controls.
- Settings search and Arabic/RTL presentation improvements.
- Compact resource cards; collapsible support, stars and quick-option summaries.
- Town Hall statistics show active levels, counts and distribution, with a
  show-all option. Fold preferences survive refreshes.
- Recent activity preview links to the complete log.
- Correct functional Logs and Schedule icons, plus four original fantasy-style
  navigation illustrations. These illustrations are not official game artwork.
- A read-only pet-name and artwork gallery beside the existing pet-upgrade setting.

## Fixes and compatibility

- Preserve the entire restart/updater subprocess tree during shutdown. On Windows,
  the virtual-environment launcher can spawn a separate Python interpreter;
  terminating that interpreter prevents the application from reopening.
- Keep the local and upstream Town Hall counter names synchronized without
  counting an attack twice.
- Verify laboratory, pet, equipment and Builder Base research upgrades before
  reporting success. Uncertain results stop that tab without repeated purchases.
  Verification requires a working Tesseract installation; unreadable dialogs are
  skipped conservatively.
- Migrate legacy local wave and upgrade-selection settings to upstream names.
  Empty positive allow-lists disable the corresponding upgrade category instead
  of becoming unrestricted selections.

## Scope

The upstream attack strategies, wave engine, troop recognition and Town Hall
detector are unchanged. Local experimental level-classifier code, alternative
detector crops, retired deployment code and unused selector artwork are excluded.
Automatic army training is not added.

Only runtime-used artwork and its source notices are included. Local profiles,
credentials, logs, backups, mockups, preview images and generated test outputs
are not part of the commit. Upstream-provided repository files remain intact.

## Validation

Native UI layout checks cover all eleven pages in Arabic and English, eight
window sizes from 774x500 to 3840x2160, and 100%/150% text scaling (352 cases).
64 unit tests passed across dashboard folding/statistics, upgrade verification,
legacy configuration migration, asset packaging and upstream fixes/pickers/farm
coverage. The standalone restart cleanup regression also passed.

Validation uses an inert worker and in-memory settings on Windows. It does not
constitute live attack/upgrade testing or macOS/Linux runtime validation.
The optional upstream emulator stand-in suite did not complete in this environment;
no pass is claimed for that suite.
