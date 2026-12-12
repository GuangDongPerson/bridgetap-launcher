package com.bridger.replays;

import com.bridger.compat.Tracker;
import com.bridger.compat.boot.Hook;
import java.lang.instrument.Instrumentation;
import java.lang.reflect.*;
import java.nio.file.*;
import java.util.*;
import java.util.jar.JarFile;

/** Integration assertions for an isolated run189.py --missing-hooks client only. */
public final class LiveChecks {
    static int stage, gui;
    static long calls;
    static Path output;
    public static void agentmain(String jar, Instrumentation inst) throws Exception {
        inst.appendToBootstrapClassLoaderSearch(new JarFile(jar));
        Class.forName(LiveChecks.class.getName(), true, null).getMethod("install").invoke(null);
    }
    public static void install() {
        output = Store.root().toPath().resolve("logs/live-checks.log");
        Hook.addSink(new Hook.FrameSink() {
            public void onItemUse(boolean ok, Object s, Object p, Object f, int site) {}
            public void onFrame(int site, Object self) {
                if (site == 0) gui++;
                if (stage >= 4) return;
                try {
                    Mc mc = Plugin.mc();
                    if (mc.world() == null || mc.player() == null) return;
                    if (stage == 0 && site == 1) {
                        Plugin.stopPlayback();
                        Plugin.recorder().discard();
                        placement(mc);
                        int bx=(int)Math.floor(mc.x(mc.player())), by=(int)Math.floor(mc.y(mc.player()))-1, bz=(int)Math.floor(mc.z(mc.player()));
                        int original=mc.combined(mc.stateAt(mc.world(),bx,by,bz));
                        Plugin.islands().place(mc, Store.defaultIslands().resolve("Default.btisland"), 0, null);
                        check(mc.combined(mc.stateAt(mc.world(),bx,by,bz))==original,"native world state preserved");
                        stage = 1;
                    } else if (stage == 1 && site == WorldHook.SITE_WORLD) {
                        check(Plugin.islands().drawn(), "world island drawn");
                        check("en".equals(com.bridger.compat.Lang.locale()), "overlay is English");
                        check(RenderHooks.maskInstalled, "native mesh masking installed");
                        if ("1".equals(System.getenv("BRIDGETAP_DEV_NATIVE_TARGETS")))
                            check(NativeHooks.problem() == null,"dedicated native renderer retransform succeeded");
                        Gl.init(mc.loader);
                        List<Object[]> before = Gl.saveCache();
                        int[][] glassCells = {{0,0,0},{1,0,0}};
                        Object glass = mc.stateFor(20,0);
                        Object[] glassStates = {glass,glass};
                        Object glassAccess = mc.overlayAccess(glassCells,glassStates);
                        check(mc.renderOverlayBatch(glassAccess,glassCells,glassStates,Arrays.asList(0,1)) == 40,
                            "adjacent glass blocks omit internal faces");
                        Object pane=mc.stateFor(102,0);
                        Object paneAccess=mc.overlayAccess(glassCells,new Object[] {pane,pane});
                        Object block=Mc.call(mc.method("IBlockState","getBlock","c"),pane);
                        Object actual=Mc.call(mc.method("Block","getActualState","a",mc.cls("IBlockState"),mc.cls("IBlockAccess"),mc.cls("BlockPos")),
                            block,pane,paneAccess,mc.pos(0,0,0));
                        check(actual.toString().contains("east=true"),"glass panes connect to overlay neighbours");
                        Plugin.islands().render(mc, ((Number) self).floatValue());
                        same(before, Gl.saveCache());
                        List<Path> replays = Store.listReplays();
                        check(!replays.isEmpty(), "saved replay available");
                        Plugin.play(replays.get(0), null);
                        stage = 2;
                    } else if (stage == 2 && site == 3 && ++calls > 3) {
                        check(gui == 0, "HUD hook suppressed");
                        Method overlay = Plugin.class.getDeclaredMethod("fallbackOverlay"); overlay.setAccessible(true);
                        Method error = Class.forName("org.lwjgl.opengl.GL11", true, mc.loader).getMethod("glGetError");
                        for (int i = 0; i < 16 && ((Integer) error.invoke(null)) != 0; i++) {}
                        List<Object[]> before = Gl.saveCache();
                        overlay.invoke(null);
                        check(((Integer) error.invoke(null)) == 0, "HUD fallback has no GL error");
                        same(before, Gl.saveCache());
                        Field pf = Plugin.class.getDeclaredField("playback"); pf.setAccessible(true);
                        Playback p = (Playback) pf.get(null);
                        check(p != null, "fallback playback alive");
                        p.setMode(Playback.Camera.POV);
                        check(Plugin.hideReplayHand(), "POV hides held item");
                        Field ghost = Playback.class.getDeclaredField("ghost"); ghost.setAccessible(true);
                        check(ghost.get(p) == null, "POV removes ghost model instead of relying on invisibility");
                        p.seek(10);
                        check(ghost.get(p) == null, "seeking in POV keeps ghost absent");
                        p.setMode(Playback.Camera.FREE);
                        check(!Plugin.hideReplayHand(), "free camera restores hand policy");
                        check(ghost.get(p) != null, "free camera restores recorded player");
                        Field pause = Playback.class.getDeclaredField("paused"); pause.setAccessible(true);
                        p.seek(10);
                        boolean was = pause.getBoolean(p); p.useSlot(1, false);
                        check(pause.getBoolean(p) != was, "pause hotbar tool");
                        Field speed = Playback.class.getDeclaredField("speedIndex"); speed.setAccessible(true);
                        int old = speed.getInt(p); p.useSlot(3, false);
                        check(speed.getInt(p) != old, "speed hotbar tool");
                        Field cursor = Playback.class.getDeclaredField("cursor"); cursor.setAccessible(true);
                        p.useSlot(0, false);
                        check(cursor.getDouble(p) < 10, "backward hotbar tool");
                        p.useSlot(8, false);
                        check(p.exitRequested(), "exit hotbar tool");
                        Plugin.stopPlayback();
                        stage = 3;
                        Mc.call(mc.method("Minecraft","displayGuiScreen","a",mc.cls("GuiScreen")),mc.mc,(Object)null);
                        Mc.call(mc.method("KeyBinding","onTick","a",int.class),null,48);
                    } else if (stage == 3 && site == 3) {
                        Field mf=Plugin.class.getDeclaredField("menu"); mf.setAccessible(true);
                        InGameMenu menu=(InGameMenu)mf.get(null);
                        if(!menu.open(mc)) return;
                        Method overlay=Plugin.class.getDeclaredMethod("fallbackOverlay"); overlay.setAccessible(true); overlay.invoke(null);
                        Mc.call(mc.method("Minecraft","displayGuiScreen","a",mc.cls("GuiScreen")),mc.mc,(Object)null);
                        stage = 4;
                        Files.write(output, "PASS: English; recorder first placement; native state preserved; mesh mask; glass culling; connected panes; POV hand; B library; GL cache; replay controls\n".getBytes("UTF-8"));
                    }
                } catch (Throwable failed) {
                    stage = 4;
                    try {
                        java.io.StringWriter out = new java.io.StringWriter(); failed.printStackTrace(new java.io.PrintWriter(out));
                        Files.write(output, ("FAIL: " + out).getBytes("UTF-8"));
                    } catch (Exception ignored) {}
                }
            }
        });
    }
    static void placement(Mc mc) throws Exception {
        Object world = mc.world(), player = mc.player();
        int slot = mc.selectedSlot(player);
        Object savedStack = mc.hotbarStacks(player)[1];
        mc.hotbarStacks(player)[1] = mc.tool(24, "Test block");
        mc.selectSlot(player, 1);
        int id = mc.heldItem(player)[0];
        check(id > 0 && id < 256, "block in slot two");
        int x = (int)Math.floor(mc.x(player)), y = (int)Math.floor(mc.y(player)), z = (int)Math.floor(mc.z(player));
        int[] air = null;
        for (int dx = -2; dx <= 2 && air == null; dx++) for (int dz = -2; dz <= 2; dz++) {
            if (Math.abs(dx) + Math.abs(dz) > 1 && mc.combined(mc.stateAt(world, x+dx, y, z+dz)) == 0) { air = new int[] {x+dx,y,z+dz}; break; }
        }
        check(air != null, "air in reach");
        Method input = mc.method("KeyBinding", "setKeyBindState", "a", int.class, boolean.class);
        boolean use = mc.keyDown("use");
        try {
            mc.setState(world, air[0], air[1], air[2], mc.stateFor(1, 0));
            check(mc.fullCollision(world, air[0], air[1], air[2]), "full stone collision detected");
            mc.setState(world, air[0], air[1], air[2], mc.stateFor(44, 0));
            check(!mc.fullCollision(world, air[0], air[1], air[2]), "slab must never become a full barrier");
            mc.setState(world, air[0], air[1], air[2], mc.stateFor(0, 0));
            Tracker.reset();
            Tracker.onTick(mc.x(player), mc.y(player), mc.z(player), true);
            Recorder recorder = new Recorder();
            recorder.tick(mc, 1000);
            Tracker.onTakeOff();
            check(!Tracker.isBridging(), "takeoff does not start timer");
            mc.setState(world, air[0], air[1], air[2], mc.stateFor(id, 0));
            Mc.call(input, null, mc.keyCode("use"), true);
            recorder.tick(mc, 1001);
            check(Tracker.hasFirstPlacement() && Tracker.isBridging(), "recorder forwarded placement");
            recorder.tick(mc, 1002);
            check(recorder.recording(), "automatic recorder started");
            Method finish = Recorder.class.getDeclaredMethod("finish", Mc.class, String.class);
            finish.setAccessible(true);
            Field toast = Plugin.class.getDeclaredField("toast"); toast.setAccessible(true); toast.set(null,null);
            Path saved = (Path) finish.invoke(recorder, mc, "FAILED");
            check(saved != null, "automatic replay saved");
            check(toast.get(null) == null, "automatic bridge save stays silent");
            double duration = Double.parseDouble(ReplayFile.read(saved).metadata.getProperty("time"));
            check(duration > 0, "saved replay has nonzero duration");
        } finally {
            Mc.call(input, null, mc.keyCode("use"), use);
            mc.setState(world, air[0], air[1], air[2], mc.stateFor(0, 0));
            mc.selectSlot(player, slot);
            mc.hotbarStacks(player)[1] = savedStack;
            Tracker.reset();
        }
    }
    static void same(List<Object[]> a, List<Object[]> b) {
        check(a.size() == b.size(), "GL cache shape");
        for (int i=0; i<a.size(); i++) check(a.get(i)[2].equals(b.get(i)[2]), "GL cache restored: " + a.get(i)[0]);
    }
    static void check(boolean ok, String label) { if (!ok) throw new AssertionError(label); }
}
