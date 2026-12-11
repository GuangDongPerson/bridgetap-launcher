package com.bridger.replays;

import java.io.IOException;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.Collections;
import java.util.HashMap;
import java.util.List;
import java.util.Map;

/**
 * Custom islands, drawn like the BridgeTap mod draws its scenery.
 *
 * <p>The {@code .btisland} is never built into the world. It is an overlay: its blocks are drawn as
 * block models in the world render pass (the plugin's own hook in {@code EntityRenderer}), so they
 * have no collision and the server never hears of them. Where it goes is the mod's automatic fit
 * ({@link IslandFit}): its start lip on the map's start lip, its finish on the map's finish, turned
 * along the bridge lane.
 *
 * <p>The map's own islands are hidden the way the mod hides them, without touching how they play:
 * their faces are omitted when chunk meshes are rebuilt, preserving every server block and collision
 * box. Finish plates stay visible. {@link #clear} rebuilds the native meshes normally.
 */
final class Islands {
    private volatile java.util.Set<Long> invisible = java.util.Collections.emptySet();
    private Object overlayAccess;
    private int[][] modelCells = new int[0][];
    private int originX, originY, originZ;
    private int[] nativeBounds;

    private IslandFile island;
    private Path placedFile;
    private int extraTurns;
    private String summary = "";
    private Object placedWorld;

    /** World block cells and states of the overlay; parallel arrays. */
    private int[][] cells = new int[0][];
    private Object[] states = new Object[0];
    private int turn;
    private int[] bounds;

    private int list;
    private int staleList;
    private boolean dirty;
    private volatile boolean drawn;
    private boolean drawFailed;

    boolean active() {
        return island != null;
    }

    String placedName() {
        return island == null ? null : island.name;
    }

    String summary() {
        return summary;
    }

    boolean drawn() {
        return drawn;
    }

    /** Hidden native blocks keep their real state in replays recorded over them. */
    int originalState(int x, int y, int z, int state) {
        return state;
    }

    /** Returns {drawn blocks, skipped blocks}. */
    int[] place(Mc mc, Path file, int rotation, int[] at) throws IOException {
        IslandFile template = IslandFile.read(file);
        Object world = mc.world();
        Object player = mc.player();
        if (world == null || player == null) {
            throw new IOException("Join a world first");
        }
        if (!WorldHook.installed()) throw new IOException("3D world render hook unavailable on this client - see plugin log");
        NativeHooks.ensure();
        if (!RenderHooks.maskInstalled) throw new IOException("Island masking hook unavailable: " + NativeHooks.problem());
        clear(mc);
        IslandFit.Grid grid = grid(mc, world);
        IslandFit.Plan plan;
        IslandFit.Result fit = null;
        double px = mc.x(player), py = mc.y(player), pz = mc.z(player);
        if (at == null) {
            try {
                fit = IslandFit.detect(grid, Collections.<Long>emptySet(), template, px, py, pz);
            } catch (IllegalArgumentException | IllegalStateException unfit) {
                summary = unfit.getMessage();
                Log.info("island fit failed: " + unfit.getMessage());
                throw new IOException("Island could not be aligned: " + summary + ". Stand on the start island and retry.", unfit);
            }
        }
        if (fit != null) {
            plan = fit.plan;
            summary = fit.summary;
        } else {
            if (at == null) throw new IOException("No island alignment was found");
            int fx = at[0], fy = at[1], fz = at[2];
            plan = new IslandFit.Plan(fx - template.anchorX, fy - template.anchorY, fz - template.anchorZ, 0, 0, 0, 0);
            summary = "placed at " + fx + "," + fy + "," + fz;
        }
        extraTurns = Math.floorMod(rotation, 4);
        turn = Math.floorMod(plan.rotation + extraTurns, 4);
        IslandFit.Parts parts = new IslandFit.Parts(template);
        boolean finishVisible = parts.paired && (fit == null || fit.end != null);

        Map<String, int[]> ids = new HashMap<>();
        List<int[]> cellList = new ArrayList<>();
        List<int[]> modelList = new ArrayList<>();
        List<Object> stateList = new ArrayList<>();
        int skipped = 0;
        int[] box = {Integer.MAX_VALUE, Integer.MAX_VALUE, Integer.MAX_VALUE, Integer.MIN_VALUE, Integer.MIN_VALUE, Integer.MIN_VALUE};
        for (int i = 0; i < template.blocks.size(); i++) {
            IslandFile.Block b = template.blocks.get(i);
            boolean finish = parts.finish[i];
            if (finish && !finishVisible) {
                continue;
            }
            int[] id = ids.get(b.key);
            if (id == null) {
                try {
                    id = mc.blockByName(b.key);
                } catch (RuntimeException unknown) {
                    id = null;
                }
                if (id == null) {
                    id = new int[] {-1};
                }
                ids.put(b.key, id);
            }
            if (id[0] <= 0) {
                skipped++; // the mod's modern appearances have no 1.8.9 model
                continue;
            }
            Object state;
            try {
                state = mc.stateFor(id[0], b.meta);
            } catch (RuntimeException invalid) {
                skipped++;
                continue;
            }
            int ox = finish ? plan.finishX : 0, oy = finish ? plan.finishY : 0, oz = finish ? plan.finishZ : 0;
            int[] p = IslandFit.rotate(b.x + ox, b.z + oz, template.anchorX, template.anchorZ, turn);
            int[] cell = {plan.x + p[0], plan.y + b.y + oy, plan.z + p[1]};
            cellList.add(cell);
            modelList.add(new int[] {b.x + ox, b.y + oy, b.z + oz});
            stateList.add(state);
            box[0] = Math.min(box[0], cell[0]); box[1] = Math.min(box[1], cell[1]); box[2] = Math.min(box[2], cell[2]);
            box[3] = Math.max(box[3], cell[0]); box[4] = Math.max(box[4], cell[1]); box[5] = Math.max(box[5], cell[2]);
        }
        if (cellList.isEmpty()) {
            throw new IOException("None of this island's blocks exist in 1.8.9");
        }
        if (fit != null) {
            hide(mc, world, fit.start);
            if (fit.end != null) {
                hide(mc, world, fit.end);
            }
        }
        island = template;
        placedFile = file;
        placedWorld = world;
        cells = cellList.toArray(new int[0][]);
        states = stateList.toArray();
        modelCells = modelList.toArray(new int[0][]);
        originX = plan.x; originY = plan.y; originZ = plan.z;
        overlayAccess = mc.overlayAccess(modelCells, states);
        refreshTerrain(mc);
        bounds = box;
        dirty = true;
        drawFailed = false;
        Log.info("island '" + template.name + "' " + summary + " - origin " + plan.x + "," + plan.y + "," + plan.z + " turn " + turn
            + " (" + cells.length + " blocks drawn, " + skipped + " skipped, " + invisible.size() + " native hidden)");
        return new int[] {cells.length, skipped};
    }

    /** One more quarter turn around the same attachment point. */
    int[] rotate(Mc mc) throws IOException {
        if (placedFile == null) {
            throw new IOException("No island placed");
        }
        return place(mc, placedFile, extraTurns + 1, null);
    }

    void clear(Mc mc) {
        invisible = java.util.Collections.emptySet();
        refreshTerrain(mc);
        reset();
        nativeBounds = null;
    }

    /** The world went away: nothing to restore, just drop everything. */
    void forget() {
        reset();
        placedFile = null;
    }

    private void reset() {
        island = null;
        placedWorld = null;
        invisible = java.util.Collections.emptySet();
        overlayAccess = null;
        nativeBounds = null;
        cells = new int[0][];
        states = new Object[0];
        if (list != 0) {
            staleList = list; // deleted on the render thread
            list = 0;
        }
        drawn = false;
    }

    boolean hides(Mc mc, Object position, Object access) {
        if (access == overlayAccess || invisible.isEmpty()) return false;
        int[] p = mc.coords(position);
        return invisible.contains(IslandFit.key(p[0], p[1], p[2]));
    }

    private void hide(Mc mc, Object world, IslandFit.Mask mask) {
        java.util.Set<Long> next = new java.util.HashSet<>(invisible);
        for (IslandFit.Cell c : mask.cells) {
            if (c.id == 147 || c.id == 148 || c.id == 70 || c.id == 72) continue;
            next.add(c.key());
            if (nativeBounds == null) nativeBounds = new int[] {c.x,c.y,c.z,c.x,c.y,c.z};
            nativeBounds[0] = Math.min(nativeBounds[0],c.x); nativeBounds[1] = Math.min(nativeBounds[1],c.y); nativeBounds[2] = Math.min(nativeBounds[2],c.z);
            nativeBounds[3] = Math.max(nativeBounds[3],c.x); nativeBounds[4] = Math.max(nativeBounds[4],c.y); nativeBounds[5] = Math.max(nativeBounds[5],c.z);
        }
        invisible = java.util.Collections.unmodifiableSet(next);
    }

    private void refreshTerrain(Mc mc) {
        if (nativeBounds != null && mc.world() != null) mc.refreshTerrain(nativeBounds);
    }

    private static IslandFit.Grid grid(Mc mc, Object world) {
        Map<Long, Integer> cache = new HashMap<>();
        return (x, y, z) -> {
            if (y < 0 || y > 255) {
                return 0;
            }
            long key = IslandFit.key(x, y, z);
            Integer known = cache.get(key);
            if (known != null) {
                return known;
            }
            int id;
            try {
                id = mc.combined(mc.stateAt(world, x, y, z)) >> 4;
            } catch (RuntimeException unloaded) {
                id = 0;
            }
            cache.put(key, id);
            return id;
        };
    }

    /**
     * Keeps the map's island hidden: a server can resend chunks or blocks (a map reset), which would
     * bring the native blocks back. A slice of the hidden cells is checked every tick.
     */
    void tick(Mc mc) {
        if (island != null && mc.world() != placedWorld) forget();
    }

    // ---- drawing (world render pass, render thread) -------------------------------------------

    /** Called from the world render hook, after the translucent pass and before the hand. */
    void render(Mc mc, float partial) {
        if (staleList != 0) {
            try {
                Gl.init(mc.loader);
                Gl.deleteLists(staleList, 1);
            } catch (RuntimeException ignored) {
                // context gone
            }
            staleList = 0;
        }
        if (island == null || drawFailed || mc.world() != placedWorld) {
            drawn = false;
            return;
        }
        Object camera = mc.renderViewEntity();
        if (camera == null) {
            return;
        }
        double cx = lerp(mc.d(camera, "lastTickPosX", "P"), mc.d(camera, "posX", "s"), partial);
        double cy = lerp(mc.d(camera, "lastTickPosY", "Q"), mc.d(camera, "posY", "t"), partial);
        double cz = lerp(mc.d(camera, "lastTickPosZ", "R"), mc.d(camera, "posZ", "u"), partial);
        int[] b = bounds;
        if (cx < b[0] - 192 || cx > b[3] + 192 || cy < b[1] - 192 || cy > b[4] + 192 || cz < b[2] - 192 || cz > b[5] + 192) {
            drawn = false;
            return;
        }
        Gl.init(mc.loader);
        int arrayBuffer = Gl.getInteger(Gl.GL_ARRAY_BUFFER_BINDING);
        List<Object[]> cache = Gl.saveCache();
        Gl.pushAttrib(Gl.GL_ALL_ATTRIB_BITS);
        Gl.pushClientAttrib(Gl.GL_CLIENT_VERTEX_ARRAY_BIT);
        Gl.pushMatrix();
        boolean lit = false;
        try {
            Gl.bindArrayBuffer(0);
            Gl.activeTexture(Gl.GL_TEXTURE1);
            Gl.disable(Gl.GL_TEXTURE_2D);
            Gl.activeTexture(Gl.GL_TEXTURE0);
            Gl.bindTexture(mc.blockAtlas());
            Gl.enable(Gl.GL_TEXTURE_2D);
            Gl.enable(Gl.GL_DEPTH_TEST);
            Gl.depthMask(true);
            Gl.enable(Gl.GL_CULL_FACE);
            Gl.enable(Gl.GL_BLEND);
            Gl.blendFunc(Gl.GL_SRC_ALPHA, Gl.GL_ONE_MINUS_SRC_ALPHA);
            Gl.enable(Gl.GL_ALPHA_TEST);
            Gl.alphaFunc(Gl.GL_GREATER, 0.1f);
            Gl.enable(Gl.GL_RESCALE_NORMAL);
            Gl.color(1, 1, 1, 1);
            Gl.disable(Gl.GL_LIGHTING);
            Gl.translate(-cx + originX + island.anchorX, -cy + originY, -cz + originZ + island.anchorZ);
            Gl.rotate(-turn * 90, 0, 1, 0);
            Gl.translate(-island.anchorX, 0, -island.anchorZ);
            if (dirty || list == 0) {
                compile(mc);
            }
            Gl.callList(list);
            java.util.List<Integer> glass = new java.util.ArrayList<>();
            for (int i = 0; i < states.length; i++) if (translucent(mc.combined(states[i]) >> 4)) glass.add(i);
            final double viewX=cx, viewY=cy, viewZ=cz;
            glass.sort((a,b2) -> Double.compare(distance(cells[b2],viewX,viewY,viewZ), distance(cells[a],viewX,viewY,viewZ)));
            Gl.depthMask(false);
            Gl.disable(Gl.GL_CULL_FACE);
            mc.renderOverlayBatch(overlayAccess, modelCells, states, glass);
            Gl.depthMask(true);
            drawn = true;
        } catch (RuntimeException failed) {
            drawFailed = true;
            drawn = false;
            Log.warn("island overlay cannot be drawn", failed);
            Plugin.notify("§cIsland overlay cannot be drawn on this client - see the plugin log.");
        } finally {
            if (lit) {
                try {
                    mc.itemLighting(false);
                } catch (RuntimeException ignored) {
                    // restored by popAttrib anyway
                }
            }
            Gl.popMatrix();
            Gl.popClientAttrib();
            Gl.popAttrib();
            Gl.restoreCache(cache);
            Gl.bindArrayBuffer(arrayBuffer);
        }
    }

    private void compile(Mc mc) {
        if (list == 0) {
            list = Gl.genLists(1);
            if (list == 0) {
                throw new IllegalStateException("no display list available");
            }
        }
        dirty = false;
        Gl.newList(list);
        try {
            java.util.List<Integer> opaque = new java.util.ArrayList<>();
            for (int i = 0; i < states.length; i++) if (!translucent(mc.combined(states[i]) >> 4)) opaque.add(i);
            mc.renderOverlayBatch(overlayAccess, modelCells, states, opaque);
        } finally { Gl.endList(); }
    }

    private static boolean translucent(int id) {
        return id == 20 || id == 95 || id == 102 || id == 160 || id == 79 || id == 174 || id == 8 || id == 9;
    }
    private static double distance(int[] c, double x, double y, double z) {
        return (c[0]+.5-x)*(c[0]+.5-x)+(c[1]+.5-y)*(c[1]+.5-y)+(c[2]+.5-z)*(c[2]+.5-z);
    }

    private static double lerp(double from, double to, float t) {
        return from + (to - from) * t;
    }

    // ---- saving the scenery around the player -------------------------------------------------

    /**
     * Saves the scenery around the player as a new island: a box {@code radius} blocks out, from 10
     * below the feet to 4 above, with the attachment point where the player stands.
     */
    Path capture(Mc mc, String name, int radius) throws IOException {
        Object world = mc.world();
        Object player = mc.player();
        if (world == null || player == null) {
            throw new IOException("Join a world first");
        }
        int r = Math.max(1, Math.min(48, radius));
        int fx = (int) Math.floor(mc.x(player)), fy = (int) Math.floor(mc.y(player) + 1.0E-3), fz = (int) Math.floor(mc.z(player));
        int low = Math.max(0, fy - 10), high = Math.min(255, fy + 4);
        int ox = fx - r, oz = fz - r;
        List<IslandFile.Block> blocks = new ArrayList<>();
        Map<Integer, String> names = new HashMap<>();
        for (int x = fx - r; x <= fx + r; x++) {
            for (int z = fz - r; z <= fz + r; z++) {
                for (int y = low; y <= high; y++) {
                    int state = originalState(x, y, z, mc.combined(mc.stateAt(world, x, y, z)));
                    if (state == 0) {
                        continue;
                    }
                    int id = state >> 4;
                    String key = names.get(id);
                    if (key == null) {
                        key = mc.blockName(id);
                        names.put(id, key == null ? "" : key);
                    }
                    if (key == null || key.isEmpty()) {
                        continue;
                    }
                    blocks.add(new IslandFile.Block(x - ox, y - low, z - oz, key, state & 15, -1));
                }
            }
        }
        if (blocks.isEmpty()) {
            throw new IOException("No blocks around you to save");
        }
        IslandFile island = new IslandFile(name, 2 * r + 1, high - low + 1, 2 * r + 1, ox, low, oz, r, fy - low, r, false, blocks);
        Path target = Store.unique(Store.islands(), name, ".btisland");
        island.write(target);
        Log.info("island saved: " + target.getFileName() + " (" + blocks.size() + " blocks)");
        return target;
    }
}
