package com.bridger.replays;

import java.io.ByteArrayInputStream;
import java.io.ByteArrayOutputStream;
import java.io.DataInputStream;
import java.io.DataOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.nio.file.Files;
import java.nio.file.Path;
import java.nio.file.StandardCopyOption;
import java.util.ArrayList;
import java.util.Collections;
import java.util.Enumeration;
import java.util.HashSet;
import java.util.List;
import java.util.Properties;
import java.util.Set;
import java.util.zip.GZIPInputStream;
import java.util.zip.GZIPOutputStream;
import java.util.zip.ZipEntry;
import java.util.zip.ZipFile;
import java.util.zip.ZipOutputStream;

/**
 * BridgeTap's replay format, byte for byte.
 *
 * <p>A {@code .btreplay} is a zip with {@code metadata.properties} and {@code recording.btr} (a
 * gzipped {@code BTRP} stream). This is the file the BridgeTap mod exports and imports and the one
 * the web viewer opens, so recordings made in Lunar/Badlion travel to Forge/OneClient and back.
 * Recordings are written as format 5 (identity, pose, exact blocks, placement tags); formats 1-7 are
 * read, ignoring the optional format 6/7 presentation block.
 */
final class ReplayFile {
    static final int MAGIC = 0x42545250;
    static final int MAX_FRAMES = 12000;
    static final int MAX_BLOCKS = 48000;
    private static final long MAX_ARCHIVE = 9L * 1024 * 1024;
    private static final int MAX_INFLATED = 64 * 1024 * 1024;

    static final class Frame {
        final double x, y, z;
        final float yaw, pitch, headYaw, bodyYaw, swing, walkSpeed, walkProgress;
        final boolean sneaking, onGround;
        final int itemId, itemDamage;
        /**
         * Recorded inputs, the mod's {@code TickStats}: bits 0-6 forward, back, left, right, jump,
         * sneak, sprint; bits 7-9 left, right, middle mouse. {@code held < 0} when not recorded.
         */
        int held = -1, pressed, released;
        double vx, vy, vz;

        Frame withInput(int held, int pressed, int released, double vx, double vy, double vz) {
            Frame copy = new Frame(x, y, z, yaw, pitch, headYaw, bodyYaw, sneaking, onGround, swing, walkSpeed, walkProgress, itemId, itemDamage);
            copy.held = held; copy.pressed = pressed; copy.released = released;
            copy.vx = vx; copy.vy = vy; copy.vz = vz;
            return copy;
        }

        Frame(double x, double y, double z, float yaw, float pitch, float headYaw, float bodyYaw, boolean sneaking, boolean onGround,
              float swing, float walkSpeed, float walkProgress, int itemId, int itemDamage) {
            if (!Double.isFinite(x) || !Double.isFinite(y) || !Double.isFinite(z) || Math.abs(x) > 30000000 || Math.abs(z) > 30000000 || Math.abs(y) > 4096) {
                throw new IllegalArgumentException("Invalid replay position");
            }
            this.x = x; this.y = y; this.z = z;
            this.yaw = yaw; this.pitch = pitch; this.headYaw = headYaw; this.bodyYaw = bodyYaw;
            this.sneaking = sneaking; this.onGround = onGround;
            this.swing = swing; this.walkSpeed = walkSpeed; this.walkProgress = walkProgress;
            this.itemId = itemId; this.itemDamage = itemDamage;
        }

        Frame shifted(int dx, int dy, int dz) {
            return new Frame(x + dx, y + dy, z + dz, yaw, pitch, headYaw, bodyYaw, sneaking, onGround, swing, walkSpeed, walkProgress, itemId, itemDamage)
                .withInput(held, pressed, released, vx, vy, vz);
        }
    }

    static final class Block {
        final int x, y, z, id, meta, tick;
        final boolean placed;

        Block(int x, int y, int z, int id, int meta, int tick, boolean placed) {
            if (y < 0 || y > 255 || id < 0 || id > 4095 || meta < 0 || meta > 15 || tick < 0 || tick >= MAX_FRAMES) {
                throw new IllegalArgumentException("Invalid replay block");
            }
            this.x = x; this.y = y; this.z = z; this.id = id; this.meta = meta; this.tick = tick; this.placed = placed;
        }

        long key() {
            return key(x, y, z);
        }

        static long key(int x, int y, int z) {
            return ((long) x & 0x3FFFFFF) << 38 | ((long) z & 0x3FFFFFF) << 12 | (long) (y & 0xFFF);
        }
    }

    static final class Identity {
        final String uuid, name, displayName, textureValue, textureSignature, model;
        final int modelParts;

        Identity(String uuid, String name, String displayName, String textureValue, String textureSignature, String model, int modelParts) {
            this.uuid = uuid; this.name = name; this.displayName = displayName;
            this.textureValue = textureValue == null ? "" : textureValue;
            this.textureSignature = textureSignature == null ? "" : textureSignature;
            this.model = "slim".equals(model) ? "slim" : "default";
            this.modelParts = modelParts;
        }

        static Identity unknown() {
            return new Identity("00000000-0000-0000-0000-000000000000", "Player", "Player", "", "", "default", 127);
        }
    }

    /** Metadata only: what a listing needs without inflating the recording. */
    static final class Info {
        final Properties metadata;
        final String name, status, axis, server;
        final double time;
        final int jumps;
        final long created;
        final boolean protectedSave, imported;

        Info(Properties p) {
            metadata = p;
            name = p.getProperty("name", "");
            status = p.getProperty("status", "FAILED");
            axis = p.getProperty("axis", "X");
            server = p.getProperty("server", "");
            time = parseDouble(p.getProperty("time"), 0);
            jumps = (int) parseDouble(p.getProperty("jumps"), 0);
            created = (long) parseDouble(p.getProperty("created"), 0);
            protectedSave = !"false".equals(p.getProperty("protected", "true"));
            imported = Boolean.parseBoolean(p.getProperty("imported", "false"));
        }

        private static double parseDouble(String text, double fallback) {
            try {
                return text == null ? fallback : Double.parseDouble(text);
            } catch (NumberFormatException bad) {
                return fallback;
            }
        }
    }

    final List<Frame> frames;
    final List<Block> blocks;
    final Identity identity;
    final int dimension;
    final long dayTime;
    final boolean truncated;
    final Properties metadata;

    ReplayFile(List<Frame> frames, List<Block> blocks, Identity identity, int dimension, long dayTime, boolean truncated, Properties metadata) {
        if (frames.isEmpty() || frames.size() > MAX_FRAMES || blocks.size() > MAX_BLOCKS) {
            throw new IllegalArgumentException("Invalid recording size");
        }
        this.frames = Collections.unmodifiableList(new ArrayList<>(frames));
        this.blocks = Collections.unmodifiableList(new ArrayList<>(blocks));
        this.identity = identity;
        this.dimension = dimension;
        this.dayTime = dayTime;
        this.truncated = truncated;
        this.metadata = metadata;
    }

    double seconds() {
        return Math.max(0, frames.size() - 1) / 20.0;
    }

    // ---- recording.btr -----------------------------------------------------------------------

    byte[] recordingBytes() throws IOException {
        ByteArrayOutputStream bytes = new ByteArrayOutputStream();
        try (DataOutputStream out = new DataOutputStream(new GZIPOutputStream(bytes))) {
            out.writeInt(MAGIC);
            out.writeInt(5);
            out.writeBoolean(truncated);
            out.writeInt(frames.size());
            out.writeInt(blocks.size());
            out.writeBoolean(true);
            out.writeUTF(identity.uuid);
            out.writeUTF(identity.name);
            out.writeUTF(identity.displayName);
            out.writeUTF(identity.textureValue);
            out.writeUTF(identity.textureSignature);
            out.writeUTF(identity.model);
            out.writeInt(identity.modelParts);
            out.writeInt(dimension);
            out.writeLong(dayTime);
            for (Frame f : frames) {
                out.writeDouble(f.x); out.writeDouble(f.y); out.writeDouble(f.z);
                out.writeFloat(f.yaw); out.writeFloat(f.pitch); out.writeFloat(f.headYaw); out.writeFloat(f.bodyYaw);
                out.writeBoolean(f.sneaking); out.writeBoolean(f.onGround);
                out.writeFloat(f.swing); out.writeFloat(f.walkSpeed); out.writeFloat(f.walkProgress);
                out.writeInt(f.itemId); out.writeInt(f.itemDamage);
                out.writeBoolean(f.held >= 0);
                if (f.held >= 0) {
                    out.writeInt(f.held); out.writeInt(f.pressed); out.writeInt(f.released);
                    for (int s = 0; s < 6; s++) {
                        out.writeInt(0); // click counts and CPS: not measured by the plugin
                    }
                    out.writeDouble(f.vx); out.writeDouble(f.vy); out.writeDouble(f.vz);
                }
            }
            for (Block b : blocks) {
                out.writeInt(b.x); out.writeInt(b.y); out.writeInt(b.z);
                out.writeInt(b.id); out.writeInt(b.meta); out.writeInt(b.tick); out.writeBoolean(b.placed);
            }
        }
        return bytes.toByteArray();
    }

    static ReplayFile parseRecording(InputStream raw, Properties metadata) throws IOException {
        try (DataInputStream in = new DataInputStream(new Bounded(new GZIPInputStream(raw), MAX_INFLATED))) {
            if (in.readInt() != MAGIC) {
                throw new IOException("Invalid replay header");
            }
            int version = in.readInt();
            if (version < 1 || version > 7) {
                throw new IOException("Unsupported replay version " + version);
            }
            boolean truncated = in.readBoolean();
            int nf = in.readInt(), nb = in.readInt();
            if (nf < 1 || nf > MAX_FRAMES || nb < 0 || nb > MAX_BLOCKS) {
                throw new IOException("Invalid replay counts");
            }
            if (version >= 4) {
                in.readBoolean();
            }
            Identity who = version == 1 ? Identity.unknown()
                : new Identity(in.readUTF(), in.readUTF(), in.readUTF(), in.readUTF(), in.readUTF(), in.readUTF(), in.readInt());
            int dimension = version == 1 ? 0 : in.readInt();
            long dayTime = version == 1 ? 6000 : in.readLong();
            List<Frame> frames = new ArrayList<>(nf);
            for (int i = 0; i < nf; i++) {
                double x = in.readDouble(), y = in.readDouble(), z = in.readDouble();
                if (version == 1) {
                    frames.add(new Frame(x, y, z, 0, 0, 0, 0, false, false, 0, 0, 0, 0, 0));
                    continue;
                }
                float yaw = in.readFloat(), pitch = in.readFloat(), head = in.readFloat(), body = in.readFloat();
                boolean sneak = in.readBoolean(), ground = in.readBoolean();
                float swing = in.readFloat(), walk = in.readFloat(), progress = in.readFloat();
                int item = in.readInt(), damage = in.readInt();
                Frame frame = new Frame(x, y, z, yaw, pitch, head, body, sneak, ground, swing, walk, progress, item, damage);
                if (version >= 3 && in.readBoolean()) {
                    int held = in.readInt(), pressed = in.readInt(), released = in.readInt();
                    for (int s = 0; s < 6; s++) {
                        in.readInt();
                    }
                    frame = frame.withInput(held, pressed, released, in.readDouble(), in.readDouble(), in.readDouble());
                }
                frames.add(frame);
            }
            List<Block> blocks = new ArrayList<>(nb);
            for (int i = 0; i < nb; i++) {
                int x = in.readInt(), y = in.readInt(), z = in.readInt(), id = in.readInt(), meta = version == 1 ? 0 : in.readInt(), tick = in.readInt();
                if (tick < 0 || tick >= nf) {
                    throw new IOException("Invalid block timing");
                }
                blocks.add(new Block(x, y, z, id, meta, tick, version >= 4 ? in.readBoolean() : tick > 0));
            }
            return new ReplayFile(frames, blocks, who, dimension, dayTime, truncated, metadata);
        } catch (IllegalArgumentException invalid) {
            throw new IOException("Invalid replay: " + invalid.getMessage(), invalid);
        }
    }

    // ---- .btreplay archive -------------------------------------------------------------------

    void write(Path destination) throws IOException {
        Properties manifest = new Properties();
        manifest.putAll(metadata);
        manifest.setProperty("format", "BridgeTap-replay-1");
        Path temp = destination.resolveSibling(destination.getFileName() + ".part");
        try {
            try (OutputStream target = Files.newOutputStream(temp); ZipOutputStream zip = new ZipOutputStream(target)) {
                zip.putNextEntry(new ZipEntry("metadata.properties"));
                manifest.store(zip, "BridgeTap portable replay");
                zip.closeEntry();
                zip.putNextEntry(new ZipEntry("recording.btr"));
                zip.write(recordingBytes());
                zip.closeEntry();
            }
            Files.move(temp, destination, StandardCopyOption.REPLACE_EXISTING);
        } finally {
            Files.deleteIfExists(temp);
        }
    }

    static ReplayFile read(Path archive) throws IOException {
        if (Files.size(archive) > MAX_ARCHIVE) {
            throw new IOException("Replay archive exceeds limit");
        }
        try (ZipFile zip = new ZipFile(archive.toFile())) {
            Properties metadata = metadata(zip);
            try (InputStream in = zip.getInputStream(zip.getEntry("recording.btr"))) {
                return parseRecording(in, metadata);
            }
        }
    }

    static Info info(Path archive) throws IOException {
        if (Files.size(archive) > MAX_ARCHIVE) {
            throw new IOException("Replay archive exceeds limit");
        }
        try (ZipFile zip = new ZipFile(archive.toFile())) {
            return new Info(metadata(zip));
        }
    }

    /** Rewrites only the metadata entry (rename, save/unsave). */
    static void updateMetadata(Path archive, String key, String value) throws IOException {
        ReplayFile replay = read(archive);
        replay.metadata.setProperty(key, value);
        replay.write(archive);
    }

    private static Properties metadata(ZipFile zip) throws IOException {
        Set<String> names = new HashSet<>();
        Enumeration<? extends ZipEntry> all = zip.entries();
        while (all.hasMoreElements()) {
            ZipEntry entry = all.nextElement();
            String name = entry.getName();
            if (entry.isDirectory() || (!name.equals("metadata.properties") && !name.equals("recording.btr")) || !names.add(name)) {
                throw new IOException("Unexpected archive entry " + name);
            }
        }
        if (names.size() != 2) {
            throw new IOException("Incomplete replay archive");
        }
        Properties metadata = new Properties();
        try (InputStream in = zip.getInputStream(zip.getEntry("metadata.properties"))) {
            ByteArrayOutputStream bytes = new ByteArrayOutputStream();
            byte[] buffer = new byte[8192];
            int n, total = 0;
            while ((n = in.read(buffer)) != -1) {
                total += n;
                if (total > 1024 * 1024) {
                    throw new IOException("Replay metadata too large");
                }
                bytes.write(buffer, 0, n);
            }
            metadata.load(new ByteArrayInputStream(bytes.toByteArray()));
        }
        if (!"BridgeTap-replay-1".equals(metadata.getProperty("format"))) {
            throw new IOException("Unsupported archive format");
        }
        return metadata;
    }

    /** Caps inflated size so a hostile archive cannot exhaust memory. */
    private static final class Bounded extends InputStream {
        private final InputStream in;
        private long left;

        Bounded(InputStream in, long limit) {
            this.in = in;
            this.left = limit;
        }

        @Override
        public int read() throws IOException {
            if (left <= 0) {
                throw new IOException("Replay exceeds size limit");
            }
            int b = in.read();
            if (b >= 0) {
                left--;
            }
            return b;
        }

        @Override
        public int read(byte[] buffer, int off, int len) throws IOException {
            if (left <= 0) {
                throw new IOException("Replay exceeds size limit");
            }
            int n = in.read(buffer, off, (int) Math.min(len, left));
            if (n > 0) {
                left -= n;
            }
            return n;
        }

        @Override
        public void close() throws IOException {
            in.close();
        }
    }
}
