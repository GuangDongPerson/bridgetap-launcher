package com.bridger.replays;

import java.io.IOException;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;

/**
 * Custom islands: BridgeTap {@code .btisland} scenery placed into the client's world.
 *
 * <p>Placement is client-side only, like the mod's scenery: it changes what you see and stand on
 * locally, never the server's world. The island's attachment point (the spot where the bridge
 * starts) goes under the player's feet; {@code rotation} turns it in quarter turns around that point.
 * {@link #clear} puts back every block it replaced.
 */
final class Islands {
    private final BlockEdits edits = new BlockEdits();
    private String placedName;
    private Path placedFile;
    private int placedRotation;
    private int[] placedAt;

    boolean active() {
        return edits.active();
    }

    String placedName() {
        return placedName;
    }

    /** Returns {placed, skipped}. */
    int[] place(Mc mc, Path file, int rotation, int[] at) throws IOException {
        IslandFile island = IslandFile.read(file);
        Object world = mc.world();
        Object player = mc.player();
        if (world == null || player == null) {
            throw new IOException("Join a world first");
        }
        clear(mc);
        int fx = at != null ? at[0] : (int) Math.floor(mc.x(player));
        int fy = at != null ? at[1] : (int) Math.floor(mc.y(player) + 1.0E-3);
        int fz = at != null ? at[2] : (int) Math.floor(mc.z(player));
        int r = ((rotation % 4) + 4) % 4;
        Map<String, Integer> ids = new HashMap<>();
        int placed = 0, skipped = 0;
        for (IslandFile.Block b : island.blocks) {
            Integer id = ids.get(b.key);
            if (id == null) {
                int[] found = null;
                try {
                    found = mc.blockByName(b.key);
                } catch (RuntimeException unknown) {
                    // not a 1.8.9 block (the mod's modern appearances are cosmetic only)
                }
                id = found == null ? -1 : found[0];
                ids.put(b.key, id);
            }
            if (id <= 0) {
                skipped++;
                continue;
            }
            int rx = b.x - island.anchorX, rz = b.z - island.anchorZ, tx, tz;
            switch (r) {
                case 1: tx = -rz; tz = rx; break;
                case 2: tx = -rx; tz = -rz; break;
                case 3: tx = rz; tz = -rx; break;
                default: tx = rx; tz = rz; break;
            }
            int y = fy - island.anchorY + b.y;
            try {
                edits.set(mc, world, fx + tx, y, fz + tz, id, b.meta);
                placed++;
            } catch (RuntimeException failed) {
                skipped++;
            }
        }
        skipped += edits.failedAndReset();
        placedName = island.name;
        placedFile = file;
        placedRotation = r;
        placedAt = new int[] {fx, fy, fz};
        Log.info("island '" + island.name + "' placed at " + fx + "," + fy + "," + fz + " rot " + r + " (" + placed + " blocks, " + skipped + " skipped)");
        return new int[] {placed, skipped};
    }

    /** Turns the placed island a quarter turn around the same point. */
    int[] rotate(Mc mc) throws IOException {
        if (placedFile == null) {
            throw new IOException("No island placed");
        }
        return place(mc, placedFile, placedRotation + 1, placedAt);
    }

    void clear(Mc mc) {
        edits.restore(mc);
        placedName = null;
    }

    void forget() {
        edits.forget();
        placedName = null;
        placedFile = null;
    }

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
                    int state = mc.combined(mc.stateAt(world, x, y, z));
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
