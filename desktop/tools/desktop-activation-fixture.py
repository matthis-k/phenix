"""A generic Desktop Entry D-Bus activation target used only on a private bus."""
import asyncio
from pathlib import Path
import sys

from dbus_next.aio import MessageBus
from dbus_next.service import ServiceInterface, method


class Application(ServiceInterface):
    def __init__(self, path):
        super().__init__("org.freedesktop.Application")
        self.path = path

    def record(self, method, data):
        token = data.get("activation-token")
        self.path.write_text(method + (":" + token.value if token else ""))

    @method()
    def Activate(self, platform_data: 'a{sv}'):
        self.record("Activate", platform_data)

    @method()
    def ActivateAction(self, action: 's', _args: 'av', platform_data: 'a{sv}'):
        self.record("ActivateAction:" + action, platform_data)


async def main():
    bus = await MessageBus().connect()
    bus.export("/org/example/PhenixTest", Application(Path(sys.argv[1])))
    await bus.request_name("org.example.PhenixTest")
    print("ready", flush=True)
    await asyncio.Event().wait()


if __name__ == "__main__":
    asyncio.run(main())
