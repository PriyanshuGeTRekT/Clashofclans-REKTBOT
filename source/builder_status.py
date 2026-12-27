"""Session-only Builder Base telemetry. Readers receive immutable snapshots."""
import time


def initial():
    return dict(attacks=0, status='Not visited', gold=None, elixir=None,
                resources_at=None, cart_at=None)


def update(stats, **changes):
    if stats is None:
        return
    snapshot = dict(getattr(stats, 'builder_base', None) or initial())
    snapshot.update(changes)
    stats.builder_base = snapshot


def completed(stats):
    if stats is None:
        return
    snapshot = getattr(stats, 'builder_base', None) or initial()
    update(stats, attacks=snapshot['attacks'] + 1, status='Battle finished')


def sample(vision, stats):
    """Only called on the Builder Base village, never during a battle."""
    if stats is None:
        return
    reader = getattr(vision, 'read_loot', None)
    if not callable(reader):
        return
    try:
        amounts = reader()
    except (ValueError, TypeError, AttributeError):
        amounts = None
    if not isinstance(amounts, (tuple, list)) or len(amounts) != 2:
        update(stats, gold=None, elixir=None, resources_at=None)
        return
    def amount(value):
        # The existing OCR returns zero for an unreadable counter. Do not show
        # a failed read as an empty storage or an increase in farmed loot.
        return value if isinstance(value, int) and not isinstance(value, bool) and 0 < value <= 100_000_000 else None
    gold, elixir = map(amount, amounts)
    update(stats, gold=gold, elixir=elixir,
           resources_at=time.time() if gold is not None or elixir is not None else None)
