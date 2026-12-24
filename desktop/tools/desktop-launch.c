#include <gio/gdesktopappinfo.h>
#include <json-glib/json-glib.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

typedef struct { GAppLaunchContext parent; } PhenixLaunchContext;
typedef struct { GAppLaunchContextClass parent_class; } PhenixLaunchContextClass;

G_DEFINE_TYPE(PhenixLaunchContext, phenix_launch_context, G_TYPE_APP_LAUNCH_CONTEXT)

static char *activation_token(GAppLaunchContext *context, GAppInfo *info, GList *files) {
    (void)context;
    (void)info;
    (void)files;
    const char *token = g_getenv("XDG_ACTIVATION_TOKEN");
    return token && *token ? g_strdup(token) : NULL;
}

static void phenix_launch_context_class_init(PhenixLaunchContextClass *klass) {
    // GIO transports this as the activation token in D-Bus platform data
    // for StartupNotify entries, in addition to the spawned process context.
    G_APP_LAUNCH_CONTEXT_CLASS(klass)->get_startup_notify_id = activation_token;
}

static void phenix_launch_context_init(PhenixLaunchContext *context) {
    (void)context;
}

static GAppLaunchContext *new_launch_context(void) {
    return g_object_new(phenix_launch_context_get_type(), NULL);
}

// GIO launches over the shared session bus without waiting for the message to
// leave. Exiting right after the launch would lose it, so hold the bus from
// before the launch and send what is queued. Without a bus, nothing is queued.
static int finish_launch(GDBusConnection *bus) {
    g_autoptr(GError) error = NULL;
    if (!bus || g_dbus_connection_flush_sync(bus, NULL, &error)) return 0;
    fprintf(stderr, "%s\n", error->message);
    return 1;
}

static int open_location(const char *location) {
    g_autoptr(GFile) file = g_file_new_for_commandline_arg(location);
    g_autofree char *uri = g_file_get_uri(file);
    g_autoptr(GAppLaunchContext) context = new_launch_context();
    g_autoptr(GDBusConnection) bus = g_bus_get_sync(G_BUS_TYPE_SESSION, NULL, NULL);
    g_autoptr(GError) error = NULL;
    if (g_app_info_launch_default_for_uri(uri, context, &error)) return finish_launch(bus);
    fprintf(stderr, "%s\n", error->message);
    return 1;
}

static void member(JsonBuilder *json, const char *key, const char *value) {
    if (value && *value) {
        json_builder_set_member_name(json, key);
        json_builder_add_string_value(json, value);
    }
}

static void icon_member(JsonBuilder *json, GIcon *icon) {
    if (G_IS_THEMED_ICON(icon)) {
        const char *const *names = g_themed_icon_get_names(G_THEMED_ICON(icon));
        if (names && names[0]) member(json, "icon", names[0]);
    } else if (G_IS_FILE_ICON(icon)) {
        g_autofree char *path = g_file_get_path(g_file_icon_get_file(G_FILE_ICON(icon)));
        member(json, "icon", path);
    }
}

static gint compare_app_ids(gconstpointer first, gconstpointer second) {
    return g_strcmp0(g_app_info_get_id(G_APP_INFO(first)), g_app_info_get_id(G_APP_INFO(second)));
}

static int print_applications(void) {
    g_autoptr(JsonBuilder) json = json_builder_new();
    json_builder_begin_array(json);
    GList *apps = g_list_sort(g_app_info_get_all(), compare_app_ids);
    for (GList *link = apps; link; link = link->next) {
        GAppInfo *app = G_APP_INFO(link->data);
        if (!G_IS_DESKTOP_APP_INFO(app) || !g_app_info_should_show(app))
            continue;
        GDesktopAppInfo *entry = G_DESKTOP_APP_INFO(app);
        const char *id = g_app_info_get_id(app);
        const char *name = g_app_info_get_name(app);
        if (!id || !name || !*name) continue;

        json_builder_begin_object(json);
        member(json, "id", id);
        member(json, "name", name);
        member(json, "genericName", g_desktop_app_info_get_generic_name(entry));
        member(json, "comment", g_app_info_get_description(app));
        icon_member(json, g_app_info_get_icon(app));

        json_builder_set_member_name(json, "keywords");
        json_builder_begin_array(json);
        const char *const *keywords = g_desktop_app_info_get_keywords(entry);
        for (; keywords && *keywords; ++keywords)
            json_builder_add_string_value(json, *keywords);
        json_builder_end_array(json);

        json_builder_set_member_name(json, "actions");
        json_builder_begin_array(json);
        const char *const *actions = g_desktop_app_info_list_actions(entry);
        const char *filename = g_desktop_app_info_get_filename(entry);
        g_autoptr(GKeyFile) key_file = NULL;
        if (actions && *actions && filename) {
            key_file = g_key_file_new();
            if (!g_key_file_load_from_file(key_file, filename, G_KEY_FILE_NONE, NULL))
                g_clear_pointer(&key_file, g_key_file_unref);
        }
        for (const char *const *action = actions; action && *action; ++action) {
            g_autofree char *action_name = g_desktop_app_info_get_action_name(entry, *action);
            json_builder_begin_object(json);
            member(json, "id", *action);
            member(json, "name", action_name);
            if (key_file) {
                g_autofree char *group = g_strdup_printf("Desktop Action %s", *action);
                g_autofree char *icon = g_key_file_get_string(key_file, group, "Icon", NULL);
                member(json, "icon", icon);
            }
            json_builder_end_object(json);
        }
        json_builder_end_array(json);
        json_builder_end_object(json);
    }
    g_list_free_full(apps, g_object_unref);
    json_builder_end_array(json);

    g_autoptr(JsonNode) root = json_builder_get_root(json);
    g_autofree char *line = json_to_string(root, FALSE);
    return puts(line) == EOF || fflush(stdout) == EOF ? 1 : 0;
}

static gboolean refresh_catalog(gpointer pending) {
    *(guint *)pending = 0;
    if (print_applications() != 0) exit(1);
    return G_SOURCE_REMOVE;
}

static void catalog_changed(GAppInfoMonitor *monitor, gpointer pending) {
    (void)monitor;
    guint *source = pending;
    if (*source == 0) *source = g_timeout_add(100, refresh_catalog, pending);
}

static int watch_applications(void) {
    g_autoptr(GMainLoop) loop = g_main_loop_new(NULL, FALSE);
    g_autoptr(GAppInfoMonitor) monitor = g_app_info_monitor_get();
    guint pending = 0;
    g_signal_connect(monitor, "changed", G_CALLBACK(catalog_changed), &pending);
    if (print_applications() != 0) return 1;
    g_main_loop_run(loop);
    return 0;
}

int main(int argc, char **argv) {
    if (argc == 2 && strcmp(argv[1], "--list") == 0) return print_applications();
    if (argc == 2 && strcmp(argv[1], "--watch") == 0) return watch_applications();
    if (argc == 3 && strcmp(argv[1], "--open") == 0) return open_location(argv[2]);
    if (argc < 2 || argc > 3) {
        fprintf(stderr, "usage: phenix-desktop-launch --list | --watch | --open LOCATION | DESKTOP_ID [ACTION]\n");
        return 2;
    }
    g_autofree char *id = g_str_has_suffix(argv[1], ".desktop")
        ? g_strdup(argv[1]) : g_strconcat(argv[1], ".desktop", NULL);
    g_autoptr(GDesktopAppInfo) app = g_desktop_app_info_new(id);
    if (!app) {
        fprintf(stderr, "desktop entry not found: %s\n", argv[1]);
        return 1;
    }

    g_autoptr(GAppLaunchContext) context = new_launch_context();
    g_autoptr(GDBusConnection) bus = g_bus_get_sync(G_BUS_TYPE_SESSION, NULL, NULL);
    if (argc == 3) {
        const char *const *actions = g_desktop_app_info_list_actions(app);
        if (!g_strv_contains(actions, argv[2])) {
            fprintf(stderr, "desktop action not found: %s\n", argv[2]);
            return 1;
        }
        g_desktop_app_info_launch_action(app, argv[2], context);
    } else {
        g_autoptr(GError) error = NULL;
        if (!g_app_info_launch(G_APP_INFO(app), NULL, context, &error)) {
            fprintf(stderr, "%s\n", error->message);
            return 1;
        }
    }
    return finish_launch(bus);
}
