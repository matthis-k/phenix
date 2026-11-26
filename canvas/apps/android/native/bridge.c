#include <jni.h>
#include <stdbool.h>

extern bool canvas_open(const char *path);
extern char *canvas_tools(void);
extern char *canvas_scene(const char *id);
extern char *canvas_preview(const char *id, const char *samples);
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
JNIEXPORT jstring JNICALL Java_dev_phenix_canvas_MainActivity_nativePreview(JNIEnv *env, jclass cls, jstring id, jstring samples) {
    (void)cls;
    const char *i = (*env)->GetStringUTFChars(env, id, NULL);
    if (!i) return NULL;
    const char *s = (*env)->GetStringUTFChars(env, samples, NULL);
    jstring result = s ? to_java(env, canvas_preview(i, s)) : NULL;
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
