package com.bridger.replays;

import java.lang.reflect.Method;
import java.nio.file.Path;
import java.util.ArrayDeque;
import java.util.ArrayList;
import java.util.HashMap;
import java.util.HashSet;
import java.util.List;
import java.util.Map;
import java.util.Properties;
import java.util.Set;
import java.util.UUID;

/**
 * Records bridge attempts while the player plays.
 *
 * <p>Run boundaries come from the BridgeTap agent's own tracker ({@code com.bridger.compat.Tracker}),
 * so a replay starts and ends exactly where the HUD says the bridge did: BRIDGING starts a recording,
 * SUCCESS/FAILED finishes and saves it, IDLE (a reset) discards it. The last second before the start
 * is kept from a rolling buffer so the run-up is in the replay. Without the tracker, {@code /btr rec}
 * starts and stops a recording by hand.
 *
 * <p>Like the mod, the recorder stores the terrain around the player (scanned once per block moved)
 * as tick-0 background blocks and every block the player places as a tagged placement, so a replay
 * can rebuild its bridge anywhere.
 */
final class Recorder {
    private static final int PRE_TICKS = 20;

    private static final class Pending {
        final int x, y, z;
        final long tick;

        Pending(int x, int y, int z, long tick) {
            this.x = x; this.y = y; this.z = z; this.tick = tick;
        }
    }

    private final ArrayDeque<ReplayFile.Frame> preFrames = new ArrayDeque<>();
    private final ArrayDeque<Long> preTicks = new ArrayDeque<>();
    private final List<Pending> candidates = new ArrayList<>();
    private final List<Pending> prePlacements = new ArrayList<>();

    private boolean recording;
    private boolean manual;
    private long firstTick;
    private final List<ReplayFile.Frame> frames = new ArrayList<>();
    private final List<ReplayFile.Block> blocks = new ArrayList<>();
    private final Map<Long, Integer> states = new HashMap<>();
    private final Set<Long> scanned = new HashSet<>();
    private boolean truncated;
    private int lastX = Integer.MIN_VALUE, lastY, lastZ;
    private ReplayFile.Identity identity = ReplayFile.Identity.unknown();
    private String server = "";
    private String lastStatus = "IDLE";
    private boolean trackerWarned;
    private boolean enabled = true;
    private Object world;
    /** Last seen state of the blocks right around the player, for placement detection without a hook. */
    private final Map<Long, Integer> near = new HashMap<>();
    private int seenEdits = BlockEdits.generation;
    private boolean blockHookSeen;

    boolean recording() {
        return recording;
    }

    boolean manual() {
        return manual;
    }

    boolean enabled() {
        return enabled;
    }

    void setEnabled(boolean on) {
        enabled = on;
        if (!on && recording && !manual) {
            discard();
        }
    }

    /** One client tick (head of runTick), while no replay is playing. */
    void tick(Mc mc, long tick) {
        requirePlacementStart();
        Object player = mc.player();
        Object world = mc.world();
        if (seenEdits != BlockEdits.generation) {
            // The plugin itself changed blocks (island, replay restore): restart the placement
            // baseline, and drop an automatic run that would now contain them.
            seenEdits = BlockEdits.generation;
            near.clear();
            prePlacements.clear();
            if (recording && !manual) {
                discard();
            }
        }
        if (player == null || world == null) {
            if (recording) {
                discard();
            }
            preFrames.clear();
            preTicks.clear();
            return;
        }
        if (world != this.world) {
            this.world = world;
            if (recording) {
                discard();
            }
            preFrames.clear();
            preTicks.clear();
            prePlacements.clear();
            near.clear();
        }
        ReplayFile.Frame frame = sample(mc, player);

        String status = trackerStatus();
        if (status != null && !manual && enabled) {
            if (!recording && "BRIDGING".equals(status) && !"BRIDGING".equals(lastStatus)) {
                start(mc, player, world, tick);
            } else if (recording && !"BRIDGING".equals(status)) {
                if ("SUCCESS".equals(status) || "FAILED".equals(status)) {
                    append(mc, world, frame, tick);
                    finish(mc, status);
                    lastStatus = status;
                    return;
                } else {
                    discard();
                }
            }
            lastStatus = status;
        }

        if (recording) {
            append(mc, world, frame, tick);
        } else {
            preFrames.addLast(frame);
            preTicks.addLast(tick);
            while (preFrames.size() > PRE_TICKS) {
                preFrames.removeFirst();
                preTicks.removeFirst();
            }
            resolveCandidates(mc, world, tick, false);
            watchNear(mc, world, frame, tick, false);
            while (!prePlacements.isEmpty() && prePlacements.get(0).tick < tick - PRE_TICKS) {
                prePlacements.remove(0);
            }
        }
    }

    /** Hook: the player's right-click on a block returned. */
    void onItemUse(Mc mc, boolean success, Object blockPos, Object facing, long tick) {
        blockHookSeen = true;
        if (!success || blockPos == null) {
            return;
        }
        try {
            int[] c = mc.coords(blockPos);
            if (facing instanceof Enum) {
                int[][] offsets = {{0, -1, 0}, {0, 1, 0}, {0, 0, -1}, {0, 0, 1}, {-1, 0, 0}, {1, 0, 0}};
                int ordinal = ((Enum<?>) facing).ordinal();
                if (ordinal >= 0 && ordinal < 6) {
                    int[] o = offsets[ordinal];
                    candidates.add(new Pending(c[0] + o[0], c[1] + o[1], c[2] + o[2], tick));
                }
            }
        } catch (RuntimeException ignored) {
            // placement evidence is best-effort
        }
    }

    void startManual(Mc mc, long tick) {
        if (recording) {
            return;
        }
        manual = true;
        start(mc, mc.player(), mc.world(), tick);
    }

    Path stopManual(Mc mc) {
        if (!recording || !manual) {
            return null;
        }
        return finish(mc, "SUCCESS");
    }

    // ---- internals ---------------------------------------------------------------------------

    private static final String[] INPUT_KEYS = {"forward", "back", "left", "right", "jump", "sneak", "sprint"};
    private int previousInput;
    private double sampleX = Double.NaN, sampleY, sampleZ;

    private ReplayFile.Frame sample(Mc mc, Object p) {
        int[] held = mc.heldItem(p);
        double x = mc.x(p), y = mc.y(p), z = mc.z(p);
        ReplayFile.Frame frame = new ReplayFile.Frame(x, y, z, mc.yaw(p), mc.pitch(p), mc.headYaw(p), mc.bodyYaw(p),
            mc.sneaking(p), mc.onGround(p), mc.swing(p), mc.limbAmount(p), mc.limbSwing(p), held[0], held[1]);
        int input = 0;
        try {
            for (int i = 0; i < INPUT_KEYS.length; i++) {
                if (mc.keyDown(INPUT_KEYS[i])) {
                    input |= 1 << i;
                }
            }
            for (int button = 0; button < 3; button++) {
                if (mc.held(button - 100)) {
                    input |= 1 << (7 + button);
                }
            }
        } catch (RuntimeException unavailable) {
            return frame;
        }
        boolean first = Double.isNaN(sampleX);
        frame = frame.withInput(input, input & ~previousInput, previousInput & ~input,
            first ? 0 : x - sampleX, first ? 0 : y - sampleY, first ? 0 : z - sampleZ);
        previousInput = input;
        sampleX = x; sampleY = y; sampleZ = z;
        return frame;
    }

    private void start(Mc mc, Object player, Object world, long tick) {
        reset();
        recording = true;
        identity = identityOf(mc, player);
        server = mc.server();
        ArrayList<ReplayFile.Frame> pre = new ArrayList<>(preFrames);
        ArrayList<Long> preT = new ArrayList<>(preTicks);
        firstTick = preT.isEmpty() ? tick : preT.get(0);
        frames.addAll(pre);
        // placements made during the run-up belong to the replay, tagged at their own tick
        for (Pending placed : prePlacements) {
            if (placed.tick >= firstTick) {
                record(mc, world, placed.x, placed.y, placed.z, (int) (placed.tick - firstTick), true);
            }
        }
        prePlacements.clear();
        preFrames.clear();
        preTicks.clear();
        Log.info("recording started (" + (manual ? "manual" : "tracker") + ") on " + server);
    }

    private void append(Mc mc, Object world, ReplayFile.Frame frame, long tick) {
        if (frames.size() >= ReplayFile.MAX_FRAMES) {
            truncated = true;
            return;
        }
        frames.add(frame);
        resolveCandidates(mc, world, tick, true);
        watchNear(mc, world, frame, tick, true);
        scan(mc, world, frame);
    }

    /** Placements show up in the world one tick after the click; check the clicked spots then. */
    private void resolveCandidates(Mc mc, Object world, long tick, boolean live) {
        if (candidates.isEmpty()) {
            return;
        }
        List<Pending> due = new ArrayList<>(candidates);
        candidates.clear();
        Set<Long> seen = new HashSet<>();
        for (Pending c : due) {
            if (!seen.add(ReplayFile.Block.key(c.x, c.y, c.z))) {
                continue;
            }
            int state;
            try {
                state = mc.combined(mc.stateAt(world, c.x, c.y, c.z));
            } catch (RuntimeException unloaded) {
                continue;
            }
            if (state == 0) {
                continue;
            }
            if (!Integer.valueOf(0).equals(near.get(ReplayFile.Block.key(c.x, c.y, c.z)))) {
                continue;
            }
            Integer known = states.get(ReplayFile.Block.key(c.x, c.y, c.z));
            if (live) {
                if (known == null || known != state) {
                    record(mc, world, c.x, c.y, c.z, Math.max(0, frames.size() - 1), true);
                }
            } else {
                prePlacements.add(new Pending(c.x, c.y, c.z, tick));
            }
        }
    }

    /**
     * Placement detection that needs no hook: the blocks within reach are compared with the previous
     * tick, and every air-to-block change is a placement. Some client maps do not expose the
     * right-click method to hook (the agent reports {@code controller=null}), so this is the primary
     * source; the hook, when present, only makes it a tick earlier.
     */
    private double watchedX = Double.NaN, watchedY, watchedZ;
    private boolean previousUse;
    private int previousHeld;

    private void watchNear(Mc mc, Object world, ReplayFile.Frame frame, long tick, boolean live) {
        int x = (int) Math.floor(frame.x), y = (int) Math.floor(frame.y), z = (int) Math.floor(frame.z);
        // After a teleport (or a respawn) the box covers new ground, whose blocks arrive with their
        // chunks: that is not the player placing them. Start a new baseline instead of diffing.
        boolean moved = Double.isNaN(watchedX) || Math.abs(frame.x - watchedX) > 3 || Math.abs(frame.y - watchedY) > 3
            || Math.abs(frame.z - watchedZ) > 3;
        watchedX = frame.x; watchedY = frame.y; watchedZ = frame.z;
        if (moved) {
            near.clear();
            previousUse = false;
            previousHeld = 0;
        }
        int held = mc.heldItem(mc.player())[0];
        boolean use = mc.keyDown("use");
        boolean placementInput = use || previousUse;
        int oldHeld = previousHeld;
        previousUse = use;
        previousHeld = held;
        int radius = live ? 5 : 3;
        Map<Long, Integer> seen = new HashMap<>();
        for (int bx = x - radius; bx <= x + radius; bx++) {
            for (int bz = z - radius; bz <= z + radius; bz++) {
                for (int by = Math.max(0, y - 3); by <= Math.min(255, y + 2); by++) {
                    long key = ReplayFile.Block.key(bx, by, bz);
                    int state;
                    try {
                        state = mc.combined(mc.stateAt(world, bx, by, bz));
                    } catch (RuntimeException unloaded) {
                        continue;
                    }
                    seen.put(key, state);
                    Integer before = near.get(key);
                    if (before == null || before != 0 || state == 0) {
                        continue;
                    }
                    // A server update alone is not evidence that this player placed a block.
                    double dx = bx + .5 - frame.x, dy = by + .5 - (frame.y + 1.62), dz = bz + .5 - frame.z;
                    if (Plugin.islands().originalState(bx, by, bz, state) != state
                        || (held != (state >> 4) && oldHeld != (state >> 4)) || !placementInput
                        || dx * dx + dy * dy + dz * dz > 25) {
                        continue;
                    }
                    if (!blockHookSeen && !manual) {
                        trackerPlacement();
                    }
                    if (live) {
                        Integer known = states.get(key);
                        if (known == null || known != state) {
                            record(mc, world, bx, by, bz, Math.max(0, frames.size() - 1), true);
                        }
                    } else {
                        prePlacements.add(new Pending(bx, by, bz, tick));
                    }
                }
            }
        }
        near.clear();
        near.putAll(seen);
    }

    private void record(Mc mc, Object world, int x, int y, int z, int frameIndex, boolean placed) {
        if (blocks.size() >= ReplayFile.MAX_BLOCKS) {
            truncated = true;
            return;
        }
        int state;
        try {
            state = Plugin.islands().originalState(x, y, z, mc.combined(mc.stateAt(world, x, y, z)));
        } catch (RuntimeException unloaded) {
            return;
        }
        long key = ReplayFile.Block.key(x, y, z);
        Integer previous = states.put(key, state);
        if (previous != null && previous == state && !placed) {
            return;
        }
        int tick = Math.min(frameIndex, ReplayFile.MAX_FRAMES - 1);
        blocks.add(new ReplayFile.Block(x, y, z, state >> 4, state & 15, tick, placed));
    }

    private void scan(Mc mc, Object world, ReplayFile.Frame frame) {
        int x = (int) Math.floor(frame.x), y = (int) Math.floor(frame.y), z = (int) Math.floor(frame.z);
        if (x == lastX && y == lastY && z == lastZ) {
            return;
        }
        boolean first = lastX == Integer.MIN_VALUE;
        int radius = first ? 10 : 6, below = first ? 12 : 10, above = first ? 6 : 4;
        for (int bx = x - radius; bx <= x + radius; bx++) {
            for (int bz = z - radius; bz <= z + radius; bz++) {
                for (int by = Math.max(0, y - below); by <= Math.min(255, y + above); by++) {
                    long key = ReplayFile.Block.key(bx, by, bz);
                    if (scanned.size() >= 400000) {
                        truncated = true;
                        break;
                    }
                    if (!scanned.add(key) || states.containsKey(key)) {
                        continue;
                    }
                    int state;
                    try {
                        state = Plugin.islands().originalState(bx, by, bz, mc.combined(mc.stateAt(world, bx, by, bz)));
                    } catch (RuntimeException unloaded) {
                        continue;
                    }
                    if (state != 0) {
                        states.put(key, state);
                        if (blocks.size() >= ReplayFile.MAX_BLOCKS) {
                            truncated = true;
                            continue;
                        }
                        blocks.add(new ReplayFile.Block(bx, by, bz, state >> 4, state & 15, 0, false));
                    }
                }
            }
        }
        lastX = x; lastY = y; lastZ = z;
    }

    private Path finish(Mc mc, String status) {
        recording = false;
        boolean wasManual = manual;
        manual = false;
        if (frames.size() < 2 || (!wasManual && !hasPlacement())) {
            // the tracker also reports teleports and falls; a bridge attempt places at least one block
            if (!wasManual) {
                Log.info("run without placements ignored (" + status + ")");
            }
            reset();
            return null;
        }
        try {
            Properties p = new Properties();
            // a manual recording has nothing to do with the tracker's last run
            double ticksTime = (frames.size() - 1) / 20.0;
            double time = wasManual ? ticksTime : trackerDouble("getCurrentBridgeTime", Double.NaN);
            if (!wasManual && (!Double.isFinite(time) || time <= 0)) {
                time = placementDuration(frames.size(), blocks);
            }
            int jumps = wasManual ? 0 : (int) trackerDouble("getJumpCount", 0);
            String axis = wasManual ? guessAxis() : trackerString("getCurrentAxis", guessAxis());
            long created = System.currentTimeMillis();
            p.setProperty("id", UUID.randomUUID().toString());
            p.setProperty("status", status);
            p.setProperty("time", String.valueOf(time));
            p.setProperty("jumps", String.valueOf(jumps));
            p.setProperty("axis", "Z".equals(axis) ? "Z" : "X");
            p.setProperty("created", String.valueOf(created));
            p.setProperty("server", server);
            p.setProperty("protected", "false");
            p.setProperty("imported", "false");
            p.setProperty("recorder", "bridgetap-replays");
            List<String> lines = wasManual ? new ArrayList<>() : trackerLines();
            p.setProperty("count", String.valueOf(lines.size()));
            for (int i = 0; i < lines.size(); i++) {
                p.setProperty("line." + i, lines.get(i));
            }
            String name = String.format(java.util.Locale.ROOT, "%s %.2fs %s", "SUCCESS".equals(status) ? "Success" : "Fail", time,
                new java.text.SimpleDateFormat("yyyy-MM-dd HH-mm-ss").format(new java.util.Date(created)));
            p.setProperty("name", name);
            ReplayFile replay = new ReplayFile(frames, blocks, identity, 0, 6000, truncated, p);
            Path target = Store.unique(Store.replays(), name, ".btreplay");
            replay.write(target);
            Store.prune();
            Log.info("replay saved: " + target.getFileName() + " (" + frames.size() + " ticks, " + blocks.size() + " blocks)");
            Plugin.notify("§bReplay " + ("SUCCESS".equals(status) ? "§a" : "§c") + String.format(java.util.Locale.ROOT, "%.2fs", time)
                + "§b saved §7- §f/btr play§7 to watch" + (wasManual ? "" : ", §f/btr save§7 to keep"));
            return target;
        } catch (Exception failed) {
            Log.warn("could not save replay", failed);
            Plugin.notify("§cReplay could not be saved: " + failed.getMessage());
            return null;
        } finally {
            reset();
        }
    }

    private boolean hasPlacement() {
        for (ReplayFile.Block b : blocks) {
            if (b.placed) {
                return true;
            }
        }
        return false;
    }

    static double placementDuration(int frameCount, List<ReplayFile.Block> blocks) {
        int first = frameCount - 1;
        for (ReplayFile.Block b : blocks) {
            if (b.placed) first = Math.min(first, b.tick);
        }
        return Math.max(1, frameCount - 1 - first) / 20.0;
    }

    private String guessAxis() {
        ReplayFile.Frame a = frames.get(0), b = frames.get(frames.size() - 1);
        return Math.abs(b.x - a.x) >= Math.abs(b.z - a.z) ? "X" : "Z";
    }

    void discard() {
        if (recording) {
            Log.info("recording discarded");
        }
        recording = false;
        manual = false;
        reset();
    }

    private void reset() {
        frames.clear();
        blocks.clear();
        states.clear();
        scanned.clear();
        truncated = false;
        lastX = Integer.MIN_VALUE;
    }

    private static ReplayFile.Identity identityOf(Mc mc, Object player) {
        try {
            Object profile = mc.profile(player);
            UUID id = (UUID) profile.getClass().getMethod("getId").invoke(profile);
            String name = (String) profile.getClass().getMethod("getName").invoke(profile);
            String value = "", signature = "";
            Object properties = profile.getClass().getMethod("getProperties").invoke(profile);
            Object textures = properties.getClass().getMethod("get", Object.class).invoke(properties, "textures");
            if (textures instanceof java.util.Collection && !((java.util.Collection<?>) textures).isEmpty()) {
                Object texture = ((java.util.Collection<?>) textures).iterator().next();
                value = String.valueOf(texture.getClass().getMethod("getValue").invoke(texture));
                Object sig = texture.getClass().getMethod("getSignature").invoke(texture);
                signature = sig == null ? "" : String.valueOf(sig);
            }
            String safeName = name == null ? "Player" : name;
            return new ReplayFile.Identity(id == null ? ReplayFile.Identity.unknown().uuid : id.toString(), safeName, safeName, value, signature, "default", 127);
        } catch (Exception unavailable) {
            return ReplayFile.Identity.unknown();
        }
    }

    // ---- BridgeTap agent tracker (optional) --------------------------------------------------

    private static Class<?> tracker;

    private static void requirePlacementStart() {
        Class<?> type = trackerClass();
        if (type == null) return;
        try {
            type.getMethod("setTakeOffMayStart", boolean.class).invoke(null, false);
        } catch (ReflectiveOperationException ignored) {
            // Older agent versions may not expose this setting.
        }
    }

    private static void trackerPlacement() {
        Class<?> type = trackerClass();
        if (type == null) return;
        try {
            type.getMethod("onBlockPlaced").invoke(null);
        } catch (ReflectiveOperationException failed) {
            Log.warn("could not forward placement to tracker", failed);
        }
    }

    private static Class<?> trackerClass() {
        if (tracker == null) {
            try {
                tracker = Class.forName("com.bridger.compat.Tracker", false, null);
            } catch (Throwable absent) {
                return null;
            }
        }
        return tracker;
    }

    private String trackerStatus() {
        Class<?> type = trackerClass();
        if (type == null) {
            if (!trackerWarned) {
                trackerWarned = true;
                Log.warn("BridgeTap tracker not loaded: automatic recording is off, use /btr rec");
            }
            return null;
        }
        try {
            Object status = type.getMethod("getStatus").invoke(null);
            return status == null ? null : status.toString();
        } catch (Throwable failed) {
            return null;
        }
    }

    private static double trackerDouble(String name, double fallback) {
        Class<?> type = trackerClass();
        if (type == null) {
            return fallback;
        }
        try {
            Object value = type.getMethod(name).invoke(null);
            return value instanceof Number ? ((Number) value).doubleValue() : fallback;
        } catch (Throwable failed) {
            return fallback;
        }
    }

    private static String trackerString(String name, String fallback) {
        Class<?> type = trackerClass();
        if (type == null) {
            return fallback;
        }
        try {
            Object value = type.getMethod(name).invoke(null);
            return value == null ? fallback : value.toString();
        } catch (Throwable failed) {
            return fallback;
        }
    }

    private static List<String> trackerLines() {
        List<String> out = new ArrayList<>();
        Class<?> type = trackerClass();
        if (type == null) {
            return out;
        }
        try {
            Method entries = type.getMethod("getEntries");
            Object list = entries.invoke(null);
            if (list instanceof List) {
                for (Object entry : (List<?>) list) {
                    if (out.size() >= 2000) {
                        break;
                    }
                    String text = String.valueOf(entry).replaceAll("§.", "");
                    if (text.matches("[\\w.$]+@[0-9a-f]+")) {
                        break; // no readable summary in this agent build
                    }
                    out.add(text);
                }
            }
        } catch (Throwable ignored) {
            // the summary lines are informational
        }
        return out;
    }
}
