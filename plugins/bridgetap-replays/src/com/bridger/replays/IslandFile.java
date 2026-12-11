package com.bridger.replays;

import java.io.DataInputStream;
import java.io.DataOutputStream;
import java.io.IOException;
import java.nio.file.Files;
import java.nio.file.Path;
import java.nio.file.StandardCopyOption;
import java.util.ArrayList;
import java.util.Collections;
import java.util.List;
import java.util.zip.GZIPInputStream;
import java.util.zip.GZIPOutputStream;

/**
 * BridgeTap's {@code .btisland} scenery template (formats 1-4 read, 4 written), the same file the
 * mod's Island scenery tool exports. Static blocks only: no entities, inventories or tile data.
 */
final class IslandFile {
    static final int MAGIC = 0x42544953;
    static final int MAX_BLOCKS = 131072;

    static final class Block {
        final int x, y, z, meta, part;
        final String key;

        Block(int x, int y, int z, String key, int meta, int part) {
            this.x = x; this.y = y; this.z = z; this.key = key; this.meta = meta; this.part = part;
        }
    }

    final String name;
    final int width, height, depth, originX, originY, originZ, anchorX, anchorY, anchorZ;
    final boolean bothIslands;
    final List<Block> blocks;

    IslandFile(String name, int width, int height, int depth, int originX, int originY, int originZ,
               int anchorX, int anchorY, int anchorZ, boolean bothIslands, List<Block> blocks) {
        if (name == null || name.trim().isEmpty() || name.length() > 64) {
            throw new IllegalArgumentException("Name must contain 1-64 characters");
        }
        if (width < 1 || height < 1 || depth < 1 || width > 512 || height > 256 || depth > 512) {
            throw new IllegalArgumentException("Island is too large");
        }
        if (blocks.isEmpty() || blocks.size() > MAX_BLOCKS) {
            throw new IllegalArgumentException("An island needs 1-131072 blocks");
        }
        for (Block b : blocks) {
            if (b.x < 0 || b.x >= width || b.y < 0 || b.y >= height || b.z < 0 || b.z >= depth || b.meta < 0 || b.meta > 15
                || b.key == null || !b.key.matches("[a-z0-9_.-]+:[a-z0-9_./-]+")) {
                throw new IllegalArgumentException("Invalid block entry");
            }
        }
        this.name = name.trim();
        this.width = width; this.height = height; this.depth = depth;
        this.originX = originX; this.originY = originY; this.originZ = originZ;
        this.anchorX = anchorX; this.anchorY = anchorY; this.anchorZ = anchorZ;
        this.bothIslands = bothIslands;
        this.blocks = Collections.unmodifiableList(new ArrayList<>(blocks));
    }

    void write(Path path) throws IOException {
        Path temp = path.resolveSibling(path.getFileName() + ".part");
        try {
            try (DataOutputStream out = new DataOutputStream(new GZIPOutputStream(Files.newOutputStream(temp)))) {
                out.writeInt(MAGIC);
                out.writeInt(4);
                out.writeUTF(name);
                out.writeInt(width); out.writeInt(height); out.writeInt(depth);
                out.writeInt(originX); out.writeInt(originY); out.writeInt(originZ);
                out.writeInt(anchorX); out.writeInt(anchorY); out.writeInt(anchorZ);
                out.writeBoolean(bothIslands);
                out.writeInt(blocks.size());
                for (Block b : blocks) {
                    out.writeShort(b.x); out.writeShort(b.y); out.writeShort(b.z);
                    out.writeUTF(b.key);
                    out.writeByte(b.meta);
                    out.writeByte(b.part + 1);
                }
            }
            Files.move(temp, path, StandardCopyOption.REPLACE_EXISTING);
        } finally {
            Files.deleteIfExists(temp);
        }
    }

    static IslandFile read(Path path) throws IOException {
        if (Files.size(path) > 32L * 1024 * 1024) {
            throw new IOException("Island file exceeds 32 MiB");
        }
        try (DataInputStream in = new DataInputStream(new GZIPInputStream(Files.newInputStream(path)))) {
            if (in.readInt() != MAGIC) {
                throw new IOException("Not a BridgeTap island");
            }
            int version = in.readInt();
            if (version < 1 || version > 4) {
                throw new IOException("Unsupported island format " + version);
            }
            String name = in.readUTF();
            int w = in.readInt(), h = in.readInt(), d = in.readInt(), x = in.readInt(), y = in.readInt(), z = in.readInt();
            int ax = version >= 2 ? in.readInt() : w / 2, ay = version >= 2 ? in.readInt() : h, az = version >= 2 ? in.readInt() : d / 2;
            boolean both = version >= 3 && in.readBoolean();
            int count = in.readInt();
            if (count < 1 || count > MAX_BLOCKS) {
                throw new IOException("Invalid block count");
            }
            List<Block> blocks = new ArrayList<>(count);
            for (int i = 0; i < count; i++) {
                int bx = version >= 4 ? in.readUnsignedShort() : in.readUnsignedByte();
                int by = version >= 4 ? in.readUnsignedShort() : in.readUnsignedByte();
                int bz = version >= 4 ? in.readUnsignedShort() : in.readUnsignedByte();
                String key = in.readUTF();
                int meta = in.readUnsignedByte();
                int part = version >= 4 ? in.readUnsignedByte() - 1 : -1;
                blocks.add(new Block(bx, by, bz, key, meta, part));
            }
            return new IslandFile(name, w, h, d, x, y, z, ax, ay, az, both, blocks);
        } catch (IllegalArgumentException invalid) {
            throw new IOException(invalid.getMessage(), invalid);
        }
    }
}
