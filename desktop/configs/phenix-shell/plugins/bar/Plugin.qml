import qs.kernel

ShellPlugin {
    surface: Window {
        required property ScreenHost host
        screen: host.screen
        shellScreenState: host.surfaces.dashboard ?? null
    }
}
