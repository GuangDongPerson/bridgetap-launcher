package com.bridger.replays;

import java.nio.file.Path;
import java.util.ArrayList;
import java.util.List;
import java.util.Locale;
import java.util.UUID;

/**
 * Plays a recording back inside the live world, driven the way the BridgeTap mod (and its web player)
 * drives a replay.
 *
 * <p>The recorded player becomes a client-side {@code EntityOtherPlayerMP}, the bridge is rebuilt with
 * client-side block changes, and the view comes from a second invisible entity handed to
 * {@code Minecraft.setRenderViewEntity}. The game draws all of it like any other player.
 *
 * <p>Controls are the mod's: the hotbar holds the replay tools and a click uses the selected one —
 * slot 1 stick <i>Backward</i>, 2 slime ball <i>Play / Pause</i> (an arrow, <i>Replay from
 * beginning</i>, once finished), 3 stick <i>Forward</i>, 4 clock <i>Playback speed</i>, 5 book
 * <i>Jumps</i>, 9 barrier <i>Exit replay</i>. Sticks step one second while playing and one tick while
 * paused. The free camera flies with the movement keys (jump up, sneak down, sprint faster);
 * left-clicking the recorded player looks through their eyes, and sneaking returns to the free camera.
 *
 * <p>While a replay runs the real player is frozen, its hotbar shows the tools (client-side only, put
 * back on exit), and attack, use, drop, inventory and pick-block are unbound so a click can never
 * reach the server.
 */
final class Playback {
    enum Camera { FREE, POV }

    static final int BACK = 0, CENTER = 1, FORWARD = 2, SPEED = 3, JUMPS = 4, EXIT = 8;
    private static final int STICK = 280, SLIME_BALL = 341, ARROW = 262, CLOCK = 347, BOOK = 340, BARRIER = 166;
    private static final String[] UNBOUND = {"attack", "use", "drop", "inventory", "pick"};

    private static final int GHOST_ID = -424201;
    private static final int CAMERA_ID = -424202;
    private static final float[] SPEEDS = {0.25f, 0.5f, 1f, 2f, 4f};
    private static final double FLY = 12 / 20.0, FLY_FAST = 36 / 20.0;

    private final Mc mc;
    private final ReplayFile replay;
    private final List<ReplayFile.Frame> frames;
    private final List<ReplayFile.Block> blocks;
    private final List<Integer> jumps = new ArrayList<>();
    private final String title;
    private final Object world;
    private final Object player;
    private final BlockEdits edits = new BlockEdits();

    private Object ghost;
    private Object camera;
    private Object savedInput;
    private Object[] savedHotbar;
    private int savedSlot = -1;
    private int[] savedKeys;
    private Camera mode = Camera.FREE;
    private double cursor;
    private int appliedBlocksAt = -1;
    private boolean paused;
    private int speedIndex = 2;
    private double camX, camY, camZ;
    private float lastSwing;
    private int previousSlot = CENTER;
    private int centerItem;
    private boolean attackWasDown, useWasDown, sneakWasDown;
    private boolean exitRequested;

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
        // a jump is a take-off: on the ground one tick, rising in the air the next
        for (int i = 1; i < f.size(); i++) {
            if (f.get(i - 1).onGround && !f.get(i).onGround && f.get(i).y > f.get(i - 1).y) {
                jumps.add(i - 1);
            }
        }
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
        spawnGhost(first);
        camera = mc.spawnPlayer(CAMERA_ID, UUID.randomUUID(), "camera", null, null, first.x, first.y, first.z, first.yaw, 0);
        mc.setInvisible(camera, true);
        freeze();
        installTools();
        resetCamera();
        int failed = edits.failedAndReset();
        if (failed > 0) {
            Log.warn(failed + " replay blocks could not be placed (chunks not loaded)");
        }
        Log.info("playing '" + title + "' (" + frames.size() + " ticks, " + blocks.size() + " blocks, " + jumps.size() + " jumps)");
    }

    private void spawnGhost(ReplayFile.Frame frame) throws Exception {
        UUID ghostId;
        try {
            ghostId = UUID.fromString(replay.identity.uuid);
        } catch (IllegalArgumentException bad) {
            ghostId = UUID.randomUUID();
        }
        ghost = mc.spawnPlayer(GHOST_ID, ghostId, replay.identity.name, replay.identity.textureValue, replay.identity.textureSignature,
            frame.x, frame.y, frame.z, frame.yaw, frame.pitch);
        mc.setHeadYaw(ghost, frame.headYaw);
        mc.setHeldItem(ghost, frame.itemId, frame.itemDamage);
        mc.setSneaking(ghost, frame.sneaking);
    }

    boolean sameWorld() {
        return mc.world() == world && mc.player() == player;
    }

    boolean pov() { return mode == Camera.POV; }

    void renderCoordinates(float partial) {
        if (pov() || ghost == null) return;
        ReplayFile.Frame f = pose();
        Object view = mc.renderViewEntity();
        if (view == null) return;
        Gl.init(mc.loader);
        java.util.List<Object[]> cache = Gl.saveCache();
        Gl.pushAttrib(Gl.GL_ALL_ATTRIB_BITS);
        Gl.pushMatrix();
        try {
            double x=mc.d(view,"lastTickPosX","P")+(mc.x(view)-mc.d(view,"lastTickPosX","P"))*partial;
            double y=mc.d(view,"lastTickPosY","Q")+(mc.y(view)-mc.d(view,"lastTickPosY","Q"))*partial;
            double z=mc.d(view,"lastTickPosZ","R")+(mc.z(view)-mc.d(view,"lastTickPosZ","R"))*partial;
            Gl.translate(f.x-x, f.y-y+2.55, f.z-z);
            Gl.rotate(-mc.yaw(view),0,1,0); Gl.rotate(mc.pitch(view),1,0,0);
            Gl.scale(-.025,-.025,.025);
            Gl.disable(Gl.GL_LIGHTING); Gl.enable(Gl.GL_TEXTURE_2D);
            Gl.enable(Gl.GL_BLEND); Gl.blendFunc(Gl.GL_SRC_ALPHA,Gl.GL_ONE_MINUS_SRC_ALPHA);
            String label=String.format(Locale.US,"X: %.3f  Y: %.3f  Z: %.3f",f.x,f.y,f.z);
            mc.drawText(label,-mc.textWidth(label)/2f,0,0xFFFFFF);
        } finally { Gl.popMatrix(); Gl.popAttrib(); Gl.restoreCache(cache); }
    }

    /** The Exit tool was used; the plugin stops the replay on its next tick. */
    boolean exitRequested() {
        return exitRequested;
    }

    // ---- tools -------------------------------------------------------------------------------

    private void installTools() {
        Object[] main = mc.hotbarStacks(player);
        savedHotbar = new Object[9];
        System.arraycopy(main, 0, savedHotbar, 0, 9);
        savedSlot = mc.selectedSlot(player);
        for (int slot = 0; slot < 9; slot++) {
            main[slot] = null;
        }
        main[BACK] = mc.tool(STICK, label(BACK));
        main[FORWARD] = mc.tool(STICK, label(FORWARD));
        main[SPEED] = mc.tool(CLOCK, label(SPEED));
        main[JUMPS] = mc.tool(BOOK, label(JUMPS));
        main[EXIT] = mc.tool(BARRIER, label(EXIT));
        // the hotbar is drawn from the entity the view comes from: give the camera the same tools
        System.arraycopy(main, 0, mc.hotbarStacks(camera), 0, 9);
        centerItem = 0;
        refreshCenter();
        mc.selectSlot(player, CENTER);
        previousSlot = CENTER;

        savedKeys = new int[UNBOUND.length];
        for (int i = 0; i < UNBOUND.length; i++) {
            savedKeys[i] = mc.keyCode(UNBOUND[i]);
            mc.setKeyCode(UNBOUND[i], 0);
        }
        mc.resetKeyHash();
    }

    private void removeTools(boolean alive) {
        if (savedKeys != null) {
            try {
                for (int i = 0; i < UNBOUND.length; i++) {
                    mc.setKeyCode(UNBOUND[i], savedKeys[i]);
                }
                mc.resetKeyHash();
            } catch (RuntimeException failed) {
                Log.warn("could not restore key bindings", failed);
            }
            savedKeys = null;
        }
        if (alive && savedHotbar != null) {
            try {
                Object[] main = mc.hotbarStacks(player);
                System.arraycopy(savedHotbar, 0, main, 0, 9);
                mc.selectSlot(player, savedSlot);
            } catch (RuntimeException failed) {
                Log.warn("could not restore the hotbar", failed);
            }
        }
        savedHotbar = null;
    }

    private static boolean isTool(int slot) {
        return slot == BACK || slot == CENTER || slot == FORWARD || slot == SPEED || slot == JUMPS || slot == EXIT;
    }

    private String label(int slot) {
        switch (slot) {
            case BACK: return "§eBackward: 1s playing / 1 tick paused";
            case FORWARD: return "§eForward: 1s playing / 1 tick paused";
            case SPEED: return String.format(Locale.US, "§bPlayback speed: %.2fx", SPEEDS[speedIndex]);
            case JUMPS: return "§bJumps - Click to go to the next jump";
            case EXIT: return "§cExit replay";
            default: return atEnd() ? "§aReplay from beginning" : paused ? "§aPlay" : "§aPause";
        }
    }

    /** Slot 2 is a slime ball (play / pause) until the end, then an arrow (replay from the start). */
    private void refreshCenter() {
        int state = atEnd() ? 2 : paused ? 1 : 3;
        if (state == centerItem) {
            return;
        }
        centerItem = state;
        try {
            Object tool = mc.tool(state == 2 ? ARROW : SLIME_BALL, label(CENTER));
            mc.hotbarStacks(player)[CENTER] = tool;
            mc.hotbarStacks(camera)[CENTER] = tool;
        } catch (RuntimeException ignored) {
            // cosmetic
        }
    }

    private void refreshSpeed() {
        try {
            Object tool = mc.tool(CLOCK, label(SPEED));
            mc.hotbarStacks(player)[SPEED] = tool;
            mc.hotbarStacks(camera)[SPEED] = tool;
        } catch (RuntimeException ignored) {
            // cosmetic
        }
    }

    /** Scrolling or number keys must land on a tool: skip the empty slots 6-8 like the mod does. */
    private void keepToolSelected() {
        int slot = mc.selectedSlot(player);
        if (!isTool(slot)) {
            boolean scrolledRight = slot == previousSlot + 1;
            boolean scrolledLeft = slot == previousSlot - 1;
            slot = scrolledRight ? EXIT : scrolledLeft ? JUMPS : previousSlot;
            mc.selectSlot(player, slot);
        }
        previousSlot = slot;
        mc.selectSlot(camera, slot);
    }

    /** Selects hotbar slot {@code slot} (0-8) and uses it, as a click would; for scripted control. */
    void useSlot(int slot, boolean attack) {
        if (isTool(slot)) {
            mc.selectSlot(player, slot);
            mc.selectSlot(camera, slot);
            previousSlot = slot;
            use(attack);
        }
    }

    /** One use of the selected tool. {@code attack} is a left click, otherwise a right click. */
    private void use(boolean attack) {
        int slot = mc.selectedSlot(player);
        if (attack && mode == Camera.FREE && aimsAtGhost()) {
            setMode(Camera.POV);
            status("§bPOV - Sneak to return to free camera");
            return;
        }
        switch (slot) {
            case EXIT:
                exitRequested = true;
                return;
            case BACK:
            case FORWARD: {
                int direction = slot == BACK ? -1 : 1;
                int step = paused ? 1 : 20;
                seek((paused ? Math.floor(cursor) : cursor) + direction * step);
                status(String.format(Locale.US, "§e%s %+.2f seconds", slot == BACK ? "Backward" : "Forward", direction * step / 20.0));
                break;
            }
            case CENTER:
                if (atEnd()) {
                    seek(0);
                    paused = false;
                    status("§aReplay from beginning");
                } else {
                    paused = !paused;
                    status(paused ? "§ePause" : "§aPlay");
                }
                break;
            case SPEED:
                cycleSpeed();
                status(label(SPEED));
                break;
            case JUMPS:
                nextJump();
                break;
            default:
                return;
        }
        refreshCenter();
    }

    private void nextJump() {
        if (jumps.isEmpty()) {
            status("§7No jumps in this replay");
            return;
        }
        int index = 0;
        for (int i = 0; i < jumps.size(); i++) {
            if (jumps.get(i) > Math.floor(cursor)) {
                index = i;
                break;
            }
            index = i + 1 >= jumps.size() ? 0 : i + 1;
        }
        int tick = jumps.get(index);
        seek(tick);
        status(String.format(Locale.US, "§bJump %d/%d §7- §f%.2fs", index + 1, jumps.size(), tick / 20.0));
    }

    private void status(String text) {
        mc.actionBar(text);
    }

    // ---- controls also reachable from /btr and the launcher -----------------------------------

    void togglePause() {
        if (atEnd()) {
            cursor = 0;
            paused = false;
        } else {
            paused = !paused;
        }
        refreshCenter();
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
        refreshCenter();
    }

    void cycleSpeed() {
        speedIndex = (speedIndex + 1) % SPEEDS.length;
        refreshSpeed();
    }

    void setSpeed(float speed) {
        int best = 2;
        for (int i = 0; i < SPEEDS.length; i++) {
            if (Math.abs(SPEEDS[i] - speed) < Math.abs(SPEEDS[best] - speed)) {
                best = i;
            }
        }
        speedIndex = best;
        refreshSpeed();
    }

    void cycleCamera() {
        setMode(mode == Camera.FREE ? Camera.POV : Camera.FREE);
    }

    void setMode(Camera next) {
        if (next == Camera.FREE && mode == Camera.POV) {
            resetCamera();
            return;
        }
        mode = next;
        if (next == Camera.POV) {
            // like the mod: the view stays on the camera (and its hotbar of tools), which now rides
            // the recorded player's eyes. Invisibility can still render a translucent skin
            // to teammates, so remove the client-only ghost completely while in POV.
            mc.despawn(world, GHOST_ID);
            ghost = null;
            ReplayFile.Frame p = pose();
            mc.placeAt(camera, p.x, p.y, p.z, p.yaw, p.pitch);
            mc.setHeadYaw(camera, p.headYaw);
        }
    }

    Camera mode() {
        return mode;
    }

    /** The mod's free-camera start: seven blocks to the side of the player, four up, looking at them. */
    private void resetCamera() {
        ReplayFile.Frame f = currentFrame();
        double a = Math.toRadians(f.yaw + 100);
        camX = f.x + Math.cos(a) * 7;
        camZ = f.z + Math.sin(a) * 7;
        camY = f.y + 4 - 1.62; // the camera entity's eyes are 1.62 above its feet
        float yaw = (float) Math.toDegrees(Math.atan2(-(f.x - camX), f.z - camZ));
        mc.placeAt(camera, camX, camY, camZ, yaw, 22f);
        mc.setRotation(player, yaw, 22f, yaw, 22f);
        mode = Camera.FREE;
        if (ghost == null) {
            try { spawnGhost(pose()); }
            catch (Exception failed) { throw new IllegalStateException("Could not restore replay player", failed); }
        }
        mc.setRenderViewEntity(camera);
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

    /** Whether the crosshair of the free camera is on the recorded player (within 64 blocks). */
    private boolean aimsAtGhost() {
        ReplayFile.Frame f = pose();
        double yaw = Math.toRadians(mc.yaw(player)), pitch = Math.toRadians(mc.pitch(player));
        double[] o = {camX, camY + 1.62, camZ};
        double[] d = {-Math.sin(yaw) * Math.cos(pitch), -Math.sin(pitch), Math.cos(yaw) * Math.cos(pitch)};
        double[] min = {f.x - 0.3, f.y, f.z - 0.3}, max = {f.x + 0.3, f.y + 1.8, f.z + 0.3};
        double near = 0, far = 64;
        for (int axis = 0; axis < 3; axis++) {
            if (Math.abs(d[axis]) < 1e-9) {
                if (o[axis] < min[axis] || o[axis] > max[axis]) {
                    return false;
                }
                continue;
            }
            double t1 = (min[axis] - o[axis]) / d[axis], t2 = (max[axis] - o[axis]) / d[axis];
            near = Math.max(near, Math.min(t1, t2));
            far = Math.min(far, Math.max(t1, t2));
            if (near > far) {
                return false;
            }
        }
        return true;
    }

    // ---- per tick ----------------------------------------------------------------------------

    void tick() {
        if (!paused && !atEnd()) {
            cursor = Math.min(frames.size() - 1, cursor + SPEEDS[speedIndex]);
            if (atEnd()) {
                paused = true;
            }
        }
        applyFrame(false);
        try {
            keepToolSelected();
            refreshCenter();
            boolean sneak = mc.inGame() && mc.keyDown("sneak");
            if (mode == Camera.POV && sneak && !sneakWasDown) {
                resetCamera();
                status("§bFree camera");
            }
            sneakWasDown = sneak;
        } catch (RuntimeException failed) {
            Log.warn("replay controls failed", failed);
        }
        if (mode == Camera.FREE) {
            flyCamera();
        }
    }

    /** Every frame: the camera follows the mouse, and clicks use the selected tool. */
    void frame() {
        if (mode == Camera.FREE && camera != null) {
            try {
                mc.setRotation(camera, mc.yaw(player), mc.pitch(player), mc.prevYaw(player), mc.prevPitch(player));
                mc.setHeadYaw(camera, mc.yaw(player));
            } catch (RuntimeException ignored) {
                // cosmetic
            }
        }
        if (savedKeys == null) {
            return;
        }
        boolean inGame = mc.inGame();
        boolean attack = inGame && mc.held(savedKeys[0]);
        boolean use = inGame && mc.held(savedKeys[1]);
        try {
            if (attack && !attackWasDown) {
                use(true);
            }
            if (use && !useWasDown) {
                use(false);
            }
        } catch (RuntimeException failed) {
            Log.warn("replay tool failed", failed);
        }
        attackWasDown = attack;
        useWasDown = use;
    }

    private void flyCamera() {
        if (!mc.inGame()) {
            mc.moveTo(camera, camX, camY, camZ, mc.yaw(player), mc.pitch(player));
            return;
        }
        double forward = (mc.keyDown("forward") ? 1 : 0) - (mc.keyDown("back") ? 1 : 0);
        double strafe = (mc.keyDown("left") ? 1 : 0) - (mc.keyDown("right") ? 1 : 0);
        double up = (mc.keyDown("jump") ? 1 : 0) - (mc.keyDown("sneak") ? 1 : 0);
        double length = Math.sqrt(forward * forward + strafe * strafe + up * up);
        if (length > 1) {
            forward /= length;
            strafe /= length;
            up /= length;
        }
        double speed = mc.keyDown("sprint") ? FLY_FAST : FLY;
        double yaw = Math.toRadians(mc.yaw(player));
        camX += (strafe * Math.cos(yaw) - forward * Math.sin(yaw)) * speed;
        camY += up * speed;
        camZ += (forward * Math.cos(yaw) + strafe * Math.sin(yaw)) * speed;
        mc.moveTo(camera, camX, camY, camZ, mc.yaw(player), mc.pitch(player));
    }

    private ReplayFile.Frame currentFrame() {
        return frames.get((int) Math.floor(cursor));
    }

    /** The interpolated position at the cursor (inputs and flags from the tick it falls in). */
    private ReplayFile.Frame pose() {
        int index = (int) Math.floor(cursor);
        ReplayFile.Frame a = frames.get(index);
        ReplayFile.Frame b = frames.get(Math.min(frames.size() - 1, index + 1));
        double t = cursor - index;
        return new ReplayFile.Frame(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t, a.z + (b.z - a.z) * t,
            a.yaw, a.pitch, a.headYaw, a.bodyYaw, a.sneaking, a.onGround, a.swing, a.walkSpeed, a.walkProgress, a.itemId, a.itemDamage)
            .withInput(a.held, a.pressed, a.released, a.vx, a.vy, a.vz);
    }

    private void applyFrame(boolean jump) {
        int index = (int) Math.floor(cursor);
        ReplayFile.Frame a = frames.get(index);
        ReplayFile.Frame p = pose();
        if (ghost != null) {
            if (jump) {
                mc.placeAt(ghost, p.x, p.y, p.z, a.yaw, a.pitch);
            } else {
                mc.moveTo(ghost, p.x, p.y, p.z, a.yaw, a.pitch);
            }
            mc.setHeadYaw(ghost, a.headYaw);
            mc.setSneaking(ghost, a.sneaking);
            if (a.swing > 0 && (lastSwing == 0 || a.swing < lastSwing)) {
                mc.swingItem(ghost);
            }
            lastSwing = a.swing;
            mc.setHeldItem(ghost, a.itemId, a.itemDamage);
        }
        if (mode == Camera.POV) {
            if (jump) {
                mc.placeAt(camera, p.x, p.y, p.z, a.yaw, a.pitch);
            } else {
                mc.moveTo(camera, p.x, p.y, p.z, a.yaw, a.pitch);
            }
            mc.setHeadYaw(camera, a.headYaw);
            camX = p.x; camY = p.y; camZ = p.z;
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
        removeTools(alive);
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

    /** The replay panel, the recorded inputs and a web-player style timeline above the hotbar. */
    void renderHud(int width, int height) {
        ReplayFile.Frame f = pose();

        // replay panel, top right (the BridgeTap HUD keeps the top-left corner)
        String line1 = String.format(Locale.US, "§bReplay §f%.2f / %.2fs §7| %.2fx | %s",
            cursor / 20.0, (frames.size() - 1) / 20.0, SPEEDS[speedIndex], atEnd() ? "End" : paused ? "Paused" : "Play");
        String line2 = String.format(Locale.US, "§7Ghost §fX: %.3f  Y: %.3f  Z: %.3f", f.x, f.y, f.z);
        String line3 = mode == Camera.POV ? "§7POV §8- §7Sneak to leave" : "§7Left-click the player: §fPOV";
        int panel = Math.max(mc.textWidth(line1), Math.max(mc.textWidth(line2), mc.textWidth(line3))) + 8;
        int left = width - panel - 3;
        mc.drawRect(left, 3, left + panel, 3 + 36, 0x90000000);
        mc.drawText(line1, left + 4, 5, 0xFFFFFF);
        mc.drawText(line2, left + 4, 16, 0xFFFFFF);
        mc.drawText(line3, left + 4, 27, 0xFFFFFF);

        drawInputs(6, height / 2 - 46, f);
        drawTimeline(width, height);
    }

    /** The mod's keystroke overlay: W, A S D, jump bar, LMB and RMB, lit when held in the recording. */
    private void drawInputs(int x, int y, ReplayFile.Frame f) {
        if (f.held < 0) {
            mc.drawText("§7No input data", x, y + 82, 0xFFFFFF);
            return;
        }
        int held = f.held | f.pressed;
        key(x + 26, y, 24, 24, (held & 1) != 0, "W");
        key(x, y + 26, 24, 24, (held & 4) != 0, "A");
        key(x + 26, y + 26, 24, 24, (held & 2) != 0, "S");
        key(x + 52, y + 26, 24, 24, (held & 8) != 0, "D");
        key(x, y + 52, 76, 14, (held & 16) != 0, "-");
        key(x, y + 68, 37, 24, (held & 128) != 0, "LMB");
        key(x + 39, y + 68, 37, 24, (held & 256) != 0, "RMB");
    }

    private void key(int x, int y, int w, int h, boolean down, String text) {
        mc.drawRect(x, y, x + w, y + h, down ? 0xC0FFFFFF : 0x80000000);
        mc.drawText(text, x + (w - mc.textWidth(text)) / 2f, y + (h - 8) / 2f, down ? 0x202020 : 0xFFFFFF);
    }

    /** Progress bar the width of the hotbar, with a mark for every jump, like the web player's. */
    private void drawTimeline(int width, int height) {
        int left = width / 2 - 91, right = width / 2 + 91, top = height - 28;
        int last = Math.max(1, frames.size() - 1);
        int filled = left + (int) Math.round((right - left) * cursor / last);
        mc.drawRect(left, top, right, top + 3, 0x90000000);
        mc.drawRect(left, top, filled, top + 3, 0xFF55FFFF);
        for (int tick : jumps) {
            int mark = left + (int) Math.round((right - left) * tick / (double) last);
            mc.drawRect(mark, top - 2, mark + 1, top, 0xFFFFFF55);
        }
        mc.drawRect(filled - 1, top - 1, filled + 1, top + 4, 0xFFFFFFFF);
        String now = String.format(Locale.US, "%.2fs", cursor / 20.0);
        String total = String.format(Locale.US, "%.2fs", last / 20.0);
        mc.drawText(now, left - 4 - mc.textWidth(now), top - 3, 0xFFFFFF);
        mc.drawText(total, right + 4, top - 3, 0xAAAAAA);
    }

    String statusLine() {
        String state = atEnd() ? "§e■ END" : paused ? "§e❚❚" : "§a▶";
        return String.format(Locale.ROOT, "%s §f%.2fs §7/ %.2fs  §bx%.2f  §d%s",
            state, cursor / 20.0, (frames.size() - 1) / 20.0, SPEEDS[speedIndex], mode.name());
    }

    String title() {
        return title;
    }

    static String helpLine() {
        return "§7Hotbar: §fsticks §7seek, §fslime ball §7play/pause, §fclock §7speed, §fbook §7jumps, §fbarrier §7exit"
            + " §8| §7left-click the player for POV";
    }
}
