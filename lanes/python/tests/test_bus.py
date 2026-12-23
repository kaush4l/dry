import asyncio

from dry_lane.instance import DROPPED, MOST_BEHIND, Bus


def test_a_reader_too_far_behind_is_dropped() -> None:
    bus = Bus()
    slow: asyncio.Queue[tuple[str, str]] = asyncio.Queue()
    bus.queues.add(slow)
    for n in range(MOST_BEHIND + 5):
        bus.publish("instance", {"n": n})
    assert slow not in bus.queues
    assert slow.qsize() == MOST_BEHIND + 1
    items = [slow.get_nowait() for _ in range(slow.qsize())]
    assert items[-1] == DROPPED
