package com.bridger.replays;

import java.util.ArrayDeque;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.Collection;
import java.util.Collections;
import java.util.Deque;
import java.util.HashMap;
import java.util.HashSet;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import java.util.Set;
import java.util.TreeMap;
import java.util.TreeSet;

/**
 * Where a custom island goes: a port of the BridgeTap mod's automatic fit ({@code IslandAutoFit},
 * {@code IslandAutoPlacement}, {@code IslandPlatformDeck}, {@code IslandAutoDetector},
 * {@code IslandBridgeRow}, {@code IslandParts}, {@code IslandRotation}).
 *
 * <p>The native start island is flood-filled from the block under the player, its walkable deck is
 * measured, the bridge lane is searched for the finish (gold/iron plates), and the template's own
 * deck edges are lined up with the native ones: the start lip on the start lip, the finish lip on
 * the finish lip, turned so its bridge axis matches the lane. The result is the same placement the
 * mod computes, which is why a copied island sits exactly on the map's islands.
 */
final class IslandFit {
    private IslandFit() {}

    interface Grid {
        int block(int x, int y, int z);
    }

    static final class Point {
        final int x, y, z;

        Point(int x, int y, int z) {
            this.x = x; this.y = y; this.z = z;
        }
    }

    static final class Cell {
        final int x, y, z, id;

        Cell(int x, int y, int z, int id) {
            this.x = x; this.y = y; this.z = z; this.id = id;
        }

        long key() {
            return IslandFit.key(x, y, z);
        }
    }

    /** A native island: its cells, flood-filled from one seed. */
    static final class Mask {
        final List<Cell> cells;
        final Set<Long> blocks = new HashSet<>();
        final int surface;
        int minX = Integer.MAX_VALUE, minY = Integer.MAX_VALUE, minZ = Integer.MAX_VALUE;
        int maxX = Integer.MIN_VALUE, maxY = Integer.MIN_VALUE, maxZ = Integer.MIN_VALUE;

        Mask(List<Cell> cells, int surface) {
            this.cells = cells;
            this.surface = surface;
            for (Cell c : cells) {
                blocks.add(c.key());
                minX = Math.min(minX, c.x); minY = Math.min(minY, c.y); minZ = Math.min(minZ, c.z);
                maxX = Math.max(maxX, c.x); maxY = Math.max(maxY, c.y); maxZ = Math.max(maxZ, c.z);
            }
        }

        boolean empty() {
            return cells.isEmpty();
        }
    }

    static final class Plan {
        final int x, y, z, rotation, finishX, finishY, finishZ;

        Plan(int x, int y, int z, int rotation, int fx, int fy, int fz) {
            this.x = x; this.y = y; this.z = z; this.rotation = rotation;
            finishX = fx; finishY = fy; finishZ = fz;
        }
    }

    static final class Result {
        final Plan plan;
        final Mask start, end;
        final String summary;

        Result(Plan plan, Mask start, Mask end, String summary) {
            this.plan = plan; this.start = start; this.end = end; this.summary = summary;
        }
    }

    static long key(int x, int y, int z) {
        return ((long) x & 0x3FFFFFF) << 38 | ((long) z & 0x3FFFFFF) << 12 | (y & 4095L);
    }

    private static long column(int x, int z) {
        return ((long) x << 32) ^ (z & 0xffffffffL);
    }

    // ---- block classes (1.8 ids) ------------------------------------------------------------

    /** Walkable full floor, the mod's {@code BridgeGeometry.surface}. */
    static boolean surface(int id) {
        switch (id) {
            case 0: case 6: case 8: case 9: case 10: case 11: case 26: case 27: case 28: case 30: case 31: case 32:
            case 37: case 38: case 39: case 40: case 50: case 51: case 53: case 54: case 55: case 59: case 63: case 64:
            case 65: case 66: case 67: case 68: case 69: case 70: case 71: case 72: case 75: case 76: case 77: case 78:
            case 81: case 83: case 85: case 90: case 92: case 93: case 94: case 96: case 101: case 102: case 104:
            case 105: case 106: case 107: case 108: case 109: case 111: case 113: case 114: case 115: case 116:
            case 117: case 118: case 119: case 120: case 127: case 128: case 130: case 131: case 132: case 134:
            case 135: case 136: case 139: case 140: case 141: case 142: case 143: case 144: case 145: case 146:
            case 147: case 148: case 149: case 150: case 151: case 154: case 156: case 157: case 160: case 163:
            case 164: case 167: case 171: case 175: case 176: case 177: case 178: case 180: case 183: case 184:
            case 185: case 186: case 187: case 188: case 189: case 190: case 191: case 192: case 193: case 194:
            case 195: case 196: case 197:
                return false;
            default:
                return id > 0 && id <= 197;
        }
    }

    /** Part of an island for the flood fill: any block drawn as a model (not air, liquid, chests, signs). */
    static boolean scenery(int id) {
        switch (id) {
            case 0: case 8: case 9: case 10: case 11: case 34: case 36: case 51: case 54: case 63: case 68: case 90:
            case 119: case 130: case 146: case 166: case 176: case 177:
                return false;
            default:
                return id > 0 && id <= 197;
        }
    }

    private static boolean plate(int id) {
        return id == 147 || id == 148;
    }

    // ---- native islands ----------------------------------------------------------------------

    /** The island nearest to a point, flood-filled; {@code strict} keeps the seed search tight. */
    static Mask capture(Grid g, Set<Long> excluded, int px, int py, int pz, boolean strict) {
        Cell seed = null;
        double score = Double.MAX_VALUE;
        int radius = strict ? 4 : 12, depth = strict ? 6 : 24;
        for (int dx = -radius; dx <= radius; dx++) {
            for (int dz = -radius; dz <= radius; dz++) {
                for (int dy = -depth; dy <= 3; dy++) {
                    Cell b = cell(g, excluded, px + dx, py + dy, pz + dz);
                    if (b == null) {
                        continue;
                    }
                    double distance = dx * dx + dz * dz + dy * dy * 1.5;
                    if (distance < score) {
                        score = distance;
                        seed = b;
                    }
                }
            }
        }
        if (seed == null) {
            return new Mask(Collections.<Cell>emptyList(), 0);
        }
        List<Cell> result = new ArrayList<>();
        Deque<Cell> pending = new ArrayDeque<>();
        Set<Long> seen = new HashSet<>();
        pending.add(seed);
        seen.add(seed.key());
        int[][] directions = {{1, 0, 0}, {-1, 0, 0}, {0, 1, 0}, {0, -1, 0}, {0, 0, 1}, {0, 0, -1}};
        while (!pending.isEmpty() && result.size() < IslandFile.MAX_BLOCKS) {
            Cell b = pending.removeFirst();
            result.add(b);
            for (int[] d : directions) {
                int x = b.x + d[0], y = b.y + d[1], z = b.z + d[2];
                if (Math.abs(x - seed.x) > 32 || Math.abs(z - seed.z) > 32 || Math.abs(y - seed.y) > 40) {
                    continue;
                }
                if (!seen.add(key(x, y, z))) {
                    continue;
                }
                Cell next = cell(g, excluded, x, y, z);
                if (next != null) {
                    pending.add(next);
                }
            }
        }
        return new Mask(result, seed.y + 1);
    }

    private static Cell cell(Grid g, Set<Long> excluded, int x, int y, int z) {
        if (y < 0 || y > 255 || excluded.contains(key(x, y, z))) {
            return null;
        }
        int id = g.block(x, y, z);
        return scenery(id) ? new Cell(x, y, z, id) : null;
    }

    private static boolean finish(Mask mask) {
        for (Cell c : mask.cells) {
            if (plate(c.id)) {
                return true;
            }
        }
        return false;
    }

    private static boolean overlaps(Mask a, Mask b) {
        for (long k : a.blocks) {
            if (b.blocks.contains(k)) {
                return true;
            }
        }
        return false;
    }

    // ---- native deck ------------------------------------------------------------------------

    /** The broad floor plane beneath the feet; decorations must not move its centre or height. */
    static final class Deck {
        final int surface, centerX, centerZ, minX, maxX, minZ, maxZ;
        private final List<Cell> floor;

        private Deck(List<Cell> floor, int surface, int cx, int cz) {
            this.floor = floor;
            this.surface = surface;
            int best = Integer.MAX_VALUE;
            Cell nearest = null;
            for (Cell b : floor) {
                int d = Math.abs(b.x - cx) + Math.abs(b.z - cz);
                if (d < best || d == best && (nearest == null || b.x < nearest.x || b.x == nearest.x && b.z < nearest.z)) {
                    best = d;
                    nearest = b;
                }
            }
            centerX = nearest.x;
            centerZ = nearest.z;
            int ax = Integer.MAX_VALUE, bx = Integer.MIN_VALUE, az = Integer.MAX_VALUE, bz = Integer.MIN_VALUE;
            for (Cell b : floor) {
                if (b.z == centerZ) {
                    ax = Math.min(ax, b.x);
                    bx = Math.max(bx, b.x);
                }
                if (b.x == centerX) {
                    az = Math.min(az, b.z);
                    bz = Math.max(bz, b.z);
                }
            }
            minX = ax; maxX = bx; minZ = az; maxZ = bz;
        }

        int[] outward(double x, double z) {
            double best = Double.MAX_VALUE;
            int[] result = {0, 1};
            for (int[] d : new int[][] {{0, 1}, {0, -1}, {1, 0}, {-1, 0}}) {
                try {
                    Point p = edge(d[0], d[1], d[0] != 0 ? centerZ : centerX);
                    double distance = Math.abs(x - (p.x + .5)) + Math.abs(z - (p.z + .5));
                    if (distance < best) {
                        best = distance;
                        result = d;
                    }
                } catch (IllegalArgumentException unsupported) {
                    // no edge that way
                }
            }
            return result;
        }

        Deck recenter(int x, int z) {
            return new Deck(floor, surface, x, z);
        }

        Point edge(int dx, int dz, int row) {
            Set<Long> occupied = new HashSet<>();
            for (Cell b : floor) {
                occupied.add(column(b.x, b.z));
            }
            Cell best = null;
            for (Cell b : floor) {
                if ((dx != 0 ? b.z : b.x) != row) {
                    continue;
                }
                boolean wide = true;
                for (int a = -1; a <= 1; a++) {
                    for (int depth = 0; depth < 2; depth++) {
                        if (!occupied.contains(column(b.x - dx * depth - dz * a, b.z - dz * depth + dx * a))) {
                            wide = false;
                        }
                    }
                }
                if (wide && (best == null || b.x * dx + b.z * dz > best.x * dx + best.z * dz)) {
                    best = b;
                }
            }
            if (best == null) {
                throw new IllegalArgumentException("Bridge row is outside the platform deck");
            }
            int x = best.x, z = best.z;
            // bridging starts from the tip: follow a narrow nose that continues the row
            while (occupied.contains(column(x + dx, z + dz))) {
                x += dx;
                z += dz;
            }
            return new Point(x, surface, z);
        }

        static Deck find(Grid grid, Collection<Cell> cells, double feet, int referenceX, int referenceZ) {
            Map<Integer, List<Cell>> layers = new TreeMap<>();
            Map<Integer, Integer> exposed = new HashMap<>();
            Map<Integer, Integer> plates = new TreeMap<>();
            for (Cell b : cells) {
                int id = grid.block(b.x, b.y, b.z);
                if (plate(id)) {
                    plates.merge(b.y, 1, Integer::sum);
                }
                if (!surface(id)) {
                    continue;
                }
                layers.computeIfAbsent(b.y, k -> new ArrayList<>()).add(b);
                if (!surface(grid.block(b.x, b.y + 1, b.z))) {
                    exposed.merge(b.y, 1, Integer::sum);
                }
            }
            int standing = (int) Math.floor(feet - 1e-3);
            int level = Integer.MIN_VALUE;
            double score = Double.MAX_VALUE;
            for (Map.Entry<Integer, List<Cell>> e : layers.entrySet()) {
                if (exposed.getOrDefault(e.getKey(), 0) > 0 && broad(e.getValue())) {
                    int horizontal = Integer.MAX_VALUE;
                    for (Cell b : e.getValue()) {
                        horizontal = Math.min(horizontal, Math.abs(b.x - referenceX) + Math.abs(b.z - referenceZ));
                    }
                    double d = Math.abs(e.getKey() - standing) + horizontal * 4;
                    if (d < score) {
                        score = d;
                        level = e.getKey();
                    }
                }
            }
            for (Map.Entry<Integer, List<Cell>> e : layers.entrySet()) {
                if (e.getKey() == standing && surface(grid.block(referenceX, e.getKey(), referenceZ))
                    && !surface(grid.block(referenceX, e.getKey() + 1, referenceZ)) && broad(e.getValue())) {
                    level = e.getKey();
                    break;
                }
            }
            int plateCount = 0;
            for (Map.Entry<Integer, Integer> plate : plates.entrySet()) {
                if (layers.containsKey(plate.getKey() - 1) && plate.getValue() > plateCount) {
                    level = plate.getKey() - 1;
                    plateCount = plate.getValue();
                }
            }
            if (level == Integer.MIN_VALUE) {
                throw new IllegalArgumentException("Platform floor not found");
            }
            List<Cell> floor = layers.get(level);
            List<Integer> xs = new ArrayList<>(), zs = new ArrayList<>();
            for (Cell b : floor) {
                xs.add(b.x);
                zs.add(b.z);
            }
            Collections.sort(xs);
            Collections.sort(zs);
            return new Deck(floor, level + 1, xs.get((xs.size() - 1) / 2), zs.get((zs.size() - 1) / 2));
        }

        private static boolean broad(List<Cell> cells) {
            Set<Long> occupied = new HashSet<>();
            for (Cell b : cells) {
                occupied.add(column(b.x, b.z));
            }
            for (Cell b : cells) {
                for (int turn = 0; turn < 2; turn++) {
                    boolean complete = true;
                    for (int x = 0; x < 3 && complete; x++) {
                        for (int z = 0; z < 2; z++) {
                            if (!occupied.contains(column(b.x + (turn == 0 ? x : z), b.z + (turn == 0 ? z : x)))) {
                                complete = false;
                                break;
                            }
                        }
                    }
                    if (complete) {
                        return true;
                    }
                }
            }
            return false;
        }
    }

    // ---- lane search -------------------------------------------------------------------------

    private static boolean floor(Grid g, int x, int y, int z) {
        return y >= 0 && y < 255 && surface(g.block(x, y, z)) && !surface(g.block(x, y + 1, z));
    }

    /** Start and finish lips of the lane leaving a deck, or null when no finish plate is found. */
    private static Point[] route(Grid g, Deck deck, int preferredX, int preferredZ, boolean strict) {
        Point[] best = null;
        double bestScore = -Double.MAX_VALUE, second = -Double.MAX_VALUE;
        for (int[] d : new int[][] {{1, 0}, {-1, 0}, {0, 1}, {0, -1}}) {
            int dx = d[0], dz = d[1];
            if (strict && (preferredX != 0 || preferredZ != 0) && (dx != preferredX || dz != preferredZ)) {
                continue;
            }
            int sx = dx > 0 ? deck.maxX : dx < 0 ? deck.minX : deck.centerX;
            int sz = dz > 0 ? deck.maxZ : dz < 0 ? deck.minZ : deck.centerZ;
            if (!floor(g, sx, deck.surface - 1, sz)) {
                continue;
            }
            Point[] candidate = null;
            int distance = 0;
            double candidateScore = -Double.MAX_VALUE;
            for (int n = 5; n <= 160; n++) {
                for (int y = Math.min(254, deck.surface + 15); y >= Math.max(0, deck.surface - 9); y--) {
                    int ex = sx + dx * n, ez = sz + dz * n;
                    boolean wide = true;
                    for (int across = -1; across <= 1 && wide; across++) {
                        for (int depth = 0; depth < 2; depth++) {
                            if (!floor(g, ex - dz * across + dx * depth, y, ez + dx * across + dz * depth)) {
                                wide = false;
                                break;
                            }
                        }
                    }
                    if (!wide) {
                        continue;
                    }
                    boolean plate = false;
                    for (int depth = 0; depth <= 12 && !plate; depth++) {
                        if (!floor(g, ex + dx * depth, y, ez + dz * depth)) {
                            break;
                        }
                        for (int across = -3; across <= 3; across++) {
                            if (plate(g.block(ex + dx * depth - dz * across, y + 1, ez + dz * depth + dx * across))) {
                                plate = true;
                                break;
                            }
                        }
                    }
                    if (!plate) {
                        continue;
                    }
                    double score = 10000 - n - Math.abs(y + 1 - deck.surface) * .01;
                    if (score > candidateScore) {
                        candidateScore = score;
                        candidate = new Point[] {new Point(sx, deck.surface, sz), new Point(ex, y + 1, ez)};
                        distance = n;
                    }
                }
            }
            if (candidate != null) {
                double score = 10000 + (dx == preferredX && dz == preferredZ ? .25 : 0) - distance;
                if (score > bestScore) {
                    second = bestScore;
                    bestScore = score;
                    best = candidate;
                } else {
                    second = Math.max(second, score);
                }
            }
        }
        return best != null && bestScore - second > .1 ? best : null;
    }

    private static int bridgeRow(Deck start, Deck finish, Collection<Cell> finishCells, Grid grid, int dx, int dz) {
        List<Integer> plates = new ArrayList<>();
        for (Cell b : finishCells) {
            if (b.y == finish.surface && plate(grid.block(b.x, b.y, b.z))) {
                plates.add(dx != 0 ? b.z : b.x);
            }
        }
        Collections.sort(plates);
        int target = !plates.isEmpty() ? plates.get((plates.size() - 1) / 2) : dx != 0 ? start.centerZ : start.centerX;
        for (int distance = 0; distance <= 3; distance++) {
            for (int sign : new int[] {-1, 1}) {
                if (distance == 0 && sign == 1) {
                    continue;
                }
                int row = target + distance * sign;
                try {
                    start.edge(dx, dz, row);
                    finish.edge(-dx, -dz, row);
                    return row;
                } catch (IllegalArgumentException outside) {
                    // try the next row
                }
            }
        }
        throw new IllegalArgumentException("Bridge row is ambiguous");
    }

    // ---- the template's side -----------------------------------------------------------------

    static int[] rotate(int x, int z, int anchorX, int anchorZ, int turns) {
        int dx = x - anchorX, dz = z - anchorZ;
        for (int i = 0; i < Math.floorMod(turns, 4); i++) {
            int next = -dz;
            dz = dx;
            dx = next;
        }
        return new int[] {anchorX + dx, anchorZ + dz};
    }

    /** Splits a paired island (start + finish in one file) at its empty bridge corridor. */
    static final class Parts {
        final boolean[] finish;
        final int axis, direction;
        final boolean paired;

        Parts(IslandFile t) {
            finish = new boolean[t.blocks.size()];
            int best = 0, cut = -1, chosen = 0;
            for (int a = 0; a < 2; a++) {
                boolean[] occupied = new boolean[a == 0 ? t.width : t.depth];
                for (IslandFile.Block b : t.blocks) {
                    occupied[a == 0 ? b.x : b.z] = true;
                }
                int previous = -1;
                for (int p = 0; p < occupied.length; p++) {
                    if (occupied[p]) {
                        if (previous >= 0 && p - previous - 1 > best) {
                            best = p - previous - 1;
                            cut = previous;
                            chosen = a;
                        }
                        previous = p;
                    }
                }
            }
            boolean taggedStart = false, taggedFinish = false;
            double sx = 0, sz = 0, ex = 0, ez = 0;
            int sc = 0, ec = 0;
            for (IslandFile.Block b : t.blocks) {
                if (b.part == 0) {
                    taggedStart = true; sx += b.x; sz += b.z; sc++;
                }
                if (b.part == 1) {
                    taggedFinish = true; ex += b.x; ez += b.z; ec++;
                }
            }
            boolean explicit = taggedStart && taggedFinish;
            int lower = 0, upper = 0;
            if (cut >= 0) {
                for (IslandFile.Block b : t.blocks) {
                    if ((chosen == 0 ? b.x : b.z) <= cut) {
                        lower++;
                    } else {
                        upper++;
                    }
                }
            }
            boolean inferred = best >= 4 && Math.min(lower, upper) >= Math.max(16, t.blocks.size() * .15);
            boolean fallbackSplit = true;
            if (explicit) {
                chosen = Math.abs(ex / ec - sx / sc) >= Math.abs(ez / ec - sz / sc) ? 0 : 1;
                cut = 0;
            } else if (t.bothIslands && cut < 0) {
                int minX = Integer.MAX_VALUE, minZ = Integer.MAX_VALUE, maxX = Integer.MIN_VALUE, maxZ = Integer.MIN_VALUE;
                for (IslandFile.Block b : t.blocks) {
                    minX = Math.min(minX, b.x); maxX = Math.max(maxX, b.x);
                    minZ = Math.min(minZ, b.z); maxZ = Math.max(maxZ, b.z);
                }
                chosen = maxX - minX >= maxZ - minZ ? 0 : 1;
                int min = chosen == 0 ? minX : minZ, max = chosen == 0 ? maxX : maxZ;
                cut = (min + max) / 2;
                fallbackSplit = min < max;
            }
            long nearLower = Long.MAX_VALUE, nearUpper = Long.MAX_VALUE;
            for (IslandFile.Block b : t.blocks) {
                long dx = b.x - t.anchorX, dz = b.z - t.anchorZ, distance = dx * dx + dz * dz;
                if ((chosen == 0 ? b.x : b.z) <= cut) {
                    nearLower = Math.min(nearLower, distance);
                } else {
                    nearUpper = Math.min(nearUpper, distance);
                }
            }
            axis = chosen;
            direction = explicit ? ((axis == 0 ? ex / ec - sx / sc : ez / ec - sz / sc) >= 0 ? 1 : -1) : nearLower <= nearUpper ? 1 : -1;
            paired = explicit || (t.bothIslands || inferred) && cut >= 0 && fallbackSplit;
            for (int i = 0; i < finish.length; i++) {
                IslandFile.Block b = t.blocks.get(i);
                finish[i] = explicit ? b.part == 1 : paired && ((axis == 0 ? b.x : b.z) > cut) == (direction > 0);
            }
        }
    }

    private static final Set<String> NOT_FLOOR = new HashSet<>(Arrays.asList(
        "air", "sapling", "flowing_water", "water", "flowing_lava", "lava", "bed", "golden_rail", "detector_rail", "web",
        "tallgrass", "deadbush", "yellow_flower", "red_flower", "brown_mushroom", "red_mushroom", "torch", "fire",
        "oak_stairs", "chest", "redstone_wire", "wheat", "standing_sign", "wooden_door", "ladder", "rail", "stone_stairs",
        "wall_sign", "lever", "stone_pressure_plate", "iron_door", "wooden_pressure_plate", "unlit_redstone_torch",
        "redstone_torch", "stone_button", "snow_layer", "cactus", "reeds", "fence", "portal", "cake", "unpowered_repeater",
        "powered_repeater", "trapdoor", "iron_bars", "glass_pane", "pumpkin_stem", "melon_stem", "vine", "fence_gate",
        "brick_stairs", "stone_brick_stairs", "waterlily", "nether_brick_fence", "nether_brick_stairs", "nether_wart",
        "enchanting_table", "brewing_stand", "cauldron", "end_portal", "end_portal_frame", "cocoa", "sandstone_stairs",
        "ender_chest", "tripwire_hook", "tripwire", "spruce_stairs", "birch_stairs", "jungle_stairs", "cobblestone_wall",
        "flower_pot", "carrots", "potatoes", "wooden_button", "skull", "anvil", "trapped_chest",
        "light_weighted_pressure_plate", "heavy_weighted_pressure_plate", "unpowered_comparator", "powered_comparator",
        "daylight_detector", "hopper", "quartz_stairs", "activator_rail", "stained_glass_pane", "acacia_stairs",
        "dark_oak_stairs", "iron_trapdoor", "carpet", "double_plant", "standing_banner", "wall_banner",
        "daylight_detector_inverted", "red_sandstone_stairs", "spruce_fence_gate", "birch_fence_gate", "jungle_fence_gate",
        "dark_oak_fence_gate", "acacia_fence_gate", "spruce_fence", "birch_fence", "jungle_fence", "dark_oak_fence",
        "acacia_fence", "spruce_door", "birch_door", "jungle_door", "acacia_door", "dark_oak_door"));

    private static boolean floorBlock(IslandFile.Block b) {
        String name = b.key.startsWith("minecraft:") ? b.key.substring(10) : b.key;
        if (NOT_FLOOR.contains(name)) {
            return false;
        }
        return !(name.endsWith("_stairs") || name.endsWith("_fence") || name.endsWith("_fence_gate") || name.endsWith("_door")
            || name.endsWith("_trapdoor") || name.endsWith("_pane") || name.endsWith("_wall") || name.endsWith("_button")
            || name.endsWith("pressure_plate") || name.endsWith("_carpet") || name.endsWith("_sign") || name.endsWith("_banner")
            || name.endsWith("_torch") || name.endsWith("_sapling") || name.endsWith("_rail"));
    }

    private static boolean plateKey(String key) {
        return key.equals("minecraft:light_weighted_pressure_plate") || key.equals("minecraft:heavy_weighted_pressure_plate");
    }

    private static boolean broadTemplate(List<IslandFile.Block> cells) {
        Set<Long> occupied = new HashSet<>();
        for (IslandFile.Block b : cells) {
            occupied.add(column(b.x, b.z));
        }
        for (IslandFile.Block b : cells) {
            for (int turn = 0; turn < 2; turn++) {
                boolean complete = true;
                for (int x = 0; x < 3 && complete; x++) {
                    for (int z = 0; z < 2; z++) {
                        if (!occupied.contains(column(b.x + (turn == 0 ? x : z), b.z + (turn == 0 ? z : x)))) {
                            complete = false;
                            break;
                        }
                    }
                }
                if (complete) {
                    return true;
                }
            }
        }
        return false;
    }

    /** The template's walkable deck box {minX, level, minZ, maxX, level + 1, maxZ} for one group. */
    static int[] deck(IslandFile t, Parts parts, int group) {
        Set<Integer> occupied = new HashSet<>();
        for (int i = 0; i < t.blocks.size(); i++) {
            IslandFile.Block b = t.blocks.get(i);
            if ((parts.finish[i] ? 1 : 0) == group && floorBlock(b)) {
                occupied.add((b.x * 512 + b.z) * 256 + b.y);
            }
        }
        int[] counts = new int[256];
        for (int i = 0; i < t.blocks.size(); i++) {
            IslandFile.Block b = t.blocks.get(i);
            if ((parts.finish[i] ? 1 : 0) == group && floorBlock(b) && (b.y == 255 || !occupied.contains((b.x * 512 + b.z) * 256 + b.y + 1))) {
                counts[b.y]++;
            }
        }
        int level = 0;
        for (int i = 1; i < 256; i++) {
            if (counts[i] > counts[level]) {
                level = i;
            }
        }
        if (group == 1) {
            int[] plates = new int[256];
            for (int i = 0; i < t.blocks.size(); i++) {
                IslandFile.Block b = t.blocks.get(i);
                if (parts.finish[i] && plateKey(b.key) && b.y > 0 && counts[b.y - 1] > 0) {
                    plates[b.y - 1]++;
                }
            }
            int plateLevel = 0;
            for (int i = 1; i < 256; i++) {
                if (plates[i] > plates[plateLevel]) {
                    plateLevel = i;
                }
            }
            if (plates[plateLevel] > 0) {
                level = plateLevel;
            }
        }
        if (group == 0) {
            double distance = Double.MAX_VALUE;
            for (int i = 0; i < 256; i++) {
                if (counts[i] == 0) {
                    continue;
                }
                List<IslandFile.Block> layer = new ArrayList<>();
                for (int k = 0; k < t.blocks.size(); k++) {
                    IslandFile.Block b = t.blocks.get(k);
                    if (!parts.finish[k] && b.y == i && floorBlock(b)) {
                        layer.add(b);
                    }
                }
                if (!broadTemplate(layer)) {
                    continue;
                }
                double d = Math.abs(i + 1 - t.anchorY);
                if (d < distance) {
                    distance = d;
                    level = i;
                }
            }
        }
        int[] box = {Integer.MAX_VALUE, level, Integer.MAX_VALUE, Integer.MIN_VALUE, level + 1, Integer.MIN_VALUE};
        for (int i = 0; i < t.blocks.size(); i++) {
            IslandFile.Block b = t.blocks.get(i);
            if ((parts.finish[i] ? 1 : 0) == group && b.y == level && floorBlock(b)) {
                box[0] = Math.min(box[0], b.x); box[2] = Math.min(box[2], b.z);
                box[3] = Math.max(box[3], b.x + 1); box[5] = Math.max(box[5], b.z + 1);
            }
        }
        return box;
    }

    private static Point edge(IslandFile t, Parts parts, int group, int axis, int direction) {
        int[] box = deck(t, parts, group);
        List<IslandFile.Block> floor = new ArrayList<>();
        Set<Long> occupied = new HashSet<>();
        List<Integer> transverse = new ArrayList<>();
        for (int i = 0; i < t.blocks.size(); i++) {
            IslandFile.Block b = t.blocks.get(i);
            if ((parts.finish[i] ? 1 : 0) == group && b.y == box[1] && floorBlock(b)) {
                floor.add(b);
                transverse.add(axis == 0 ? b.z : b.x);
                occupied.add(column(b.x, b.z));
            }
        }
        if (floor.isEmpty()) {
            throw new IllegalArgumentException("The island has no walkable floor");
        }
        Collections.sort(transverse);
        int row = axis == 0 ? t.anchorZ : t.anchorX;
        if (parts.paired) {
            int arrivalSurface = group == 1 ? box[4] : deck(t, parts, 1)[4];
            List<Integer> plates = new ArrayList<>();
            for (int i = 0; i < t.blocks.size(); i++) {
                IslandFile.Block b = t.blocks.get(i);
                if (parts.finish[i] && b.y == arrivalSurface && plateKey(b.key)) {
                    plates.add(axis == 0 ? b.z : b.x);
                }
            }
            if (!plates.isEmpty()) {
                Collections.sort(plates);
                row = plates.get((plates.size() - 1) / 2);
            }
        }
        int dx = axis == 0 ? direction : 0, dz = axis == 1 ? direction : 0;
        Set<Integer> supportedRows = new TreeSet<>();
        for (IslandFile.Block b : floor) {
            boolean wide = true;
            for (int across = -1; across <= 1; across++) {
                for (int depth = 0; depth < 2; depth++) {
                    if (!occupied.contains(column(b.x - dx * depth - dz * across, b.z - dz * depth + dx * across))) {
                        wide = false;
                    }
                }
            }
            if (wide) {
                supportedRows.add(axis == 0 ? b.z : b.x);
            }
        }
        Collection<Integer> rows = supportedRows.isEmpty() ? transverse : supportedRows;
        int nearest = row, distance = Integer.MAX_VALUE;
        for (int candidate : rows) {
            if (Math.abs(candidate - row) < distance) {
                nearest = candidate;
                distance = Math.abs(candidate - row);
            }
        }
        row = nearest;
        IslandFile.Block best = null, fallback = null;
        for (IslandFile.Block b : floor) {
            if ((axis == 0 ? b.z : b.x) != row) {
                continue;
            }
            if (fallback == null || b.x * dx + b.z * dz > fallback.x * dx + fallback.z * dz) {
                fallback = b;
            }
            boolean wide = true;
            for (int a = -1; a <= 1; a++) {
                for (int depth = 0; depth < 2; depth++) {
                    if (!occupied.contains(column(b.x - dx * depth - dz * a, b.z - dz * depth + dx * a))) {
                        wide = false;
                    }
                }
            }
            if (wide && (best == null || b.x * dx + b.z * dz > best.x * dx + best.z * dz)) {
                best = b;
            }
        }
        if (best == null) {
            best = fallback;
        }
        int x = best.x, z = best.z;
        while (occupied.contains(column(x + dx, z + dz))) {
            x += dx;
            z += dz;
        }
        return new Point(x, box[4], z);
    }

    private static int turnFor(Parts parts, int wx, int wz) {
        int axis = parts.paired ? parts.axis : 1, dir = parts.paired ? parts.direction : 1;
        for (int turn = 0; turn < 4; turn++) {
            int[] vector = rotate(axis == 0 ? dir : 0, axis == 1 ? dir : 0, 0, 0, turn);
            if (vector[0] == wx && vector[1] == wz) {
                return turn;
            }
        }
        throw new IllegalArgumentException("A cardinal bridge direction is required");
    }

    static Plan fitStart(IslandFile t, Parts parts, Point start, int dx, int dz) {
        int axis = parts.paired ? parts.axis : 1, dir = parts.paired ? parts.direction : 1;
        int turn = turnFor(parts, dx, dz);
        Point a = edge(t, parts, 0, axis, dir);
        int[] ra = rotate(a.x, a.z, t.anchorX, t.anchorZ, turn);
        return new Plan(start.x - ra[0], start.y - a.y, start.z - ra[1], turn, 0, 0, 0);
    }

    static Plan fit(IslandFile t, Parts parts, Point start, Point finish) {
        int dx = finish.x - start.x, dz = finish.z - start.z;
        if (dx == 0 && dz == 0) {
            throw new IllegalArgumentException("Distinct bridge platforms are required");
        }
        int wx = Math.abs(dx) >= Math.abs(dz) ? Integer.signum(dx) : 0, wz = wx == 0 ? Integer.signum(dz) : 0;
        int axis = parts.paired ? parts.axis : 1, dir = parts.paired ? parts.direction : 1;
        int turn = turnFor(parts, wx, wz);
        Point a = edge(t, parts, 0, axis, dir);
        int[] ra = rotate(a.x, a.z, t.anchorX, t.anchorZ, turn);
        int x = start.x - ra[0], y = start.y - a.y, z = start.z - ra[1];
        if (!parts.paired) {
            return new Plan(x, y, z, turn, 0, 0, 0);
        }
        Point b = edge(t, parts, 1, axis, -dir);
        int[] rb = rotate(b.x, b.z, t.anchorX, t.anchorZ, turn);
        int[] offset = rotate(finish.x - x - rb[0], finish.z - z - rb[1], 0, 0, -turn);
        return new Plan(x, y, z, turn, offset[0], finish.y - y - b.y, offset[1]);
    }

    // ---- the whole fit ---------------------------------------------------------------------

    /**
     * Fits {@code t} to the bridge lane the player stands at. {@code excluded} are blocks that are
     * not scenery (the player's own bridge).
     */
    static Result detect(Grid grid, Set<Long> excluded, IslandFile t, double feetX, double feetY, double feetZ) {
        int px = (int) Math.floor(feetX), pz = (int) Math.floor(feetZ);
        double feet = feetY;
        Mask start = capture(grid, excluded, px, (int) Math.floor(feet) - 1, pz, true);
        if (start.empty()) {
            throw new IllegalArgumentException("No island under you. Stand on the start island and retry.");
        }
        if (finish(start)) {
            throw new IllegalArgumentException("This is the finish island. Stand on the start island and retry.");
        }
        Parts parts = new Parts(t);
        Deck deck = Deck.find(grid, start.cells, feet, px, pz);
        int dx = 0, dz = 0;
        if (Math.abs(px - deck.centerX) >= 1 || Math.abs(pz - deck.centerZ) >= 1) {
            int[] direction = deck.outward(px + .5, pz + .5);
            dx = direction[0];
            dz = direction[1];
        }
        Point[] lane = route(grid, deck, dx, dz, false);
        if (lane == null) {
            if (dx == 0 && dz == 0) {
                int[] direction = deck.outward(px + .5, pz + .5);
                dx = direction[0];
                dz = direction[1];
            }
            Point first = deck.edge(dx, dz, dx != 0 ? deck.centerZ : deck.centerX);
            return new Result(fitStart(t, parts, first, dx, dz), start, null, "start aligned, finish not found");
        }
        Mask end = capture(grid, excluded, lane[1].x, lane[1].y - 1, lane[1].z, true);
        if (end.empty() || overlaps(start, end)) {
            throw new IllegalArgumentException("Distinct start and finish islands are required");
        }
        Deck endDeck = Deck.find(grid, end.cells, lane[1].y, lane[1].x, lane[1].z);
        int vx = Integer.signum(lane[1].x - lane[0].x), vz = Integer.signum(lane[1].z - lane[0].z);
        if (vx != 0) {
            vz = 0;
        }
        int row = bridgeRow(deck, endDeck, end.cells, grid, vx, vz);
        deck = vx != 0 ? deck.recenter(deck.centerX, row) : deck.recenter(row, deck.centerZ);
        endDeck = vx != 0 ? endDeck.recenter(endDeck.centerX, row) : endDeck.recenter(row, endDeck.centerZ);
        Point first = deck.edge(vx, vz, row), last = endDeck.edge(-vx, -vz, row);
        if ((last.x - first.x) * vx + (last.z - first.z) * vz < 2) {
            throw new IllegalArgumentException("Platform order is ambiguous. Stand on the start and retry.");
        }
        int gap = Math.abs(last.x - first.x) + Math.abs(last.z - first.z) - 1;
        Plan plan = fit(t, parts, first, last);
        return new Result(plan, start, end, String.format(Locale.ROOT, "aligned: %db gap / %+db height", gap, last.y - first.y));
    }
}
