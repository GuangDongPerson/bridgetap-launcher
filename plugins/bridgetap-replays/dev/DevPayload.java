package dev.bridgetap;

import java.io.File;
import java.io.InputStream;
import java.lang.instrument.ClassFileTransformer;
import java.lang.instrument.Instrumentation;
import java.lang.reflect.Method;
import java.security.ProtectionDomain;
import java.util.ArrayList;
import java.util.List;
import java.util.jar.JarFile;
import java.util.zip.ZipEntry;

/**
 * Development stand-in for the launcher's native payload (inject.exe + payload.dll), for testing
 * plugins against a vanilla 1.8.9 client that allows the attach API.
 *
 * <p>It does what the payload does, in the same order: append every plugin jar to the bootstrap
 * class path, then for each plugin resolve its {@code entry} and call {@code runNative()} (BridgeTap
 * contract, with {@code transformBytes} wired into a retransforming ClassFileTransformer) or
 * {@code agentmain(String)} (generic contract). Agent args: plugin jars separated by {@code ;}.
 */
public final class DevPayload {
    private static boolean target(String name) {
        if (!"1".equals(System.getenv("BRIDGETAP_DEV_NATIVE_TARGETS"))) return true;
        return java.util.Arrays.asList("ave","avo","bda","bfw","bfk","bew","pr","org/lwjgl/opengl/Display",
            "net/minecraft/client/Minecraft","net/minecraft/client/gui/GuiIngame",
            "net/minecraft/client/multiplayer/PlayerControllerMP","net/minecraft/client/entity/EntityPlayerSP",
            "net/minecraft/entity/EntityLivingBase","net/minecraft/client/shader/Framebuffer",
            "net/minecraft/client/renderer/EntityRenderer").contains(name);
    }
    public static void agentmain(String args, Instrumentation inst) throws Exception {
        List<Method> transforms = new ArrayList<>();
        for (String path : args.split(";")) {
            // Plugins only. The hud jar has no descriptor: the agent loads it itself from
            // %LOCALAPPDATA%\Xelun\inject with a loader that sees the game's LWJGL; on the bootstrap
            // path its classes would be defined there and could not see GL11.
            if (entry(path) != null) {
                inst.appendToBootstrapClassLoaderSearch(new JarFile(path));
            }
        }
        for (String path : args.split(";")) {
            String entry = entry(path);
            if (entry == null) {
                continue;
            }
            Class<?> type = Class.forName(entry, true, null);
            Method runNative = find(type, "runNative");
            Method transform = null;
            try {
                transform = type.getMethod("transformBytes", String.class, byte[].class);
            } catch (NoSuchMethodException none) {
                // generic contract
            }
            if (runNative != null) {
                try {
                    Class<?> boot = Class.forName("com.bridger.compat.agent.Bootstrap", true, null);
                    boot.getMethod("setLoadedClasses", Class[].class).invoke(null, (Object) inst.getAllLoadedClasses());
                } catch (Throwable ignored) {
                    // not the bridgetap core
                }
                runNative.invoke(null);
                try {
                    // Give generic plugins their source jar for bundled resources, as deployment does.
                    type.getMethod("agentmain", String.class).invoke(null, path);
                } catch (NoSuchMethodException nativeOnly) {
                    // Core plugins only expose runNative.
                }
                if (transform != null) {
                    transforms.add(transform);
                }
                System.out.println("[dev-payload] runNative " + entry);
            } else {
                type.getMethod("agentmain", String.class).invoke(null, path);
                System.out.println("[dev-payload] agentmain " + entry);
            }
        }
        final List<Method> chain = transforms;
        inst.addTransformer(new ClassFileTransformer() {
            @Override
            public byte[] transform(ClassLoader loader, String name, Class<?> redefined, ProtectionDomain domain, byte[] bytes) {
                if (!target(name)) return null;
                if ("1".equals(System.getenv("BRIDGETAP_DEV_MISSING_HOOKS"))
                    && ("avo".equals(name) || "bda".equals(name))) {
                    return null;
                }
                byte[] current = bytes;
                for (Method m : chain) {
                    try {
                        byte[] out = (byte[]) m.invoke(null, name, current);
                        if (out != null) {
                            current = out;
                        }
                    } catch (Throwable failed) {
                        System.out.println("[dev-payload] transform " + name + " failed: " + failed);
                    }
                }
                return current == bytes ? null : current;
            }
        }, true);
        List<Class<?>> targets = new ArrayList<>();
        for (Class<?> c : inst.getAllLoadedClasses()) {
            if (c.getClassLoader() != null && inst.isModifiableClass(c) && !c.getName().contains(".") && target(c.getName())) {
                targets.add(c);
            }
            if ("org.lwjgl.opengl.Display".equals(c.getName())) {
                targets.add(c);
            }
        }
        int done = 0;
        for (Class<?> c : targets) {
            try {
                inst.retransformClasses(c);
                done++;
            } catch (Throwable failed) {
                // unmodifiable or verify error; the payload skips those too
            }
        }
        System.out.println("[dev-payload] retransformed " + done + " classes");
    }

    private static Method find(Class<?> type, String name) {
        try {
            return type.getMethod(name);
        } catch (NoSuchMethodException none) {
            return null;
        }
    }

    private static String entry(String jar) throws Exception {
        try (JarFile file = new JarFile(new File(jar))) {
            ZipEntry json = file.getEntry("plugin.json");
            if (json == null) {
                return null;
            }
            try (InputStream in = file.getInputStream(json)) {
                java.io.ByteArrayOutputStream bytes = new java.io.ByteArrayOutputStream();
                byte[] buffer = new byte[4096];
                int n;
                while ((n = in.read(buffer)) > 0) {
                    bytes.write(buffer, 0, n);
                }
                String text = new String(bytes.toByteArray(), "UTF-8");
                java.util.regex.Matcher m = java.util.regex.Pattern.compile("\"entry\"\\s*:\\s*\"([^\"]+)\"").matcher(text);
                return m.find() ? m.group(1) : "com.bridger.compat.agent.Bootstrap";
            }
        }
    }
}
