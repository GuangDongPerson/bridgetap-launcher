package com.bridger.replays;

import org.objectweb.asm.ClassReader;
import org.objectweb.asm.ClassWriter;
import org.objectweb.asm.Opcodes;
import org.objectweb.asm.tree.AbstractInsnNode;
import org.objectweb.asm.tree.ClassNode;
import org.objectweb.asm.tree.InsnList;
import org.objectweb.asm.tree.IntInsnNode;
import org.objectweb.asm.tree.MethodInsnNode;
import org.objectweb.asm.tree.MethodNode;
import org.objectweb.asm.tree.VarInsnNode;

/**
 * The plugin's one bytecode hook: a call in {@code EntityRenderer.renderWorldPass} so islands can be
 * drawn inside the world, depth-tested against the terrain like the mod's scenery.
 *
 * <p>It goes right before the pass clears the depth buffer for the hand ({@code GlStateManager.clear(256)}),
 * the same moment the mod's mixin draws: terrain, entities and translucent blocks are done, the
 * camera transform is still loaded. The call is {@code BridgeTapHook.onFrameObj(Float.valueOf(partialTicks), 40)}:
 * {@code BridgeTapHook} is the agent's bridge class that every game class loader can see, and it
 * hands site 40 to the plugin's sink (other sinks ignore sites they do not know).
 *
 * <p>Matched by shape, not by name, so it holds for Mojang names ({@code bfk.a(IFJ)V}) and MCP names
 * alike, OptiFine's rewrite included: the {@code (int, float, long)} method that contains
 * {@code sipush 256; invokestatic (I)V}, at its last occurrence.
 */
final class WorldHook {
    static final int SITE_WORLD = 40;
    private static final String HOOK_OWNER = "org/objectweb/asm/BridgeTapHook";
    private static volatile boolean installed;

    private WorldHook() {}

    static boolean installed() {
        return installed;
    }

    static byte[] transform(String name, byte[] bytes) {
        if (name == null || bytes == null) {
            return null;
        }
        byte[] extra = RenderHooks.transform(name, bytes);
        if (!name.equals("bfk") && !name.equals("net/minecraft/client/renderer/EntityRenderer")) {
            return extra;
        }
        if (extra != null) bytes = extra;
        ClassNode node = new ClassNode();
        new ClassReader(bytes).accept(node, 0);
        int injected = 0;
        for (MethodNode m : node.methods) {
            if (!"(IFJ)V".equals(m.desc) || m.instructions == null) {
                continue;
            }
            AbstractInsnNode target = null;
            boolean already = false;
            for (AbstractInsnNode insn = m.instructions.getFirst(); insn != null; insn = insn.getNext()) {
                if (insn instanceof MethodInsnNode && HOOK_OWNER.equals(((MethodInsnNode) insn).owner)) {
                    AbstractInsnNode site = insn.getPrevious();
                    if (site instanceof IntInsnNode && ((IntInsnNode) site).operand == SITE_WORLD) {
                        already = true;
                    }
                }
                if (insn.getOpcode() == Opcodes.SIPUSH && ((IntInsnNode) insn).operand == 256) {
                    AbstractInsnNode next = insn.getNext();
                    if (next instanceof MethodInsnNode && next.getOpcode() == Opcodes.INVOKESTATIC && "(I)V".equals(((MethodInsnNode) next).desc)) {
                        target = insn;
                    }
                }
            }
            if (already || target == null) {
                continue;
            }
            int partial = (m.access & Opcodes.ACC_STATIC) != 0 ? 1 : 2;
            InsnList call = new InsnList();
            call.add(new VarInsnNode(Opcodes.FLOAD, partial));
            call.add(new MethodInsnNode(Opcodes.INVOKESTATIC, "java/lang/Float", "valueOf", "(F)Ljava/lang/Float;", false));
            call.add(new IntInsnNode(Opcodes.BIPUSH, SITE_WORLD));
            call.add(new MethodInsnNode(Opcodes.INVOKESTATIC, HOOK_OWNER, "onFrameObj", "(Ljava/lang/Object;I)V", false));
            m.instructions.insertBefore(target, call);
            injected++;
            Log.info("world hook: " + name + "." + m.name + m.desc + " before the hand's depth clear");
        }
        if (injected == 0) {
            Log.warn("world hook: no place found in " + name + " - islands cannot be drawn on this client");
            return extra;
        }
        ClassWriter writer = new ClassWriter(ClassWriter.COMPUTE_MAXS);
        node.accept(writer);
        installed = true;
        return writer.toByteArray();
    }
}
