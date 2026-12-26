#pragma once
#include "canvas_app.h"

#ifdef __cplusplus
extern "C" {
#endif
// Replay plugin scenarios with the ordinary session and renderer.
char *canvas_scenario_catalog(void);
bool canvas_scenario_replay(const char *tool,size_t index,const char *temporary_path);
bool canvas_benchmark_fixture(const char *path,size_t visible,size_t remote,size_t detail,uint64_t seed,bool randomized,bool mixed_remote);
// The complete contact mesh of one serialized ink payload.
typedef struct CanvasTexturedMesh CanvasTexturedMesh;
CanvasTexturedMesh *canvas_textured_mesh(const char *payload);
const CanvasTexturedVertex *canvas_textured_vertices(const CanvasTexturedMesh *mesh,size_t *count);
void canvas_textured_free(CanvasTexturedMesh *mesh);
#ifdef __cplusplus
}
#endif
