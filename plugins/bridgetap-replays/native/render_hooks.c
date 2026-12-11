/* Dedicated JVMTI environment for the island renderer. The bundled injector only revisits its
 * fixed core targets, which do not include BlockRendererDispatcher. Never replace its callbacks. */
#include <jni.h>
#include <jvmti.h>
#include <string.h>

static jclass entry;
static jmethodID transform;
static jvmtiEnv *environment;

static int target(const char *name) {
    return name && (!strcmp(name, "bgd") ||
        !strcmp(name, "net/minecraft/client/renderer/BlockRendererDispatcher"));
}

static void JNICALL class_bytes(jvmtiEnv *ti, JNIEnv *jni, jclass type, jobject loader,
    const char *name, jobject domain, jint length, const unsigned char *bytes,
    jint *result_length, unsigned char **result_bytes) {
    jbyteArray input, output;
    jstring class_name;
    jsize size;
    unsigned char *copy = NULL;
    (void)type; (void)loader; (void)domain;
    if (!target(name) || !entry || !transform) return;
    input = (*jni)->NewByteArray(jni, length);
    class_name = (*jni)->NewStringUTF(jni, name);
    if (!input || !class_name) goto cleanup;
    (*jni)->SetByteArrayRegion(jni, input, 0, length, (const jbyte *)bytes);
    output = (jbyteArray)(*jni)->CallStaticObjectMethod(jni, entry, transform, class_name, input);
    if ((*jni)->ExceptionCheck(jni)) goto cleanup;
    if (!output) goto cleanup;
    size = (*jni)->GetArrayLength(jni, output);
    if (size > 0 && (*ti)->Allocate(ti, size, &copy) == JVMTI_ERROR_NONE) {
        (*jni)->GetByteArrayRegion(jni, output, 0, size, (jbyte *)copy);
        if (!(*jni)->ExceptionCheck(jni)) { *result_length = size; *result_bytes = copy; copy = NULL; }
    }
    (*jni)->DeleteLocalRef(jni, output);
cleanup:
    if (copy) (*ti)->Deallocate(ti, copy);
    if ((*jni)->ExceptionCheck(jni)) { (*jni)->ExceptionDescribe(jni); (*jni)->ExceptionClear(jni); }
    if (input) (*jni)->DeleteLocalRef(jni, input);
    if (class_name) (*jni)->DeleteLocalRef(jni, class_name);
}

JNIEXPORT jint JNICALL Java_com_bridger_replays_NativeHooks_installNative(JNIEnv *jni, jclass owner) {
    JavaVM *vm = NULL;
    jvmtiCapabilities caps;
    jvmtiEventCallbacks callbacks;
    jclass *classes = NULL;
    jint count = 0, i, installed = 0;
    jvmtiError error;
    if (environment) return 0;
    if ((*jni)->GetJavaVM(jni, &vm) != JNI_OK ||
        (*vm)->GetEnv(vm, (void **)&environment, JVMTI_VERSION_1_2) != JNI_OK) return -1001;
    memset(&caps, 0, sizeof(caps)); caps.can_retransform_classes = 1;
    error = (*environment)->AddCapabilities(environment, &caps);
    if (error != JVMTI_ERROR_NONE) goto failed;
    entry = (jclass)(*jni)->NewGlobalRef(jni, owner);
    transform = (*jni)->GetStaticMethodID(jni, owner, "transform", "(Ljava/lang/String;[B)[B");
    if (!entry || !transform) { error = JVMTI_ERROR_INTERNAL; goto failed; }
    memset(&callbacks, 0, sizeof(callbacks)); callbacks.ClassFileLoadHook = class_bytes;
    error = (*environment)->SetEventCallbacks(environment, &callbacks, sizeof(callbacks));
    if (error != JVMTI_ERROR_NONE) goto failed;
    error = (*environment)->SetEventNotificationMode(environment, JVMTI_ENABLE, JVMTI_EVENT_CLASS_FILE_LOAD_HOOK, NULL);
    if (error != JVMTI_ERROR_NONE) goto failed;
    error = (*environment)->GetLoadedClasses(environment, &count, &classes);
    if (error != JVMTI_ERROR_NONE) goto failed;
    for (i = 0; i < count; i++) {
        char *signature = NULL;
        if ((*environment)->GetClassSignature(environment, classes[i], &signature, NULL) == JVMTI_ERROR_NONE && signature) {
            if (!strcmp(signature, "Lbgd;") || !strcmp(signature, "Lnet/minecraft/client/renderer/BlockRendererDispatcher;")) {
                error = (*environment)->RetransformClasses(environment, 1, &classes[i]);
                (*environment)->Deallocate(environment, (unsigned char *)signature);
                if (error != JVMTI_ERROR_NONE) goto failed;
                installed++;
            } else (*environment)->Deallocate(environment, (unsigned char *)signature);
        }
        (*jni)->DeleteLocalRef(jni, classes[i]);
    }
    if (classes) (*environment)->Deallocate(environment, (unsigned char *)classes);
    return installed;
failed:
    if (classes) (*environment)->Deallocate(environment, (unsigned char *)classes);
    if (entry) (*jni)->DeleteGlobalRef(jni, entry);
    entry = NULL; transform = NULL;
    (*environment)->DisposeEnvironment(environment); environment = NULL;
    return -(jint)error;
}
