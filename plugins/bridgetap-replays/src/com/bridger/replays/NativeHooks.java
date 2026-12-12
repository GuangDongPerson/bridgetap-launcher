package com.bridger.replays;

import java.nio.file.Files;
import java.nio.file.Path;
import java.security.MessageDigest;

/** Supplies the renderer target omitted by the legacy native injector. */
final class NativeHooks {
    private static boolean attempted;
    private static String problem = "not initialized";
    private NativeHooks() {}

    static synchronized void ensure() {
        if (RenderHooks.maskInstalled || attempted) return;
        byte[] dll = Store.resource("native/windows-x86_64/render-hooks.dll");
        if (dll == null) { problem = "renderer helper is missing from the installed plugin"; return; }
        attempted = true;
        try {
            byte[] digest = MessageDigest.getInstance("SHA-256").digest(dll);
            StringBuilder id = new StringBuilder();
            for (int i=0; i<8; i++) id.append(String.format(java.util.Locale.ROOT,"%02x",digest[i]&255));
            Path file = Store.root().toPath().resolve("native").resolve("render-hooks-"+id+".dll");
            Files.createDirectories(file.getParent());
            if (!Files.isRegularFile(file)) Files.write(file,dll);
            System.load(file.toAbsolutePath().toString());
            int result = installNative();
            if (result < 0) {
                RenderHooks.maskInstalled = false;
                problem = "renderer retransformation failed (JVMTI " + (-result) + ")";
                Log.warn(problem);
            } else {
                problem = result == 0 ? "waiting for the block renderer to load" : null;
                Log.info("native island mask: " + result + " renderer class(es) retransformed independently of injector targets");
            }
        } catch (Throwable failed) {
            problem = "could not load renderer helper: " + failed;
            Log.warn(problem,failed);
        }
    }
    static String problem() { return problem; }
    static native int installNative();
    public static byte[] transform(String name, byte[] bytes) { return RenderHooks.transform(name,bytes); }
}
