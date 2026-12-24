"""Expose two deterministic MPRIS players on a private test session bus."""
import asyncio
from dbus_next import Variant
from dbus_next.aio import MessageBus
from dbus_next.service import ServiceInterface, dbus_property, method
from dbus_next.constants import PropertyAccess


class MediaRoot(ServiceInterface):
    def __init__(self, identity):
        super().__init__("org.mpris.MediaPlayer2")
        self.identity = identity

    @dbus_property(access=PropertyAccess.READ)
    def Identity(self) -> 's':
        return self.identity

    @dbus_property(access=PropertyAccess.READ)
    def CanRaise(self) -> 'b':
        return False

    @dbus_property(access=PropertyAccess.READ)
    def CanQuit(self) -> 'b':
        return False

    @dbus_property(access=PropertyAccess.READ)
    def HasTrackList(self) -> 'b':
        return False

    @dbus_property(access=PropertyAccess.READ)
    def SupportedUriSchemes(self) -> 'as':
        return []

    @dbus_property(access=PropertyAccess.READ)
    def SupportedMimeTypes(self) -> 'as':
        return []


class MediaPlayer(ServiceInterface):
    def __init__(self, playing, title):
        super().__init__("org.mpris.MediaPlayer2.Player")
        self.status = "Playing" if playing else "Paused"
        self.title = title
        self.position = 45_000_000

    @dbus_property(access=PropertyAccess.READ)
    def PlaybackStatus(self) -> 's':
        return self.status

    @dbus_property(access=PropertyAccess.READ)
    def Metadata(self) -> 'a{sv}':
        return {
            "mpris:trackid": Variant("o", "/org/mpris/MediaPlayer2/Track/1"),
            "mpris:length": Variant("x", 180_000_000),
            "xesam:title": Variant("s", self.title),
            "xesam:artist": Variant("as", ["Fixture Artist"]),
        }

    @dbus_property(access=PropertyAccess.READ)
    def Position(self) -> 'x':
        return self.position

    @dbus_property(access=PropertyAccess.READ)
    def Rate(self) -> 'd':
        return 1.0

    @dbus_property(access=PropertyAccess.READ)
    def MinimumRate(self) -> 'd':
        return 1.0

    @dbus_property(access=PropertyAccess.READ)
    def MaximumRate(self) -> 'd':
        return 1.0

    @dbus_property(access=PropertyAccess.READ)
    def CanControl(self) -> 'b':
        return True

    @dbus_property(access=PropertyAccess.READ)
    def CanPlay(self) -> 'b':
        return True

    @dbus_property(access=PropertyAccess.READ)
    def CanPause(self) -> 'b':
        return True

    @dbus_property(access=PropertyAccess.READ)
    def CanSeek(self) -> 'b':
        return True

    @dbus_property(access=PropertyAccess.READ)
    def CanGoNext(self) -> 'b':
        return True

    @dbus_property(access=PropertyAccess.READ)
    def CanGoPrevious(self) -> 'b':
        return True

    def change_status(self, status):
        self.status = status
        self.emit_properties_changed({"PlaybackStatus": self.status})

    @method()
    def Play(self):
        self.change_status("Playing")

    @method()
    def Pause(self):
        self.change_status("Paused")

    @method()
    def PlayPause(self):
        self.change_status("Paused" if self.status == "Playing" else "Playing")

    @method()
    def Next(self):
        pass

    @method()
    def Previous(self):
        pass

    @method()
    def SetPosition(self, track_id: 'o', position: 'x'):
        self.position = position


async def main():
    buses = []
    for key, playing, title in (
        ("paused", False, "Paused fixture"),
        ("playing", True, "Playing fixture"),
    ):
        bus = await MessageBus().connect()
        bus.export("/org/mpris/MediaPlayer2", MediaRoot("Phenix " + key))
        bus.export("/org/mpris/MediaPlayer2", MediaPlayer(playing, title))
        await bus.request_name("org.mpris.MediaPlayer2.phenix_" + key)
        buses.append(bus)
    print("ready", flush=True)
    await asyncio.Event().wait()


if __name__ == "__main__":
    asyncio.run(main())
