package com.bridger.replays;

import com.bridger.compat.boot.Hook;
import com.bridger.compat.chat.ChatReply;
import java.io.File;
import java.lang.instrument.Instrumentation;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.function.Consumer;
import java.util.jar.JarFile;

/**
 * Entry point of the BridgeTap Replays plugin.
 *
 * <p>The plugin installs a world-render hook and registers a sink on the BridgeTap agent's hook
 * hub ({@code com.bridger.compat.boot.Hook}) and so receives the agent's hooks: the head of
 * {@code Minecraft.runTick} (site 1, with the Minecraft instance), the end of
 * {@code GuiIngame.renderGameOverlay} (site 0, for the playback bar) and the result of every
 * right-click on a block (site 2, for placements). That is why the descriptor requires the
 * {@code bridgetap} plugin.
 *
 * <p>Entry contracts: the native payload calls {@link #runNative()} and {@link #transformBytes}; {@link #premain} is
 * for {@code -javaagent} runs while developing.
 */
public final class Plugin {
    private static final int SITE_GUI = 0;
    private static final int SITE_TICK = 1;
    private static final int SITE_RENDERER = 3;

    private static volatile boolean started;
    private static Mc mc;
    private static Object lastMinecraft;
    private static final Recorder recorder = new Recorder();
    private static final Islands islands = new Islands();
    private static Playback playback;
    private static long tick;
    private static String toast;
    private static long toastUntil;
    private static long lastGuiFrame;
    private static final InGameMenu menu = new InGameMenu();

    private Plugin() {}

    /** Native payload entry; transformation is registered by the injector. */
    public static void runNative() {
        start("jvmti");
    }

    public static byte[] transformBytes(String name, byte[] bytes) {
        return WorldHook.transform(name, bytes);
    }

    public static boolean hideNativeBlock(Object pos, Object access) {
        Mc game = mc;
        return game != null && islands.hides(game, pos, access);
    }

    public static boolean hideReplayHand() {
        return playback != null && playback.pov();
    }

    private static void english() {
        try {
            if (!"en".equals(com.bridger.compat.Lang.locale()) || !"en".equals(com.bridger.compat.Config.language) || com.bridger.compat.Config.chatOutput) {
                com.bridger.compat.Config.language = "en";
                com.bridger.compat.Config.chatOutput = false;
                com.bridger.compat.Lang.load("en");
                com.bridger.compat.Config.save();
            }
        } catch (Throwable unavailable) { /* agent may still be starting */ }
    }

    public static void agentmain(String args) {
        boolean resourcesPending = started && Store.selfJar == null;
        if (args != null && args.toLowerCase(java.util.Locale.ROOT).endsWith(".jar") && new File(args).isFile()) {
            Store.selfJar = new File(args);
        }
        start("payload");
        if (resourcesPending && Store.selfJar != null) {
            try {
                Store.defaultIslands();
            } catch (Exception failed) {
                Log.warn("default islands could not be unpacked", failed);
            }
        }
    }

    public static void premain(String args, Instrumentation inst) {
        agentmainFromJar(inst, "premain");
    }

    public static void agentmain(String args, Instrumentation inst) {
        agentmainFromJar(inst, "attach");
    }

    private static void agentmainFromJar(Instrumentation inst, String how) {
        try {
            File self = new File(Plugin.class.getProtectionDomain().getCodeSource().getLocation().toURI());
            if (self.isFile()) {
                Store.selfJar = self;
            }
            if (inst != null && self.isFile()) {
                inst.appendToBootstrapClassLoaderSearch(new JarFile(self));
            }
            Class<?> entry = Class.forName(Plugin.class.getName(), true, null);
            entry.getMethod("agentmain", String.class).invoke(null, self.isFile() ? self.getPath() : how);
        } catch (Throwable failed) {
            Log.warn("javaagent start failed", failed);
        }
    }

    private static synchronized void start(String how) {
        if (started) {
            return;
        }
        started = true;
        english();
        Log.info("BridgeTap Replays 1.0.6 starting via " + how + " (java " + System.getProperty("java.version") + ")");
        try {
            Hook.addSink(new Hook.FrameSink() {
                @Override
                public void onFrame(int site, Object self) {
                    Plugin.onFrame(site, self);
                }

                @Override
                public void onItemUse(boolean success, Object stack, Object blockPos, Object facing, int site) {
                    Plugin.onItemUse(success, blockPos, facing);
                }
            });
            Log.info("hook sink installed (sinks=" + Hook.sinkCount() + ")");
        } catch (Throwable missing) {
            Log.warn("BridgeTap agent hooks are not available - enable the BridgeTap plugin", missing);
            return;
        }
        try {
            Commands.install();
        } catch (Throwable failed) {
            Log.warn("command registration failed", failed);
        }
        try {
            Store.defaultIslands();
        } catch (Throwable failed) {
            Log.warn("default islands could not be unpacked", failed);
        }
    }

    // ---- hook callbacks ----------------------------------------------------------------------

    private static void onFrame(int site, Object self) {
        try {
            if (site == SITE_TICK) {
                if (self != null && self != lastMinecraft) {
                    lastMinecraft = self;
                    mc = Mc.bind(self);
                }
                if (mc != null) {
                    tick();
                }
            } else if (site == SITE_GUI && mc != null) {
                menu.tick(mc);
                lastGuiFrame = System.nanoTime();
                overlay();
            } else if (site == WorldHook.SITE_WORLD && mc != null) {
                islands.render(mc, self instanceof Number ? ((Number) self).floatValue() : 0);
                if (playback != null) playback.renderCoordinates(self instanceof Number ? ((Number) self).floatValue() : 0);
            } else if (site == SITE_RENDERER && mc != null && System.nanoTime() - lastGuiFrame > 500000000L) {
                menu.tick(mc);
                fallbackOverlay();
            }
        } catch (Throwable failed) {
            // a failure here must never take the hook sink (and the HUD with it) down
            Log.warn("tick failed", failed);
            if (playback != null) {
                try {
                    playback.stop();
                } catch (Throwable ignored) {
                    // already broken
                }
                playback = null;
                notify("§cReplay stopped after an error - see the plugin log.");
            }
        }
    }

    private static void onItemUse(boolean success, Object blockPos, Object facing) {
        if (mc == null || playback != null) {
            return;
        }
        try {
            recorder.onItemUse(mc, success, blockPos, facing, tick);
        } catch (Throwable ignored) {
            // placement evidence is optional
        }
    }

    private static void tick() {
        english();
        NativeHooks.ensure();
        menu.tick(mc);
        tick++;
        if (tick % 60 == 1) {
            heartbeat();
        }
        Object world = mc.world();
        if (playback != null && !playback.sameWorld()) {
            playback.stop();
            playback = null;
        }
        if (world == null) {
            islands.forget();
            return;
        }
        islands.tick(mc);
        if (playback != null) {
            if (playback.exitRequested()) {
                stopPlayback();
            } else {
                playback.tick();
            }
        } else {
            recorder.tick(mc, tick);
        }
        if (tick % 20 == 0) {
            pollLauncherRequests();
        }
    }

    private static void overlay() {
        if (playback != null) {
            playback.frame();
            int[] size = mc.screenSize();
            playback.renderHud(size[0], size[1]);
        } else if (recorder.recording() && recorder.manual()) {
            mc.drawText("§c● REC §7/btr rec to stop", 4, 4, 0xFFFFFF);
        }
        if (toast != null && System.currentTimeMillis() < toastUntil) {
            int[] size = mc.screenSize();
            mc.drawText(toast, (size[0] - mc.textWidth(toast)) / 2f, playback != null ? 42 : 6, 0xFFFFFF);
        }
        menu.render(mc);
    }

    /** The late EntityRenderer hook may still have the world's projection loaded. */
    private static void fallbackOverlay() {
        if (!menu.open(mc) && playback == null && !(recorder.recording() && recorder.manual())
            && (toast == null || System.currentTimeMillis() >= toastUntil)) return;
        Gl.init(mc.loader);
        java.util.List<Object[]> cache = Gl.saveCache();
        Gl.pushAttrib(Gl.GL_ALL_ATTRIB_BITS);
        int mode = Gl.getInteger(0x0BA0); // GL_MATRIX_MODE
        int[] size = mc.screenSize();
        Gl.matrixMode(Gl.GL_PROJECTION);
        Gl.pushMatrix();
        Gl.loadIdentity();
        Gl.ortho(0, size[0], size[1], 0, 1000, 3000);
        Gl.matrixMode(Gl.GL_MODELVIEW);
        Gl.pushMatrix();
        Gl.loadIdentity();
        Gl.translate(0, 0, -2000);
        try {
            Gl.disable(Gl.GL_DEPTH_TEST);
            Gl.enable(Gl.GL_TEXTURE_2D);
            Gl.color(1, 1, 1, 1);
            overlay();
        } finally {
            Gl.popMatrix();
            Gl.matrixMode(Gl.GL_PROJECTION);
            Gl.popMatrix();
            Gl.matrixMode(mode);
            Gl.popAttrib();
            Gl.restoreCache(cache);
        }
    }

    // ---- playback control --------------------------------------------------------------------

    static Mc mc() {
        if (mc == null) {
            throw new IllegalStateException("The game is not ready yet");
        }
        return mc;
    }

    static Recorder recorder() {
        return recorder;
    }

    static Islands islands() {
        return islands;
    }

    static void openMenu() { menu.request(); }

    static void play(Path file, Boolean here) throws Exception {
        Mc game = mc();
        if (game.world() == null || game.player() == null) {
            throw new IllegalStateException("Join a world first");
        }
        if (playback != null) {
            playback.stop();
            playback = null;
        }
        recorder.discard();
        playback = Playback.start(game, file, here);
        notify("§bPlaying §f" + playback.title() + "§7 - " + Playback.helpLine());
    }

    static boolean stopPlayback() {
        if (playback == null) {
            return false;
        }
        playback.stop();
        playback = null;
        return true;
    }

    static void withPlayback(ChatReply reply, Consumer<Playback> action) {
        if (playback == null) {
            reply.line("§7No replay is playing. §f/btr play");
            return;
        }
        action.accept(playback);
    }

    static String toggleManualRecording() {
        Mc game = mc();
        if (playback != null) {
            return "§cStop the replay first.";
        }
        if (recorder.recording() && recorder.manual()) {
            Path saved = recorder.stopManual(game);
            return saved == null ? "§cRecording was too short." : "§bRecording saved.";
        }
        if (recorder.recording()) {
            return "§eA bridge is being recorded automatically right now.";
        }
        recorder.startManual(game, tick);
        return "§c● Recording§7 - §f/btr rec§7 again to stop.";
    }

    /** Chat line plus a short on-screen toast; safe from any thread. */
    static void notify(String text) {
        toast = text.length() > 90 ? text.substring(0, 90) : text;
        toastUntil = System.currentTimeMillis() + 3500;
        try {
            Hook.chatPrint(text);
        } catch (Throwable ignored) {
            // chat printer not offered by this agent build
        }
    }

    // ---- keyboard (only during playback, only in game with no screen open) -----------------

    // ---- launcher requests ("Play in game" button) ------------------------------------------

    /**
     * The launcher has no channel into the game, so its "Play in game" button drops a one-line file
     * into {@code data/requests/}: {@code play <file name>}. Files older than a minute are ignored so
     * a request made while the game was closed does not fire much later.
     */
    /** Lets the launcher know a game is listening to its requests, and whether it is in a world. */
    private static void heartbeat() {
        try {
            Path file = Store.root().toPath().resolve("data").resolve("heartbeat");
            Files.createDirectories(file.getParent());
            boolean inWorld = mc != null && mc.world() != null && mc.player() != null;
            Files.write(file, (inWorld ? "world" : "menu").getBytes(StandardCharsets.UTF_8));
        } catch (Throwable ignored) {
            // the launcher just shows "game not detected"
        }
    }

    private static void pollLauncherRequests() {
        try {
            Path dir = Store.root().toPath().resolve("data").resolve("requests");
            File[] files = dir.toFile().listFiles();
            if (files == null) {
                return;
            }
            for (File file : files) {
                if (!file.isFile() || !file.getName().endsWith(".txt")) {
                    continue;
                }
                String text = new String(Files.readAllBytes(file.toPath()), StandardCharsets.UTF_8).trim();
                boolean fresh = System.currentTimeMillis() - file.lastModified() < 60000;
                Files.deleteIfExists(file.toPath());
                if (!fresh) {
                    continue;
                }
                handleRequest(text);
            }
        } catch (Throwable failed) {
            Log.warn("launcher request failed: " + failed);
        }
    }

    private static void handleRequest(String text) throws Exception {
        if (text.equals("menu")) { menu.request(); return; }
        // play <file> | play-here <file> | island <file> | island@<0-3> <file>
        if (text.startsWith("play ") || text.startsWith("play-here ")) {
            boolean here = text.startsWith("play-here ");
            Path file = Store.replays().resolve(text.substring(here ? 10 : 5).trim()).normalize();
            if (!file.getParent().equals(Store.replays().normalize()) || !Files.isRegularFile(file)) {
                Log.warn("launcher asked to play a missing replay: " + text);
                return;
            }
            play(file, here ? Boolean.TRUE : null);
        } else if (text.startsWith("island ") || text.startsWith("island@")) {
            int rotation = 0;
            String rest = text.substring(7);
            if (text.startsWith("island@")) {
                rotation = Math.floorMod(Integer.parseInt(rest.substring(0, 1)), 4);
                rest = rest.substring(1);
            }
            Path file = Store.islands().resolve(rest.trim()).normalize();
            Path root = Store.islands().normalize();
            if (!file.startsWith(root) || !Files.isRegularFile(file)) {
                Log.warn("launcher asked to place a missing island: " + text);
                return;
            }
            int[] result = islands.place(mc(), file, rotation, null);
            notify("§bIsland §f" + Store.stem(file) + "§b placed§7 (" + result[0] + " blocks) - /island clear");
        } else if (text.equals("stop")) {
            stopPlayback();
        } else if (text.equals("rec")) {
            notify(toggleManualRecording());
        } else if (text.equals("island-clear")) {
            islands.clear(mc());
        } else if (text.startsWith("camera ") && playback != null) {
            playback.setMode(Playback.Camera.valueOf(text.substring(7).trim().toUpperCase(java.util.Locale.ROOT)));
        } else if (text.startsWith("seek ") && playback != null) {
            playback.seek(Double.parseDouble(text.substring(5).trim()) * 20);
        } else if (text.startsWith("tool ") && playback != null) {
            String[] parts = text.substring(5).trim().split(" ");
            playback.useSlot(Integer.parseInt(parts[0]) - 1, parts.length > 1 && parts[1].equals("attack"));
        } else if (text.equals("pause") && playback != null) {
            playback.togglePause();
        }
    }
}
