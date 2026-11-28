#pragma once
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif
// Returned strings belong to Rust; release them with canvas_free_string.
bool canvas_open(const char *path);
char *canvas_tools(void);
char *canvas_scene(const char *tool);
char *canvas_scene_update(const char *tool, bool reset);
char *canvas_hover(const char *tool, double x, double y);
bool canvas_control_hit(const char *tool, double x, double y);
char *canvas_preview(const char *tool, const char *samples, int64_t epoch, size_t start);
bool canvas_commit(const char *tool, const char *samples);
bool canvas_action(const char *tool, const char *input);
bool canvas_view(const char *input);
bool canvas_undo(void);
bool canvas_redo(void);
bool canvas_save(void);
bool canvas_export(const char *path);
size_t canvas_asset_len(uint64_t id);
bool canvas_asset_copy(uint64_t id, uint8_t *dst, size_t len);
char *canvas_menu(const char *tool);
char *canvas_context_menu(const char *tool, double x, double y, bool global);
void canvas_free_string(char *value);
#ifdef __cplusplus
}
#endif
