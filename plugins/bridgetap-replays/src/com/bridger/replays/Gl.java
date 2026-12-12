package com.bridger.replays;

import java.lang.reflect.Method;
import java.lang.reflect.Field;
import java.lang.reflect.Modifier;
import java.util.ArrayList;
import java.util.List;
import java.util.IdentityHashMap;
import java.util.HashMap;
import java.util.Map;

/**
 * OpenGL through reflection.
 *
 * <p>The plugin is defined by the bootstrap class loader, which cannot see the game's LWJGL, so
 * {@code GL11} and friends are looked up through the game's own loader and called reflectively.
 * Only a few dozen calls happen per frame, and only while an island or the playback bar is drawn.
 */
final class Gl {
    static final int GL_TEXTURE_2D = 0x0DE1, GL_DEPTH_TEST = 0x0B71, GL_BLEND = 0x0BE2, GL_ALPHA_TEST = 0x0BC0,
        GL_CULL_FACE = 0x0B44, GL_LIGHTING = 0x0B50, GL_ALL_ATTRIB_BITS = 0x000FFFFF, GL_CLIENT_VERTEX_ARRAY_BIT = 0x2,
        GL_COMPILE = 0x1300, GL_SRC_ALPHA = 0x0302, GL_ONE_MINUS_SRC_ALPHA = 0x0303, GL_GREATER = 0x0204,
        GL_PROJECTION = 0x1701, GL_MODELVIEW = 0x1700, GL_TEXTURE0 = 0x84C0, GL_TEXTURE1 = 0x84C1,
        GL_ARRAY_BUFFER = 0x8892, GL_ARRAY_BUFFER_BINDING = 0x8894, GL_LINES = 0x1, GL_RESCALE_NORMAL = 0x803A;

    private static Class<?> manager;
    private static ClassLoader loader;
    private static final Map<String, Method> methods = new HashMap<>();

    private Gl() {}

    static void init(ClassLoader gameLoader) {
        if (loader != gameLoader) {
            loader = gameLoader;
            methods.clear();
            try {
                try { manager = Class.forName("net.minecraft.client.renderer.GlStateManager", true, loader); }
                catch (ClassNotFoundException obfuscated) { manager = Class.forName("bfl", true, loader); }
            } catch (ClassNotFoundException missing) { throw new IllegalStateException(missing); }
        }
    }

    private static Object managed(String mcp, String obf, Class<?>[] types, Object... args) {
        try {
            return manager.getMethod(manager.getName().equals("bfl") ? obf : mcp, types).invoke(null, args);
        } catch (ReflectiveOperationException failed) { throw new IllegalStateException(failed); }
    }

    /** Keep the Java cache paired with glPushAttrib/glPopAttrib, including model-render changes. */
    static List<Object[]> saveCache() {
        List<Object[]> saved = new ArrayList<>();
        saveFields(manager, null, saved, new IdentityHashMap<Object, Boolean>());
        return saved;
    }

    private static void saveFields(Class<?> type, Object object, List<Object[]> saved, IdentityHashMap<Object, Boolean> seen) {
        try {
            for (Field f : type.getDeclaredFields()) {
                if (Modifier.isStatic(f.getModifiers()) != (object == null)) continue;
                f.setAccessible(true);
                Object value = f.get(object);
                if (f.getType().isPrimitive() && !Modifier.isFinal(f.getModifiers())) {
                    saved.add(new Object[] {f, object, value});
                } else if (value != null && seen.put(value, true) == null) {
                    if (value instanceof Object[]) {
                        for (Object entry : (Object[]) value) {
                            if (entry != null && entry.getClass().getName().startsWith(manager.getName() + "$"))
                                saveFields(entry.getClass(), entry, saved, seen);
                        }
                    } else if (value.getClass().getName().startsWith(manager.getName() + "$")) {
                        saveFields(value.getClass(), value, saved, seen);
                    }
                }
            }
        } catch (IllegalAccessException failed) { throw new IllegalStateException(failed); }
    }

    static void restoreCache(List<Object[]> saved) {
        try {
            for (Object[] entry : saved) ((Field) entry[0]).set(entry[1], entry[2]);
        } catch (IllegalAccessException failed) { throw new IllegalStateException(failed); }
    }

    private static void capability(int cap, boolean on) {
        String mcp, obf;
        switch (cap) {
            case GL_TEXTURE_2D: mcp = "Texture2D"; obf = on ? "w" : "x"; break;
            case GL_DEPTH_TEST: mcp = "Depth"; obf = on ? "j" : "i"; break;
            case GL_BLEND: mcp = "Blend"; obf = on ? "l" : "k"; break;
            case GL_ALPHA_TEST: mcp = "Alpha"; obf = on ? "d" : "c"; break;
            case GL_CULL_FACE: mcp = "Cull"; obf = on ? "o" : "p"; break;
            case GL_LIGHTING: mcp = "Lighting"; obf = on ? "e" : "f"; break;
            case GL_RESCALE_NORMAL: mcp = "RescaleNormal"; obf = on ? "B" : "C"; break;
            default: throw new IllegalArgumentException("unmanaged GL capability " + cap);
        }
        managed((on ? "enable" : "disable") + mcp, obf, NONE);
    }

    private static Object call(String owner, String name, Class<?>[] types, Object... args) {
        String key = owner + "." + name + types.length + (types.length > 0 ? types[0].getName() : "");
        Method m = methods.get(key);
        try {
            if (m == null) {
                Class<?> type = Class.forName("org.lwjgl.opengl." + owner, true, loader);
                m = type.getMethod(name, types);
                methods.put(key, m);
            }
            return m.invoke(null, args);
        } catch (java.lang.reflect.InvocationTargetException thrown) {
            Throwable cause = thrown.getCause();
            throw cause instanceof RuntimeException ? (RuntimeException) cause : new IllegalStateException(cause);
        } catch (ReflectiveOperationException missing) {
            throw new IllegalStateException("OpenGL " + owner + "." + name + " unavailable: " + missing);
        }
    }

    private static final Class<?>[] NONE = {}, I = {int.class}, II = {int.class, int.class}, F = {float.class},
        IF = {int.class, float.class}, Z = {boolean.class}, DDD = {double.class, double.class, double.class},
        FFFF = {float.class, float.class, float.class, float.class},
        DDDDDD = {double.class, double.class, double.class, double.class, double.class, double.class};

    static void enable(int cap) { capability(cap, true); }
    static void disable(int cap) { capability(cap, false); }
    static void pushAttrib(int bits) { call("GL11", "glPushAttrib", I, bits); }
    static void popAttrib() { call("GL11", "glPopAttrib", NONE); }
    static void pushClientAttrib(int bits) { call("GL11", "glPushClientAttrib", I, bits); }
    static void popClientAttrib() { call("GL11", "glPopClientAttrib", NONE); }
    static void pushMatrix() { call("GL11", "glPushMatrix", NONE); }
    static void popMatrix() { call("GL11", "glPopMatrix", NONE); }
    static void matrixMode(int mode) { call("GL11", "glMatrixMode", I, mode); }
    static void loadIdentity() { call("GL11", "glLoadIdentity", NONE); }
    static void ortho(double l, double r, double b, double t, double n, double f) { call("GL11", "glOrtho", DDDDDD, l, r, b, t, n, f); }
    static void translate(double x, double y, double z) { call("GL11", "glTranslated", DDD, x, y, z); }
    static void scale(double x, double y, double z) { call("GL11", "glScaled", DDD, x, y, z); }
    static void rotate(float angle, float x, float y, float z) { call("GL11", "glRotatef", FFFF, angle, x, y, z); }
    static void color(float r, float g, float b, float a) { managed("color", "c", FFFF, r, g, b, a); }
    static void blendFunc(int s, int d) { managed("blendFunc", "b", II, s, d); }
    static void alphaFunc(int func, float ref) { managed("alphaFunc", "a", IF, func, ref); }
    static void depthMask(boolean on) { managed("depthMask", "a", Z, on); }
    static void lineWidth(float w) { call("GL11", "glLineWidth", F, w); }
    static void bindTexture(int id) { managed("bindTexture", "i", I, id); }
    static int getInteger(int pname) { return (Integer) call("GL11", "glGetInteger", I, pname); }
    static int genLists(int n) { return (Integer) call("GL11", "glGenLists", I, n); }
    static void newList(int list) { call("GL11", "glNewList", II, list, GL_COMPILE); }
    static void endList() { call("GL11", "glEndList", NONE); }
    static void callList(int list) { call("GL11", "glCallList", I, list); }
    static void deleteLists(int list, int n) { call("GL11", "glDeleteLists", II, list, n); }
    static void begin(int mode) { call("GL11", "glBegin", I, mode); }
    static void end() { call("GL11", "glEnd", NONE); }
    static void vertex(double x, double y, double z) { call("GL11", "glVertex3d", DDD, x, y, z); }
    static void activeTexture(int unit) { managed("setActiveTexture", "g", I, unit); }
    static void bindArrayBuffer(int id) { call("GL15", "glBindBuffer", II, GL_ARRAY_BUFFER, id); }
}
