import qs.kernel

ShellPlugin {
    surface: Window {
        required property ScreenHost host
        screen: host.screen
        topInset: host.surfaces.bar?.implicitHeight ?? 0
    }
}
