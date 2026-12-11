package com.bridger.replays;

import java.nio.file.Path;
import java.util.ArrayList;
import java.util.List;
import java.util.UUID;

/**
 * Plays a recording back inside the live world.
 *
 * <p>No rendering code of our own: the recorded player becomes a real client-side
 * {@code EntityOtherPlayerMP} (with its skin, animations, sneaking and held item), the bridge is
 * rebuilt with client-side block changes, and the camera is a second invisible entity handed to
 * {@code Minecraft.setRenderViewEntity}. The game draws all of it exactly as it would draw another
 * player on a server, which is why this works the same on Lunar and Badlion.
 *
 * <p>Camera modes: FREE flies with the movement keys (the real player is frozen), POV looks through
 * the recorded player's eyes, BODY leaves the camera on the player.
 */
final class Playback {
    enum Camera { FREE, POV, BODY }

    private static final int GHOST_ID = -424201;
    private static final int CAMERA_ID = -424202;
    private static final float[] SPEEDS = {0.25f, 0.5f, 1f, 2f, 4f};

    private final Mc mc;
    private final ReplayFile replay;
    private final List<ReplayFile.Frame> frames;
    private final List<ReplayFile.Block> blocks;
    private final String title;
    private final Object world;
    private final Object player;
    private final BlockEdits edits = new BlockEdits();

    private Object ghost;
    private Object camera;
    private Object savedInput;
    private Camera mode = Camera.FREE;
    private double cursor;
    private int appliedBlocksAt = -1;
    private boolean paused;
    private int speedIndex = 2;
    private double camX, camY, camZ;
    private float lastSwing;

    private Playback(Mc mc, ReplayFile replay, String title, int dx, int dy, int dz) {
        this.mc = mc;
        this.replay = replay;
        this.title = title;
        this.world = mc.world();
        this.player = mc.player();
        List<ReplayFile.Frame> f = new ArrayList<>(replay.frames.size());
        for (ReplayFile.Frame frame : replay.frames) {
            f.add(dx == 0 && dy == 0 && dz == 0 ? frame : frame.shifted(dx, dy, dz));
        }
        List<ReplayFile.Block> b = new ArrayList<>(replay.blocks.size());
        for (ReplayFile.Block block : replay.blocks) {
            b.add(dx == 0 && dy == 0 && dz == 0 ? block
                : new ReplayFile.Block(block.x + dx, block.y + dy, block.z + dz, block.id, block.meta, block.tick, block.placed));
        }
        this.frames = f;
        this.blocks = b;
    }

    /**
     * Starts a replay. {@code here} forces it to be rebuilt in front of the player; otherwise it plays
     * where it was recorded when that is within 96 blocks, and in front of the player when not.
     */
    static Playback start(Mc mc, Path file, Boolean here) throws Exception {
        ReplayFile replay = ReplayFile.read(file);
        Object p = mc.player();
        ReplayFile.Frame first = replay.frames.get(0);
        double far = Math.hypot(mc.x(p) - first.x, mc.z(p) - first.z);
        boolean relocate = here != null ? here : far > 96;
        int dx = 0, dy = 0, dz = 0;
        if (relocate) {
            dx = (int) Math.floor(mc.x(p)) - (int) Math.floor(first.x);
            dy = (int) Math.floor(mc.y(p)) - (int) Math.floor(first.y);
            dz = (int) Math.floor(mc.z(p)) - (int) Math.floor(first.z);
        }
        String title = replay.metadata.getProperty("name", Store.stem(file));
        Playback playback = new Playback(mc, replay, title, dx, dy, dz);
        playback.begin();
        return playback;
    }

    private void begin() throws Exception {
        // terrain first: background blocks where the world differs, recorded placements cleared
        for (ReplayFile.Block b : blocks) {
            if (!b.placed && b.tick == 0) {
                edits.set(mc, world, b.x, b.y, b.z, b.id, b.meta);
            }
        }
        applyBlocks(0);
        ReplayFile.Frame first = frames.get(0);
        UUID ghostId;
        try {
            ghostId = UUID.fromString(replay.identity.uuid);
        } catch (IllegalArgumentException bad) {
            ghostId = UUID.randomUUID();
        }
        ghost = mc.spawnPlayer(GHOST_ID, ghostId, replay.identity.name, replay.identity.textureValue, replay.identity.textureSignature,
            first.x, first.y, first.z, first.yaw, first.pitch);
        mc.setHeadYaw(ghost, first.headYaw);
        mc.setHeldItem(ghost, first.itemId, first.itemDamage);

        // start the free camera a few blocks behind and above the recorded player, looking at them
        // the run-up may start mid-air (a respawn); aim the camera at the first frame on the ground
        ReplayFile.Frame anchor = first;
        for (ReplayFile.Frame f : frames) {
            if (f.onGround) {
                anchor = f;
                break;
            }
        }
        double yawRad = Math.toRadians(anchor.yaw);
        camX = anchor.x + Math.sin(yawRad) * 5;
        camY = anchor.y + 3.0;
        camZ = anchor.z - Math.cos(yawRad) * 5;
        camera = mc.spawnPlayer(CAMERA_ID, UUID.randomUUID(), "camera", null, null, camX, camY, camZ, anchor.yaw, 25f);
        mc.setInvisible(camera, true);
        mc.setRotation(player, anchor.yaw, 25f, anchor.yaw, 25f);
        setMode(Camera.FREE);
        int failed = edits.failedAndReset();
        if (failed > 0) {
            Log.warn(failed + " replay blocks could not be placed (chunks not loaded)");
        }
        Log.info("playing '" + title + "' (" + frames.size() + " ticks, " + blocks.size() + " blocks)");
    }

    boolean sameWorld() {
        return mc.world() == world && mc.player() == player;
    }

    // ---- controls ----------------------------------------------------------------------------

    void togglePause() {
        if (atEnd()) {
            cursor = 0;
            paused = false;
            return;
        }
        paused = !paused;
    }

    boolean paused() {
        return paused;
    }

    void seekSeconds(double seconds) {
        double step = paused ? Math.signum(seconds) : seconds * 20;
        seek(cursor + step);
    }

    void seek(double tick) {
        cursor = Math.max(0, Math.min(frames.size() - 1, tick));
        applyFrame(true);
    }

    void cycleSpeed() {
        speedIndex = (speedIndex + 1) % SPEEDS.length;
    }

    void setSpeed(float speed) {
        int best = 2;
        for (int i = 0; i < SPEEDS.length; i++) {
            if (Math.abs(SPEEDS[i] - speed) < Math.abs(SPEEDS[best] - speed)) {
                best = i;
            }
        }
        speedIndex = best;
    }

    void cycleCamera() {
        setMode(Camera.values()[(mode.ordinal() + 1) % Camera.values().length]);
    }

    void setMode(Camera next) {
        mode = next;
        try {
            if (next == Camera.BODY) {
                unfreeze();
                mc.setRenderViewEntity(player);
            } else {
                freeze();
                if (next == Camera.FREE) {
                    camX = mc.x(camera);
                    camY = mc.y(camera);
                    camZ = mc.z(camera);
                    if (mc.renderViewEntity() == ghost) {
                        ReplayFile.Frame f = frame();
                        camX = f.x; camY = f.y + 1.62; camZ = f.z;
                        mc.placeAt(camera, camX, camY, camZ, f.yaw, f.pitch);
                    }
                }
                mc.setRenderViewEntity(next == Camera.POV ? ghost : camera);
            }
        } catch (RuntimeException failed) {
            Log.warn("camera switch failed", failed);
        }
    }

    Camera mode() {
        return mode;
    }

    private void freeze() {
        if (savedInput != null) {
            return;
        }
        try {
            savedInput = mc.movementInput(player);
            mc.setMovementInput(player, mc.inertInput());
        } catch (Exception failed) {
            savedInput = null;
            Log.warn("could not freeze the player for the free camera", failed);
        }
    }

    private void unfreeze() {
        if (savedInput == null) {
            return;
        }
        try {
            mc.setMovementInput(player, savedInput);
        } catch (RuntimeException failed) {
            Log.warn("could not restore player input", failed);
        }
        savedInput = null;
    }

    // ---- per tick ----------------------------------------------------------------------------

    void tick() {
        if (!paused && !atEnd()) {
            cursor = Math.min(frames.size() - 1, cursor + SPEEDS[speedIndex]);
        }
        applyFrame(false);
        if (mode == Camera.FREE) {
            flyCamera();
        }
    }

    /** Between ticks: keep the camera looking where the mouse points (the real player's rotation). */
    void frame(Object unused) {
        if (mode != Camera.FREE || camera == null) {
            return;
        }
        try {
            mc.setRotation(camera, mc.yaw(player), mc.pitch(player), mc.prevYaw(player), mc.prevPitch(player));
            mc.setHeadYaw(camera, mc.yaw(player));
        } catch (RuntimeException ignored) {
            // cosmetic
        }
    }

    private void flyCamera() {
        if (savedInput == null) {
            return;
        }
        float[] in = mc.readInput(savedInput);
        float strafe = in[0], forward = in[1];
        double up = (in[2] > 0 ? 1 : 0) - (in[3] > 0 ? 1 : 0);
        double speed = 0.55;
        double yaw = Math.toRadians(mc.yaw(player));
        double dx = strafe * Math.cos(yaw) - forward * Math.sin(yaw);
        double dz = forward * Math.cos(yaw) + strafe * Math.sin(yaw);
        double length = Math.sqrt(dx * dx + dz * dz);
        if (length > 1) {
            dx /= length;
            dz /= length;
        }
        camX += dx * speed;
        camY += up * speed;
        camZ += dz * speed;
        mc.moveTo(camera, camX, camY, camZ, mc.yaw(player), mc.pitch(player));
    }

    private ReplayFile.Frame frame() {
        return frames.get((int) Math.floor(cursor));
    }

    private void applyFrame(boolean jump) {
        int index = (int) Math.floor(cursor);
        ReplayFile.Frame a = frames.get(index);
        ReplayFile.Frame b = frames.get(Math.min(frames.size() - 1, index + 1));
        double t = cursor - index;
        double x = a.x + (b.x - a.x) * t, y = a.y + (b.y - a.y) * t, z = a.z + (b.z - a.z) * t;
        if (jump) {
            mc.placeAt(ghost, x, y, z, a.yaw, a.pitch);
        } else {
            mc.moveTo(ghost, x, y, z, a.yaw, a.pitch);
        }
        mc.setHeadYaw(ghost, a.headYaw);
        mc.setSneaking(ghost, a.sneaking);
        if (a.swing > 0 && (lastSwing == 0 || a.swing < lastSwing)) {
            mc.swingItem(ghost);
        }
        lastSwing = a.swing;
        mc.setHeldItem(ghost, a.itemId, a.itemDamage);
        if (mode == Camera.POV && camera != null) {
            camX = x; camY = y + 1.62; camZ = z;
        }
        applyBlocks(index);
    }

    /** Makes the world show exactly the placements made up to {@code tick}. */
    private void applyBlocks(int tick) {
        if (tick == appliedBlocksAt) {
            return;
        }
        int from = appliedBlocksAt;
        boolean forward = tick > from;
        for (ReplayFile.Block b : blocks) {
            if (!b.placed && b.tick == 0) {
                continue;
            }
            boolean shown = b.tick <= tick;
            boolean wasShown = from >= 0 && b.tick <= from;
            if (from >= 0 && shown == wasShown) {
                continue;
            }
            if (shown) {
                edits.set(mc, world, b.x, b.y, b.z, b.id, b.meta);
            } else {
                edits.set(mc, world, b.x, b.y, b.z, 0, 0);
            }
        }
        appliedBlocksAt = tick;
        if (!forward) {
            lastSwing = 0;
        }
    }

    boolean atEnd() {
        return cursor >= frames.size() - 1;
    }

    // ---- stop --------------------------------------------------------------------------------

    void stop() {
        boolean alive = sameWorld();
        if (alive) {
            unfreeze();
            try {
                mc.setRenderViewEntity(player);
            } catch (RuntimeException ignored) {
                // world closing
            }
            mc.despawn(world, GHOST_ID);
            mc.despawn(world, CAMERA_ID);
            edits.restore(mc);
        } else {
            savedInput = null;
            edits.forget();
        }
        ghost = null;
        camera = null;
        Log.info("replay stopped");
    }

    // ---- HUD ---------------------------------------------------------------------------------

    String statusLine() {
        String state = atEnd() ? "§e■ END" : paused ? "§e❚❚" : "§a▶";
        return String.format(java.util.Locale.ROOT, "%s §f%.2fs §7/ %.2fs  §bx%s  §d%s",
            state, cursor / 20.0, (frames.size() - 1) / 20.0, speedLabel(), mode.name());
    }

    String title() {
        return title;
    }

    private String speedLabel() {
        float speed = SPEEDS[speedIndex];
        return speed == (int) speed ? String.valueOf((int) speed) : String.valueOf(speed);
    }

    static String helpLine() {
        return "§7←/→ seek  ↓ pause  ↑ speed  RShift camera  End stop";
    }
}
