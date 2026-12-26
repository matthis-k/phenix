import qs.kernel

ShellPlugin {
    surface: Window {
        required property ScreenHost host
        screen: host.screen
    }
}
