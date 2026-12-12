package com.bridger.replays;

import java.util.LinkedHashMap;
import java.util.Map;

/**
 * Client-side block changes that can be undone.
 *
 * <p>Replays and islands only ever change the client's copy of the world ({@code WorldClient}); the
 * server is never told. Every first change to a position remembers what was there, so
 * {@link #restore} puts the world back exactly, and a world switch simply drops the ledger (the
 * changed world no longer exists).
 */
final class BlockEdits {
    /**
     * Bumped on every client-side edit (island placed or cleared, replay blocks applied or restored).
     * The recorder watches it so that blocks the plugin puts in the world are never taken for the
     * player's placements.
     */
    static volatile int generation;
    private final Map<Long, int[]> original = new LinkedHashMap<>();
    private Object world;
    private int failed;

    boolean active() {
        return !original.isEmpty();
    }

    int size() {
        return original.size();
    }

    int failedAndReset() {
        int n = failed;
        failed = 0;
        return n;
    }

    /** Sets {@code id:meta} at a position, remembering the original state the first time. */
    void set(Mc mc, Object world, int x, int y, int z, int id, int meta) {
        generation++;
        if (y < 0 || y > 255) {
            return;
        }
        if (this.world != world) {
            original.clear();
            this.world = world;
        }
        long key = ReplayFile.Block.key(x, y, z);
        int current = mc.combined(mc.stateAt(world, x, y, z));
        int wanted = id << 4 | meta;
        if (current == wanted) {
            return;
        }
        if (!original.containsKey(key)) {
            original.put(key, new int[] {x, y, z, current});
        }
        if (!mc.setState(world, x, y, z, mc.stateFor(id, meta))) {
            failed++;
        }
    }

    /** Puts back what was there before; positions this ledger never touched are left alone. */
    void restore(Mc mc) {
        generation++;
        Object current = mc.world();
        if (current != null && current == world) {
            for (int[] entry : original.values()) {
                try {
                    mc.setState(world, entry[0], entry[1], entry[2], mc.stateFor(entry[3] >> 4, entry[3] & 15));
                } catch (RuntimeException skipped) {
                    // unloaded chunk; nothing to restore
                }
            }
        }
        original.clear();
        world = null;
    }

    /** {x, y, z, original combined state} if this ledger changed the position, else null. */
    int[] original(int x, int y, int z) {
        return original.isEmpty() ? null : original.get(ReplayFile.Block.key(x, y, z));
    }

    /**
     * The server put something else at a position this ledger changed (a resent chunk, a map reset):
     * that becomes the state to restore, and the edit is applied again. Deliberately not counted in
     * {@link #generation}: replacing one non-air block by another is never taken for a placement.
     */
    void reapply(Mc mc, Object world, int x, int y, int z, int id, int meta, int now) {
        if (world != this.world || y < 0 || y > 255) {
            return;
        }
        int[] entry = original.get(ReplayFile.Block.key(x, y, z));
        if (entry == null) {
            return;
        }
        entry[3] = now;
        mc.setState(world, x, y, z, mc.stateFor(id, meta));
    }

    /** Restores a single position if this ledger changed it. */
    void restoreOne(Mc mc, int x, int y, int z) {
        generation++;
        int[] entry = original.remove(ReplayFile.Block.key(x, y, z));
        if (entry != null && mc.world() == world) {
            mc.setState(world, x, y, z, mc.stateFor(entry[3] >> 4, entry[3] & 15));
        }
    }

    void forget() {
        original.clear();
        world = null;
    }
}
