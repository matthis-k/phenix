#include <jni.h>
#include <stdbool.h>
#include <stddef.h>

extern bool canvas_open(const char *path);
extern char *canvas_tools(void);
extern char *canvas_scene(const char *id);
extern char *canvas_scene_update(const char *id,bool reset);
extern char *canvas_hover(const char *id,double x,double y);
extern bool canvas_control_hit(const char *id,double x,double y);
extern char *canvas_preview(const char *id, const char *samples,long long epoch,size_t start);
extern bool canvas_commit(const char *id, const char *samples);
extern bool canvas_undo(void);
extern bool canvas_redo(void);
extern bool canvas_save(void);
extern void canvas_free_string(char *);

static jstring to_java(JNIEnv *env, char *value) {
    if (!value) return NULL;
    jstring result = (*env)->NewStringUTF(env, value);
    canvas_free_string(value);
    return result;
}
JNIEXPORT jboolean JNICALL Java_dev_phenix_canvas_MainActivity_nativeOpen(JNIEnv *env, jclass cls, jstring path) {
    (void)cls;
    const char *p = (*env)->GetStringUTFChars(env, path, NULL);
    if (!p) return JNI_FALSE;
    bool ok = canvas_open(p);
    (*env)->ReleaseStringUTFChars(env, path, p);
    return ok ? JNI_TRUE : JNI_FALSE;
}
JNIEXPORT jstring JNICALL Java_dev_phenix_canvas_MainActivity_nativeTools(JNIEnv *env, jclass cls) { (void)cls; return to_java(env, canvas_tools()); }
JNIEXPORT jstring JNICALL Java_dev_phenix_canvas_MainActivity_nativeScene(JNIEnv *env, jclass cls, jstring id) {
    (void)cls;
    const char *i=(*env)->GetStringUTFChars(env,id,NULL);
    if (!i) return NULL;
    jstring result=to_java(env,canvas_scene(i));
    (*env)->ReleaseStringUTFChars(env,id,i);
    return result;
}
JNIEXPORT jstring JNICALL Java_dev_phenix_canvas_MainActivity_nativeSceneUpdate(JNIEnv *env,jclass cls,jstring id,jboolean reset){
    (void)cls;const char *i=(*env)->GetStringUTFChars(env,id,NULL);if(!i)return NULL;
    jstring result=to_java(env,canvas_scene_update(i,reset==JNI_TRUE));(*env)->ReleaseStringUTFChars(env,id,i);return result;
}
JNIEXPORT jstring JNICALL Java_dev_phenix_canvas_MainActivity_nativeHover(JNIEnv *env,jclass cls,jstring id,jdouble x,jdouble y){
    (void)cls;const char *i=(*env)->GetStringUTFChars(env,id,NULL);if(!i)return NULL;
    jstring result=to_java(env,canvas_hover(i,x,y));(*env)->ReleaseStringUTFChars(env,id,i);return result;
}
JNIEXPORT jboolean JNICALL Java_dev_phenix_canvas_MainActivity_nativeControlHit(JNIEnv *env,jclass cls,jstring id,jdouble x,jdouble y){
    (void)cls;const char *i=(*env)->GetStringUTFChars(env,id,NULL);if(!i)return JNI_FALSE;
    bool ok=canvas_control_hit(i,x,y);(*env)->ReleaseStringUTFChars(env,id,i);return ok?JNI_TRUE:JNI_FALSE;
}
JNIEXPORT jstring JNICALL Java_dev_phenix_canvas_MainActivity_nativePreview(JNIEnv *env, jclass cls, jstring id, jstring samples,jlong epoch,jint start) {
    (void)cls;
    const char *i = (*env)->GetStringUTFChars(env, id, NULL);
    if (!i) return NULL;
    const char *s = (*env)->GetStringUTFChars(env, samples, NULL);
    jstring result = s ? to_java(env, canvas_preview(i, s,(long long)epoch,(size_t)start)) : NULL;
    if (s) (*env)->ReleaseStringUTFChars(env, samples, s);
    (*env)->ReleaseStringUTFChars(env, id, i);
    return result;
}
JNIEXPORT jboolean JNICALL Java_dev_phenix_canvas_MainActivity_nativeCommit(JNIEnv *env, jclass cls, jstring id, jstring samples) {
    (void)cls;
    const char *i = (*env)->GetStringUTFChars(env, id, NULL);
    if (!i) return JNI_FALSE;
    const char *s = (*env)->GetStringUTFChars(env, samples, NULL);
    bool ok = s && canvas_commit(i, s);
    if (s) (*env)->ReleaseStringUTFChars(env, samples, s);
    (*env)->ReleaseStringUTFChars(env, id, i);
    return ok ? JNI_TRUE : JNI_FALSE;
}
JNIEXPORT jboolean JNICALL Java_dev_phenix_canvas_MainActivity_nativeUndo(JNIEnv *env, jclass cls) { (void)env; (void)cls; return canvas_undo(); }
JNIEXPORT jboolean JNICALL Java_dev_phenix_canvas_MainActivity_nativeRedo(JNIEnv *env, jclass cls) { (void)env; (void)cls; return canvas_redo(); }
JNIEXPORT jboolean JNICALL Java_dev_phenix_canvas_MainActivity_nativeSave(JNIEnv *env, jclass cls) { (void)env; (void)cls; return canvas_save(); }

extern bool canvas_action(const char *,const char *);
extern bool canvas_view(const char *);
extern bool canvas_export(const char *);
JNIEXPORT jboolean JNICALL Java_dev_phenix_canvas_MainActivity_nativeAction(JNIEnv *env,jclass cls,jstring id,jstring value) {
    (void)cls;
    const char *i=(*env)->GetStringUTFChars(env,id,NULL); if(!i)return JNI_FALSE;
    const char *v=(*env)->GetStringUTFChars(env,value,NULL);
    bool ok=v && canvas_action(i,v);
    if(v)(*env)->ReleaseStringUTFChars(env,value,v);
    (*env)->ReleaseStringUTFChars(env,id,i); return ok;
}
JNIEXPORT jboolean JNICALL Java_dev_phenix_canvas_MainActivity_nativeView(JNIEnv *env,jclass cls,jstring value) {
    (void)cls;
    const char *v=(*env)->GetStringUTFChars(env,value,NULL); if(!v)return JNI_FALSE;
    bool ok=canvas_view(v); (*env)->ReleaseStringUTFChars(env,value,v); return ok;
}
JNIEXPORT jboolean JNICALL Java_dev_phenix_canvas_MainActivity_nativeExport(JNIEnv *env,jclass cls,jstring value) {
    (void)cls;
    const char *v=(*env)->GetStringUTFChars(env,value,NULL); if(!v)return JNI_FALSE;
    bool ok=canvas_export(v); (*env)->ReleaseStringUTFChars(env,value,v); return ok;
}

#include <stdint.h>
#include <stddef.h>
extern size_t canvas_asset_len(uint64_t);
extern bool canvas_asset_copy(uint64_t,unsigned char*,size_t);
JNIEXPORT jbyteArray JNICALL Java_dev_phenix_canvas_MainActivity_nativeAsset(JNIEnv *env,jclass cls,jlong id){
    (void)cls;
    size_t len=canvas_asset_len((uint64_t)id);
    if(!len||len>128u*1024u*1024u)return NULL;
    jbyteArray result=(*env)->NewByteArray(env,(jsize)len);
    if(!result)return NULL;
    jbyte *data=(*env)->GetByteArrayElements(env,result,NULL);
    if(!data)return NULL;
    bool ok=canvas_asset_copy((uint64_t)id,(unsigned char*)data,len);
    (*env)->ReleaseByteArrayElements(env,result,data,ok?0:JNI_ABORT);
    return ok?result:NULL;
}

extern char *canvas_menu(const char *);
JNIEXPORT jstring JNICALL Java_dev_phenix_canvas_MainActivity_nativeMenu(JNIEnv *env,jclass cls,jstring id){
    (void)cls; const char *i=(*env)->GetStringUTFChars(env,id,NULL);if(!i)return NULL;
    jstring result=to_java(env,canvas_menu(i));(*env)->ReleaseStringUTFChars(env,id,i);return result;
}

extern char *canvas_context_menu(const char *,double,double,bool);
JNIEXPORT jstring JNICALL Java_dev_phenix_canvas_MainActivity_nativeContextMenu(JNIEnv *env,jclass cls,jstring id,jdouble x,jdouble y,jboolean global){
    (void)cls;const char *i=(*env)->GetStringUTFChars(env,id,NULL);if(!i)return NULL;
    jstring result=to_java(env,canvas_context_menu(i,x,y,global==JNI_TRUE));(*env)->ReleaseStringUTFChars(env,id,i);return result;
}
