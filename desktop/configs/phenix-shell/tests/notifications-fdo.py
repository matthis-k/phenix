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
    closed = asyncio.get_running_loop().create_future()

    def on_closed(notification, reason):
        if not closed.done():
            closed.set_result((notification, reason))

    notifications.on_notification_closed(on_closed)
    args = ["Phenix protocol fixture", 0, "", "Test", "body", ["default", "Open"], {"urgency": Variant("y", 1)}, 0]
    notification = await notifications.call_notify(*args)
    assert notification > 0
    args[1] = notification
    args[3] = "Replacement"
    assert await notifications.call_notify(*args) == notification
    await notifications.call_close_notification(notification)
    assert await asyncio.wait_for(closed, 5) == (notification, 3)
    print("FreeDesktop Notifications: capabilities, notification ID, replacement, and client-close signal passed")


if __name__ == "__main__":
    asyncio.run(main())
