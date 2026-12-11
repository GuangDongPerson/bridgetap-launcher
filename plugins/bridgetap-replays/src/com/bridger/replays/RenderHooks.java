package com.bridger.replays;

import org.objectweb.asm.*;
import org.objectweb.asm.tree.*;

/** Render-only masking: the world's block states and collision boxes are never edited. */
final class RenderHooks {
    static volatile boolean maskInstalled;
    static byte[] transform(String name, byte[] bytes) {
        boolean blocks = "bgd".equals(name) || "net/minecraft/client/renderer/BlockRendererDispatcher".equals(name);
        boolean renderer = "bfk".equals(name) || "net/minecraft/client/renderer/EntityRenderer".equals(name);
        if (!blocks && !renderer) return null;
        ClassNode node = new ClassNode(); new ClassReader(bytes).accept(node, 0);
        boolean changed = false;
        for (MethodNode m : node.methods) {
            boolean mask = blocks && (m.desc.equals("(Lalz;Lcj;Ladq;Lbfd;)Z")
                || m.desc.equals("(Lnet/minecraft/block/state/IBlockState;Lnet/minecraft/util/BlockPos;Lnet/minecraft/world/IBlockAccess;Lnet/minecraft/client/renderer/WorldRenderer;)Z"));
            boolean hand = renderer && m.desc.equals("(FI)V") && (m.name.equals("b") || m.name.equals("renderHand"));
            if (!mask && !hand) continue;
            String callback = mask ? "hideNativeBlock" : "hideReplayHand";
            boolean exists = false;
            for (AbstractInsnNode i : m.instructions.toArray()) if (i instanceof MethodInsnNode
                && ((MethodInsnNode)i).owner.equals("com/bridger/replays/Plugin") && ((MethodInsnNode)i).name.equals(callback)) exists = true;
            if (exists) continue;
            InsnList call = new InsnList();
            if (mask) { call.add(new VarInsnNode(Opcodes.ALOAD, 2)); call.add(new VarInsnNode(Opcodes.ALOAD, 3)); }
            call.add(new MethodInsnNode(Opcodes.INVOKESTATIC, "com/bridger/replays/Plugin", callback,
                mask ? "(Ljava/lang/Object;Ljava/lang/Object;)Z" : "()Z", false));
            LabelNode keep = new LabelNode();
            call.add(new JumpInsnNode(Opcodes.IFEQ, keep));
            if (mask) call.add(new InsnNode(Opcodes.ICONST_0));
            call.add(new InsnNode(mask ? Opcodes.IRETURN : Opcodes.RETURN));
            call.add(keep); call.add(new FrameNode(Opcodes.F_SAME, 0, null, 0, null));
            m.instructions.insert(call); changed = true;
            if (mask) maskInstalled = true;
            Log.info("render hook: " + name + "." + m.name + " -> " + callback);
        }
        if (!changed) return null;
        ClassWriter writer = new ClassWriter(ClassWriter.COMPUTE_MAXS); node.accept(writer); return writer.toByteArray();
    }
}
