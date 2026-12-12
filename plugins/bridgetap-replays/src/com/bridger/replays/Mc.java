package com.bridger.replays;

import java.lang.reflect.Constructor;
import java.lang.reflect.Field;
import java.lang.reflect.Method;
import java.util.HashMap;
import java.util.Map;

/**
 * Reflective view of the running Minecraft 1.8.9 client.
 *
 * <p>Two naming schemes exist in the clients the launcher supports: Lunar ships MCP names
 * ({@code net.minecraft.client.Minecraft.thePlayer}), Badlion and vanilla ship Mojang's obfuscated
 * names ({@code ave.h}). Every member below is listed under both names, resolved once from the
 * {@code Minecraft} instance the tick hook hands us, and cached. Nothing is resolved by guessing: a
 * missing member is reported by name and the feature that needs it is turned off.
 */
final class Mc {
    private static final String[][] CLASSES = {
        {"Minecraft", "net.minecraft.client.Minecraft", "ave"},
        {"EntityPlayerSP", "net.minecraft.client.entity.EntityPlayerSP", "bew"},
        {"WorldClient", "net.minecraft.client.multiplayer.WorldClient", "bdb"},
        {"World", "net.minecraft.world.World", "adm"},
        {"Entity", "net.minecraft.entity.Entity", "pk"},
        {"EntityLivingBase", "net.minecraft.entity.EntityLivingBase", "pr"},
        {"EntityPlayer", "net.minecraft.entity.player.EntityPlayer", "wn"},
        {"EntityOtherPlayerMP", "net.minecraft.client.entity.EntityOtherPlayerMP", "bex"},
        {"BlockPos", "net.minecraft.util.BlockPos", "cj"},
        {"Vec3i", "net.minecraft.util.Vec3i", "df"},
        {"Block", "net.minecraft.block.Block", "afh"},
        {"IBlockState", "net.minecraft.block.state.IBlockState", "alz"},
        {"ItemStack", "net.minecraft.item.ItemStack", "zx"},
        {"Item", "net.minecraft.item.Item", "zw"},
        {"InventoryPlayer", "net.minecraft.entity.player.InventoryPlayer", "wm"},
        {"MovementInput", "net.minecraft.util.MovementInput", "beu"},
        {"ServerData", "net.minecraft.client.multiplayer.ServerData", "bde"},
        {"FontRenderer", "net.minecraft.client.gui.FontRenderer", "avn"},
        {"ScaledResolution", "net.minecraft.client.gui.ScaledResolution", "avr"},
        {"RegistryNamespaced", "net.minecraft.util.RegistryNamespaced", "cx"},
        {"GameSettings", "net.minecraft.client.settings.GameSettings", "avh"},
        {"KeyBinding", "net.minecraft.client.settings.KeyBinding", "avb"},
        {"GuiIngame", "net.minecraft.client.gui.GuiIngame", "avo"},
        {"Gui", "net.minecraft.client.gui.Gui", "avp"},
        {"BlockRendererDispatcher", "net.minecraft.client.renderer.BlockRendererDispatcher", "bgd"},
        {"AbstractTexture", "net.minecraft.client.renderer.texture.AbstractTexture", "bly"},
        {"RenderHelper", "net.minecraft.client.renderer.RenderHelper", "avc"},
        {"AxisAlignedBB", "net.minecraft.util.AxisAlignedBB", "aug"},
        {"IBlockAccess", "net.minecraft.world.IBlockAccess", "adq"},
        {"Tessellator", "net.minecraft.client.renderer.Tessellator", "bfx"},
        {"WorldRenderer", "net.minecraft.client.renderer.WorldRenderer", "bfd"},
        {"DefaultVertexFormats", "net.minecraft.client.renderer.vertex.DefaultVertexFormats", "bms"},
        {"VertexFormat", "net.minecraft.client.renderer.vertex.VertexFormat", "bmu"},
        {"GuiScreen", "net.minecraft.client.gui.GuiScreen", "axu"},
    };

    /** GameSettings key fields: {key, MCP name, obfuscated name}. */
    private static final String[][] KEYS = {
        {"forward", "keyBindForward", "Y"},
        {"left", "keyBindLeft", "Z"},
        {"back", "keyBindBack", "aa"},
        {"right", "keyBindRight", "ab"},
        {"jump", "keyBindJump", "ac"},
        {"sneak", "keyBindSneak", "ad"},
        {"sprint", "keyBindSprint", "ae"},
        {"inventory", "keyBindInventory", "af"},
        {"use", "keyBindUseItem", "ag"},
        {"drop", "keyBindDrop", "ah"},
        {"attack", "keyBindAttack", "ai"},
        {"pick", "keyBindPickBlock", "aj"},
    };

    final Object mc;
    final boolean mcp;
    final ClassLoader loader;
    private final Map<String, Class<?>> classes = new HashMap<>();
    private final Map<String, Field> fields = new HashMap<>();
    private final Map<String, Method> methods = new HashMap<>();

    private Mc(Object mc, boolean mcp) {
        this.mc = mc;
        this.mcp = mcp;
        this.loader = mc.getClass().getClassLoader();
    }

    /** Binds to the instance the tick hook passed in; null when it is not a Minecraft we know. */
    static Mc bind(Object minecraft) {
        if (minecraft == null) {
            return null;
        }
        for (Class<?> type = minecraft.getClass(); type != null && type != Object.class; type = type.getSuperclass()) {
            String name = type.getName();
            if (name.equals(CLASSES[0][1])) {
                return new Mc(minecraft, true).verified();
            }
            if (name.equals(CLASSES[0][2])) {
                return new Mc(minecraft, false).verified();
            }
        }
        Log.warn("tick hook passed " + minecraft.getClass().getName() + ", which is neither the MCP nor the obfuscated Minecraft class");
        return null;
    }

    private Mc verified() {
        try {
            cls("Entity");
            cls("World");
            field("Minecraft", "thePlayer", "h");
            field("Minecraft", "theWorld", "f");
            Log.info("bound to " + mc.getClass().getName() + " (" + (mcp ? "MCP names, Lunar" : "obfuscated names, Badlion/vanilla") + ")");
            return this;
        } catch (RuntimeException failed) {
            Log.warn("client binding failed: " + failed.getMessage());
            return null;
        }
    }

    // ---- lookup primitives -------------------------------------------------------------------

    Class<?> cls(String key) {
        Class<?> known = classes.get(key);
        if (known != null) {
            return known;
        }
        for (String[] row : CLASSES) {
            if (row[0].equals(key)) {
                String name = mcp ? row[1] : row[2];
                try {
                    Class<?> type = Class.forName(name, false, loader);
                    classes.put(key, type);
                    return type;
                } catch (ClassNotFoundException missing) {
                    throw new IllegalStateException("class " + key + " (" + name + ") not found");
                }
            }
        }
        throw new IllegalArgumentException("unknown class key " + key);
    }

    Field field(String owner, String mcpName, String obfName) {
        String cacheKey = owner + "." + mcpName;
        Field known = fields.get(cacheKey);
        if (known != null) {
            return known;
        }
        String name = mcp ? mcpName : obfName;
        for (Class<?> type = cls(owner); type != null; type = type.getSuperclass()) {
            try {
                Field found = type.getDeclaredField(name);
                found.setAccessible(true);
                fields.put(cacheKey, found);
                return found;
            } catch (NoSuchFieldException next) {
                // keep walking up
            }
        }
        throw new IllegalStateException("field " + owner + "." + mcpName + " (" + name + ") not found");
    }

    Method method(String owner, String mcpName, String obfName, Class<?>... params) {
        StringBuilder key = new StringBuilder(owner).append('.').append(mcpName).append('(');
        for (Class<?> p : params) {
            key.append(p.getName()).append(',');
        }
        String cacheKey = key.toString();
        Method known = methods.get(cacheKey);
        if (known != null) {
            return known;
        }
        String name = mcp ? mcpName : obfName;
        for (Class<?> type = cls(owner); type != null; type = type.getSuperclass()) {
            try {
                Method found = type.getDeclaredMethod(name, params);
                found.setAccessible(true);
                methods.put(cacheKey, found);
                return found;
            } catch (NoSuchMethodException next) {
                // keep walking up
            }
        }
        throw new IllegalStateException("method " + owner + "." + mcpName + " (" + name + ") not found");
    }

    static Object get(Field field, Object target) {
        try {
            return field.get(target);
        } catch (IllegalAccessException denied) {
            throw new IllegalStateException(denied);
        }
    }

    static void set(Field field, Object target, Object value) {
        try {
            field.set(target, value);
        } catch (IllegalAccessException denied) {
            throw new IllegalStateException(denied);
        }
    }

    static Object call(Method method, Object target, Object... args) {
        try {
            return method.invoke(target, args);
        } catch (java.lang.reflect.InvocationTargetException thrown) {
            Throwable cause = thrown.getCause();
            if (cause instanceof RuntimeException) {
                throw (RuntimeException) cause;
            }
            throw new IllegalStateException(cause);
        } catch (IllegalAccessException denied) {
            throw new IllegalStateException(denied);
        }
    }

    // ---- game state ------------------------------------------------------------------------

    Object player() {
        return get(field("Minecraft", "thePlayer", "h"), mc);
    }

    Object world() {
        return get(field("Minecraft", "theWorld", "f"), mc);
    }

    boolean singleplayer() {
        return (Boolean) call(method("Minecraft", "isSingleplayer", "F"), mc);
    }

    String server() {
        try {
            if (singleplayer()) {
                return "Singleplayer";
            }
            Object data = call(method("Minecraft", "getCurrentServerData", "D"), mc);
            if (data == null) {
                return "Multiplayer";
            }
            Object ip = get(field("ServerData", "serverIP", "b"), data);
            return ip == null ? "Unknown server" : String.valueOf(ip);
        } catch (RuntimeException unavailable) {
            return "Unknown server";
        }
    }

    Object renderViewEntity() {
        return call(method("Minecraft", "getRenderViewEntity", "ac"), mc);
    }

    void setRenderViewEntity(Object entity) {
        call(method("Minecraft", "setRenderViewEntity", "a", cls("Entity")), mc, entity);
    }

    // ---- entities ----------------------------------------------------------------------------

    double d(Object entity, String mcpName, String obf) {
        try {
            return field("Entity", mcpName, obf).getDouble(entity);
        } catch (IllegalAccessException denied) {
            throw new IllegalStateException(denied);
        }
    }

    float f(String owner, Object entity, String mcpName, String obf) {
        try {
            return field(owner, mcpName, obf).getFloat(entity);
        } catch (IllegalAccessException denied) {
            throw new IllegalStateException(denied);
        }
    }

    void setF(String owner, Object entity, String mcpName, String obf, float value) {
        try {
            field(owner, mcpName, obf).setFloat(entity, value);
        } catch (IllegalAccessException denied) {
            throw new IllegalStateException(denied);
        }
    }

    double x(Object e) { return d(e, "posX", "s"); }
    double y(Object e) { return d(e, "posY", "t"); }
    double z(Object e) { return d(e, "posZ", "u"); }
    float yaw(Object e) { return f("Entity", e, "rotationYaw", "y"); }
    float pitch(Object e) { return f("Entity", e, "rotationPitch", "z"); }
    float prevYaw(Object e) { return f("Entity", e, "prevRotationYaw", "A"); }
    float prevPitch(Object e) { return f("Entity", e, "prevRotationPitch", "B"); }
    float headYaw(Object e) { return f("EntityLivingBase", e, "rotationYawHead", "aK"); }
    float bodyYaw(Object e) { return f("EntityLivingBase", e, "renderYawOffset", "aI"); }
    float swing(Object e) { return f("EntityLivingBase", e, "swingProgress", "az"); }
    float limbAmount(Object e) { return f("EntityLivingBase", e, "limbSwingAmount", "aB"); }
    float limbSwing(Object e) { return f("EntityLivingBase", e, "limbSwing", "aC"); }

    boolean onGround(Object e) {
        try {
            return field("Entity", "onGround", "C").getBoolean(e);
        } catch (IllegalAccessException denied) {
            throw new IllegalStateException(denied);
        }
    }

    boolean sneaking(Object e) {
        return (Boolean) call(method("Entity", "isSneaking", "av"), e);
    }

    void setRotation(Object e, float yaw, float pitch, float prevYaw, float prevPitch) {
        setF("Entity", e, "rotationYaw", "y", yaw);
        setF("Entity", e, "rotationPitch", "z", pitch);
        setF("Entity", e, "prevRotationYaw", "A", prevYaw);
        setF("Entity", e, "prevRotationPitch", "B", prevPitch);
    }

    /** Teleport with no interpolation (prev == current). */
    void placeAt(Object e, double x, double y, double z, float yaw, float pitch) {
        call(method("Entity", "setPositionAndRotation", "a", double.class, double.class, double.class, float.class, float.class), e, x, y, z, yaw, pitch);
        try {
            field("Entity", "lastTickPosX", "P").setDouble(e, x);
            field("Entity", "lastTickPosY", "Q").setDouble(e, y);
            field("Entity", "lastTickPosZ", "R").setDouble(e, z);
        } catch (IllegalAccessException denied) {
            throw new IllegalStateException(denied);
        }
    }

    /** Network-style move: the entity reaches the target on its next tick and renders interpolated. */
    void moveTo(Object e, double x, double y, double z, float yaw, float pitch) {
        call(method("Entity", "setPositionAndRotation2", "a", double.class, double.class, double.class, float.class, float.class, int.class, boolean.class), e, x, y, z, yaw, pitch, 1, false);
    }

    void setHeadYaw(Object e, float yaw) {
        call(method("EntityLivingBase", "setRotationYawHead", "f", float.class), e, yaw);
    }

    void setSneaking(Object e, boolean sneaking) {
        call(method("Entity", "setSneaking", "c", boolean.class), e, sneaking);
    }

    void setInvisible(Object e, boolean invisible) {
        call(method("Entity", "setInvisible", "e", boolean.class), e, invisible);
    }

    void swingItem(Object e) {
        call(method("EntityLivingBase", "swingItem", "bw"), e);
    }

    Object profile(Object player) {
        return call(method("EntityPlayer", "getGameProfile", "cd"), player);
    }

    /** {id, damage} of the item in the player's hand, {0, 0} when empty. */
    int[] heldItem(Object player) {
        try {
            Object inventory = get(field("EntityPlayer", "inventory", "bi"), player);
            Object stack = call(method("InventoryPlayer", "getCurrentItem", "h"), inventory);
            if (stack == null) {
                return new int[] {0, 0};
            }
            Object item = call(method("ItemStack", "getItem", "b"), stack);
            int id = (Integer) call(method("Item", "getIdFromItem", "b", cls("Item")), null, item);
            int damage = (Integer) call(method("ItemStack", "getMetadata", "i"), stack);
            return new int[] {Math.max(0, Math.min(32767, id)), Math.max(0, Math.min(65535, damage))};
        } catch (RuntimeException unavailable) {
            return new int[] {0, 0};
        }
    }

    void setHeldItem(Object player, int id, int damage) {
        try {
            Object inventory = get(field("EntityPlayer", "inventory", "bi"), player);
            Object[] main = (Object[]) get(field("InventoryPlayer", "mainInventory", "a"), inventory);
            field("InventoryPlayer", "currentItem", "c").setInt(inventory, 0);
            Object stack = null;
            if (id > 0) {
                Object item = call(method("Item", "getItemById", "b", int.class), null, id);
                if (item != null) {
                    Constructor<?> make = cls("ItemStack").getConstructor(cls("Item"), int.class, int.class);
                    stack = make.newInstance(item, 1, damage);
                }
            }
            main[0] = stack;
        } catch (Exception unavailable) {
            // cosmetic only
        }
    }

    /** A client-only player entity in the current world, never sent to the server. */
    Object spawnPlayer(int entityId, java.util.UUID uuid, String name, String skinValue, String skinSignature,
                       double x, double y, double z, float yaw, float pitch) throws Exception {
        Class<?> profileType = Class.forName("com.mojang.authlib.GameProfile", true, loader);
        Object profile = profileType.getConstructor(java.util.UUID.class, String.class).newInstance(uuid, name);
        if (skinValue != null && !skinValue.isEmpty()) {
            try {
                Class<?> propertyType = Class.forName("com.mojang.authlib.properties.Property", true, loader);
                Object property = skinSignature != null && !skinSignature.isEmpty()
                    ? propertyType.getConstructor(String.class, String.class, String.class).newInstance("textures", skinValue, skinSignature)
                    : propertyType.getConstructor(String.class, String.class).newInstance("textures", skinValue);
                Object properties = profileType.getMethod("getProperties").invoke(profile);
                properties.getClass().getMethod("put", Object.class, Object.class).invoke(properties, "textures", property);
            } catch (Exception skinless) {
                Log.info("ghost skin unavailable: " + skinless);
            }
        }
        Object world = world();
        Object entity = cls("EntityOtherPlayerMP").getConstructor(cls("World"), profileType).newInstance(world, profile);
        // positioned before it joins the world, so it lands in the right chunk's entity list
        placeAt(entity, x, y, z, yaw, pitch);
        call(method("WorldClient", "addEntityToWorld", "a", int.class, cls("Entity")), world, entityId, entity);
        return entity;
    }

    void despawn(Object world, int entityId) {
        try {
            call(method("WorldClient", "removeEntityFromWorld", "e", int.class), world, entityId);
        } catch (RuntimeException gone) {
            // the world may already be unloaded
        }
    }

    // ---- movement input (freeze the real player while a camera is detached) -----------------

    Object movementInput(Object player) {
        return get(field("EntityPlayerSP", "movementInput", "b"), player);
    }

    void setMovementInput(Object player, Object input) {
        set(field("EntityPlayerSP", "movementInput", "b"), player, input);
    }

    Object inertInput() throws Exception {
        Constructor<?> make = cls("MovementInput").getDeclaredConstructor();
        make.setAccessible(true);
        return make.newInstance();
    }

    /** {strafe, forward, jump?1:0, sneak?1:0} read from the keyboard-driven input object. */
    float[] readInput(Object input) {
        call(method("MovementInput", "updatePlayerMoveState", "a"), input);
        try {
            float strafe = field("MovementInput", "moveStrafe", "a").getFloat(input);
            float forward = field("MovementInput", "moveForward", "b").getFloat(input);
            boolean jump = field("MovementInput", "jump", "c").getBoolean(input);
            boolean sneak = field("MovementInput", "sneak", "d").getBoolean(input);
            return new float[] {strafe, forward, jump ? 1 : 0, sneak ? 1 : 0};
        } catch (IllegalAccessException denied) {
            throw new IllegalStateException(denied);
        }
    }

    // ---- blocks ------------------------------------------------------------------------------

    Object pos(int x, int y, int z) {
        try {
            return cls("BlockPos").getConstructor(int.class, int.class, int.class).newInstance(x, y, z);
        } catch (Exception failed) {
            throw new IllegalStateException(failed);
        }
    }

    int[] coords(Object pos) {
        return new int[] {
            (Integer) call(method("Vec3i", "getX", "n"), pos),
            (Integer) call(method("Vec3i", "getY", "o"), pos),
            (Integer) call(method("Vec3i", "getZ", "p"), pos),
        };
    }

    Object stateAt(Object world, int x, int y, int z) {
        return call(method("World", "getBlockState", "p", cls("BlockPos")), world, pos(x, y, z));
    }

    /** A barrier is safe only when the original collision box is exactly a full block. */
    boolean fullCollision(Object world, int x, int y, int z) {
        try {
            Object state = stateAt(world, x, y, z);
            Object block = call(method("IBlockState", "getBlock", "c"), state);
            Object box = call(method("Block", "getCollisionBoundingBox", "a", cls("World"), cls("BlockPos"), cls("IBlockState")),
                block, world, pos(x, y, z), state);
            if (box == null) return false;
            String[] names = {"minX", "minY", "minZ", "maxX", "maxY", "maxZ"};
            double[] expected = {x, y, z, x + 1, y + 1, z + 1};
            for (int i = 0; i < names.length; i++) {
                if (Math.abs(field("AxisAlignedBB", names[i], String.valueOf((char) ('a' + i))).getDouble(box) - expected[i]) > 1e-6)
                    return false;
            }
            return true;
        } catch (ReflectiveOperationException | RuntimeException unavailable) {
            return false;
        }
    }

    /** Packed {@code id << 4 | meta}; 0 is air. */
    int combined(Object state) {
        Object block = call(method("IBlockState", "getBlock", "c"), state);
        int id = (Integer) call(method("Block", "getIdFromBlock", "a", cls("Block")), null, block);
        int meta = (Integer) call(method("Block", "getMetaFromState", "c", cls("IBlockState")), block, state);
        return id << 4 | (meta & 15);
    }

    Object stateFor(int id, int meta) {
        Object block = call(method("Block", "getBlockById", "c", int.class), null, id);
        return call(method("Block", "getStateFromMeta", "a", int.class), block, meta);
    }

    /** {id, meta} for a registry key such as {@code minecraft:stone}; null when unknown. */
    int[] blockByName(String key) {
        Object block = call(method("Block", "getBlockFromName", "b", String.class), null, key);
        if (block == null) {
            return null;
        }
        int id = (Integer) call(method("Block", "getIdFromBlock", "a", cls("Block")), null, block);
        return new int[] {id};
    }

    String blockName(int id) {
        Object block = call(method("Block", "getBlockById", "c", int.class), null, id);
        Object registry = get(field("Block", "blockRegistry", "c"), null);
        Object key = call(method("RegistryNamespaced", "getNameForObject", "c", Object.class), registry, block);
        return key == null ? null : key.toString();
    }

    boolean setState(Object world, int x, int y, int z, Object state) {
        return (Boolean) call(method("World", "setBlockState", "a", cls("BlockPos"), cls("IBlockState"), int.class), world, pos(x, y, z), state, 3);
    }

    // ---- block models in the world (island overlay) ---------------------------------------

    /** GL name of the block texture atlas. */
    int blockAtlas() {
        Object map = call(method("Minecraft", "getTextureMapBlocks", "T"), mc);
        return (Integer) call(method("AbstractTexture", "getGlTextureId", "b"), map);
    }

    /** Draws a block's model at the GL origin, as minecarts and endermen draw the block they carry. */
    void renderBlockBrightness(Object state, float brightness) {
        Object dispatcher = call(method("Minecraft", "getBlockRendererDispatcher", "ae"), mc);
        call(method("BlockRendererDispatcher", "renderBlockBrightness", "a", cls("IBlockState"), float.class), dispatcher, state, brightness);
    }

    Object overlayAccess(int[][] cells, Object[] states) {
        Map<Long, Object> blocks = new HashMap<>();
        for (int i=0; i<cells.length; i++) blocks.put(IslandFit.key(cells[i][0],cells[i][1],cells[i][2]), states[i]);
        Object air = stateFor(0,0), source = world();
        return java.lang.reflect.Proxy.newProxyInstance(loader, new Class<?>[] {cls("IBlockAccess")}, (proxy, method, args) -> {
            String name = method.getName();
            if (name.equals("toString")) return "BridgeTap overlay terrain";
            if (name.equals("hashCode")) return System.identityHashCode(proxy);
            if (name.equals("equals")) return proxy == args[0];
            Object state = air;
            if (args != null && args.length > 0 && cls("BlockPos").isInstance(args[0])) {
                int[] p = coords(args[0]);
                state = blocks.getOrDefault(IslandFit.key(p[0],p[1],p[2]), air);
            }
            if (method.getReturnType() == cls("IBlockState")) return state;
            if (name.equals("getCombinedLight") || name.equals("b") && args != null && args.length == 2) return 0xF000F0;
            if (name.equals("isAirBlock") || name.equals("d")) return state == air;
            if (name.equals("getTileEntity") || name.equals("s")) return null;
            try { return method.invoke(source, args); }
            catch (Exception unavailable) {
                if (method.getReturnType() == boolean.class) return false;
                if (method.getReturnType() == int.class) return 0;
                return null;
            }
        });
    }

    int renderOverlayBatch(Object access, int[][] cells, Object[] states, java.util.List<Integer> indices) {
        if (indices.isEmpty()) return 0;
        Object tess = call(method("Tessellator", "getInstance", "a"), null);
        Object buffer = call(method("Tessellator", "getWorldRenderer", "c"), tess);
        call(method("WorldRenderer", "setTranslation", "c", double.class,double.class,double.class), buffer,0d,0d,0d);
        Object format = get(field("DefaultVertexFormats", "BLOCK", "a"), null);
        call(method("WorldRenderer", "begin", "a", int.class,cls("VertexFormat")), buffer,7,format);
        try {
            Object renderer = call(method("Minecraft", "getBlockRendererDispatcher", "ae"), mc);
            Method render = method("BlockRendererDispatcher", "renderBlock", "a", cls("IBlockState"),cls("BlockPos"),cls("IBlockAccess"),cls("WorldRenderer"));
            for (int i : indices) call(render,renderer,states[i],pos(cells[i][0],cells[i][1],cells[i][2]),access,buffer);
            return (Integer) call(method("WorldRenderer","getVertexCount","h"),buffer);
        } finally { call(method("Tessellator", "draw", "b"), tess); }
    }

    void refreshTerrain(int[] b) {
        call(method("World", "markBlockRangeForRenderUpdate", "b", int.class,int.class,int.class,int.class,int.class,int.class),
            world(),b[0]-1,b[1]-1,b[2]-1,b[3]+1,b[4]+1,b[5]+1);
    }

    void itemLighting(boolean on) {
        if (on) {
            call(method("RenderHelper", "enableStandardItemLighting", "b"), null);
        } else {
            call(method("RenderHelper", "disableStandardItemLighting", "a"), null);
        }
    }

    // ---- 2D text over the game -------------------------------------------------------------

    int[] screenSize() {
        try {
            Object scaled = cls("ScaledResolution").getConstructor(cls("Minecraft")).newInstance(mc);
            return new int[] {
                (Integer) call(method("ScaledResolution", "getScaledWidth", "a"), scaled),
                (Integer) call(method("ScaledResolution", "getScaledHeight", "b"), scaled),
            };
        } catch (Exception failed) {
            throw new IllegalStateException(failed);
        }
    }

    int textWidth(String text) {
        Object font = get(field("Minecraft", "fontRendererObj", "k"), mc);
        return (Integer) call(method("FontRenderer", "getStringWidth", "a", String.class), font, text);
    }

    void drawText(String text, float x, float y, int color) {
        Object font = get(field("Minecraft", "fontRendererObj", "k"), mc);
        call(method("FontRenderer", "drawStringWithShadow", "a", String.class, float.class, float.class, int.class), font, text, x, y, color);
    }

    void drawRect(int left, int top, int right, int bottom, int color) {
        call(method("Gui", "drawRect", "a", int.class, int.class, int.class, int.class, int.class), null, left, top, right, bottom, color);
    }

    // ---- keys, mouse and the action bar -----------------------------------------------------

    private Method lwjglKey, lwjglButton, lwjglGrabbed;

    /** A KeyBinding from GameSettings by short name (forward, left, back, right, jump, sneak, sprint,
     *  inventory, use, drop, attack, pick). */
    Object key(String name) {
        for (String[] row : KEYS) {
            if (row[0].equals(name)) {
                Object settings = get(field("Minecraft", "gameSettings", "t"), mc);
                return get(field("GameSettings", row[1], row[2]), settings);
            }
        }
        throw new IllegalArgumentException("unknown key " + name);
    }

    /** Whether the binding's key is held, read from LWJGL so it also works on a binding we unbound. */
    boolean held(int keyCode) {
        try {
            if (lwjglKey == null) {
                lwjglKey = Class.forName("org.lwjgl.input.Keyboard", false, loader).getMethod("isKeyDown", int.class);
                lwjglButton = Class.forName("org.lwjgl.input.Mouse", false, loader).getMethod("isButtonDown", int.class);
                lwjglGrabbed = Class.forName("org.lwjgl.input.Mouse", false, loader).getMethod("isGrabbed");
            }
            if (keyCode < 0) {
                return (Boolean) lwjglButton.invoke(null, keyCode + 100);
            }
            return keyCode > 0 && (Boolean) lwjglKey.invoke(null, keyCode);
        } catch (Exception unavailable) {
            return false;
        }
    }

    boolean keyDown(String name) {
        return (Boolean) call(method("KeyBinding", "isKeyDown", "d"), key(name));
    }

    int keyCode(String name) {
        return (Integer) call(method("KeyBinding", "getKeyCode", "i"), key(name));
    }

    /** Rebinds a key in memory only; {@link #resetKeyHash()} must follow so the game sees it. */
    void setKeyCode(String name, int code) {
        call(method("KeyBinding", "setKeyCode", "b", int.class), key(name), code);
    }

    void resetKeyHash() {
        call(method("KeyBinding", "resetKeyBindingArrayAndHash", "b"), null);
    }

    /** True while playing with the mouse captured: no menu, chat or inventory open. */
    boolean inGame() {
        try {
            held(0);
            return get(field("Minecraft", "currentScreen", "m"), mc) == null && (Boolean) lwjglGrabbed.invoke(null);
        } catch (Exception unavailable) {
            return false;
        }
    }

    int[] mousePosition() {
        try {
            Class<?> mouse=Class.forName("org.lwjgl.input.Mouse",false,loader);
            int[] size=screenSize();
            int width=field("Minecraft","displayWidth","d").getInt(mc), height=field("Minecraft","displayHeight","e").getInt(mc);
            return new int[] {((Integer)mouse.getMethod("getX").invoke(null))*size[0]/Math.max(1,width),
                size[1]-1-((Integer)mouse.getMethod("getY").invoke(null))*size[1]/Math.max(1,height)};
        } catch(Exception failed) { return new int[] {-1,-1}; }
    }

    /** The text above the hotbar ("now playing" line), as the mod uses for replay status. */
    void actionBar(String text) {
        try {
            Object gui = get(field("Minecraft", "ingameGUI", "q"), mc);
            call(method("GuiIngame", "setRecordPlaying", "a", String.class, boolean.class), gui, text, false);
        } catch (RuntimeException unavailable) {
            // the HUD line still shows the state
        }
    }

    // ---- the player's hotbar (replay tools) -------------------------------------------------

    Object[] hotbarStacks(Object player) {
        Object inventory = get(field("EntityPlayer", "inventory", "bi"), player);
        return (Object[]) get(field("InventoryPlayer", "mainInventory", "a"), inventory);
    }

    int selectedSlot(Object player) {
        try {
            Object inventory = get(field("EntityPlayer", "inventory", "bi"), player);
            return field("InventoryPlayer", "currentItem", "c").getInt(inventory);
        } catch (IllegalAccessException denied) {
            throw new IllegalStateException(denied);
        }
    }

    void selectSlot(Object player, int slot) {
        try {
            Object inventory = get(field("EntityPlayer", "inventory", "bi"), player);
            field("InventoryPlayer", "currentItem", "c").setInt(inventory, slot);
        } catch (IllegalAccessException denied) {
            throw new IllegalStateException(denied);
        }
    }

    /** A named item stack, e.g. a stick called "Backward". */
    Object tool(int itemId, String name) {
        try {
            Object item = call(method("Item", "getItemById", "b", int.class), null, itemId);
            Object stack = cls("ItemStack").getConstructor(cls("Item"), int.class, int.class).newInstance(item, 1, 0);
            call(method("ItemStack", "setStackDisplayName", "c", String.class), stack, name);
            return stack;
        } catch (Exception failed) {
            throw new IllegalStateException(failed);
        }
    }
}
