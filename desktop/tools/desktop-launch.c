#include <gio/gdesktopappinfo.h>
#include <stdio.h>
#include <string.h>

int main(int argc, char **argv) {
    if (argc < 2 || argc > 3) {
        fprintf(stderr, "usage: phenix-desktop-launch DESKTOP_ID [ACTION]\n");
        return 2;
    }
    gchar *id = g_str_has_suffix(argv[1], ".desktop")
        ? g_strdup(argv[1]) : g_strconcat(argv[1], ".desktop", NULL);
    GDesktopAppInfo *app = g_desktop_app_info_new(id);
    g_free(id);
    if (!app) {
        fprintf(stderr, "desktop entry not found: %s\n", argv[1]);
        return 1;
    }
    GAppLaunchContext *context = g_app_launch_context_new();
    int status = 0;
    if (argc == 3) {
        const gchar * const *actions = g_desktop_app_info_list_actions(app);
        if (!g_strv_contains(actions, argv[2])) {
            fprintf(stderr, "desktop action not found: %s\n", argv[2]);
            status = 1;
        } else {
            g_desktop_app_info_launch_action(app, argv[2], context);
        }
    } else {
        GError *error = NULL;
        if (!g_app_info_launch(G_APP_INFO(app), NULL, context, &error)) {
            fprintf(stderr, "%s\n", error->message);
            g_error_free(error);
            status = 1;
        }
    }
    g_object_unref(context);
    g_object_unref(app);
    return status;
}
