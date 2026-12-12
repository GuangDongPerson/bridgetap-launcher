package com.bridger.replays;

import com.bridger.compat.Tracker;
import java.util.ArrayList;
import java.util.Collections;
import java.util.List;
import java.util.jar.JarFile;
import org.objectweb.asm.ClassReader;
import org.objectweb.asm.tree.*;

/** Run with the plugin, agent and chat jars on the classpath; argument: vanilla 1.8.9 jar. */
public final class Regression {
    public static void main(String[] args) throws Exception {
        try (JarFile game = new JarFile(args[0])) {
            byte[] original;
            try (java.io.InputStream in = game.getInputStream(game.getJarEntry("bfk.class"))) {
                java.io.ByteArrayOutputStream out = new java.io.ByteArrayOutputStream();
                byte[] buffer = new byte[4096]; int n;
                while ((n = in.read(buffer)) != -1) out.write(buffer, 0, n);
                original = out.toByteArray();
            }
            byte[] result = WorldHook.transform("bfk", original);
            check(result != null, "vanilla world hook installed");
            check(WorldHook.transform("bfk", result) == null, "retransform is idempotent");
            ClassNode node = new ClassNode(); new ClassReader(result).accept(node, 0);
            int calls = 0;
            for (MethodNode m : node.methods) for (AbstractInsnNode i : m.instructions.toArray()) {
                if (i instanceof MethodInsnNode && ((MethodInsnNode) i).name.equals("onFrameObj")) {
                    calls++;
                    check(((IntInsnNode) i.getPrevious()).operand == WorldHook.SITE_WORLD, "world site");
                }
            }
            check(calls == 1, "exactly one world callback");
        }
        check(WorldHook.transform("unrelated", new byte[0]) == null, "unrelated classes ignored");
        Tracker.reset(); Tracker.setTakeOffMayStart(false);
        Tracker.onTick(0, 65, 0, true); Tracker.onTick(0, 65.4, 0, false); Tracker.onTakeOff();
        check(!Tracker.isBridging(), "jump alone cannot start timer");
        Tracker.onBlockPlaced();
        check(Tracker.isBridging() && Tracker.hasFirstPlacement(), "first block starts timer");
        List<ReplayFile.Block> blocks = new ArrayList<>();
        blocks.add(new ReplayFile.Block(0, 64, 0, 1, 0, 0, false));
        blocks.add(new ReplayFile.Block(1, 64, 0, 1, 0, 20, true));
        check(Recorder.placementDuration(41, blocks) == 1, "duration excludes terrain and pre-roll");

        List<IslandFile.Block> cells = new ArrayList<>();
        for (int x = 0; x < 5; x++) for (int z = 0; z < 5; z++)
            cells.add(new IslandFile.Block(x, 0, z, "minecraft:stone", 0, -1));
        IslandFile template = new IslandFile("test", 5, 1, 5, 0, 0, 0, 2, 1, 2, false, cells);
        IslandFit.Grid grid = (x, y, z) -> y == 64 && Math.abs(x) <= 2 && Math.abs(z) <= 2 ? 1 : 0;
        IslandFit.Mask mask = IslandFit.capture(grid, Collections.<Long>emptySet(), 0, 65, 0, true);
        check(mask.cells.size() == 25, "captures native deck");
        check(!IslandFit.surface(147) && !IslandFit.surface(148), "finish plates keep collisions");
        for (int turn = 0; turn < 4; turn++) {
            int[] p = IslandFit.rotate(4, 2, 2, 2, turn);
            check(Math.abs(p[0] - 2) + Math.abs(p[1] - 2) == 2, "rotation preserves anchor distance");
        }
        check(new IslandFit.Parts(template) != null, "single-island template accepted");
        System.out.println("PASS: world transformation, timer and island geometry");
    }
    private static void check(boolean ok, String message) {
        if (!ok) throw new AssertionError(message);
    }
}
