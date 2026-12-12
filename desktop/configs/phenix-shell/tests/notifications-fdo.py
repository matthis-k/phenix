"""Check the real notification endpoint with an ordinary FreeDesktop client."""
import asyncio

from dbus_next import Variant
from dbus_next.aio import MessageBus


async def main():
    name = "org.freedesktop.Notifications"
    path = "/org/freedesktop/Notifications"
    bus = await MessageBus().connect()
    introspection = await bus.introspect(name, path)
    proxy = bus.get_proxy_object(name, path, introspection)
    notifications = proxy.get_interface(name)
    capabilities = await notifications.call_get_capabilities()
    assert {"body", "actions"} <= set(capabilities), capabilities
    assert "body-markup" not in capabilities, capabilities
    server, _vendor, _version, spec = await notifications.call_get_server_information()
    assert server and spec
    close_events = {}

    def closed(id):
        return close_events.setdefault(id, asyncio.get_running_loop().create_future())

    def on_closed(notification, reason):
        event = closed(notification)
        if not event.done():
            event.set_result(reason)

    notifications.on_notification_closed(on_closed)

    async def notify(title, timeout=0, hints=None, replaces=0):
        return await notifications.call_notify(
            "Phenix protocol fixture", replaces, "", title, "body",
            ["default", "Open"], hints or {"urgency": Variant("y", 1)}, timeout,
        )

    notification = await notify("Test")
    assert notification > 0
    assert await notify("Replacement", replaces=notification) == notification
    await notifications.call_close_notification(notification)
    assert await asyncio.wait_for(closed(notification), 5) == 3

    persistent = await notify("Do not expire")
    transient = await notify("Transient default", -1, {"transient": Variant("b", True)})
    critical = await notify("Critical default", -1, {"urgency": Variant("y", 2)})
    expiring = await notify("Explicit expiry", 200)
    assert await asyncio.wait_for(closed(expiring), 5) == 1

    restartable = await notify("Identical replacement", 2000)
    await asyncio.sleep(1.0)
    assert await notify("Identical replacement", 2000, replaces=restartable) == restartable
    await asyncio.sleep(1.2)
    assert not closed(restartable).done(), "The original deadline survived replacement"
    assert await asyncio.wait_for(closed(restartable), 5) == 1

    extended = await notify("Switch to indefinite", 1000)
    assert await notify("Switch to indefinite", 0, replaces=extended) == extended
    assert await asyncio.wait_for(closed(transient), 8) == 1
    for id in (persistent, critical, extended):
        assert not closed(id).done(), f"Notification {id} expired unexpectedly"
        await notifications.call_close_notification(id)
        assert await asyncio.wait_for(closed(id), 5) == 3

    print("FreeDesktop Notifications: capabilities, replacement, expiry, transient default, and close reasons passed")


if __name__ == "__main__":
    asyncio.run(main())
