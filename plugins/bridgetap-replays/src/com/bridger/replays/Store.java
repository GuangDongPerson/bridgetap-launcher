package com.bridger.replays;

import java.io.File;
import java.io.IOException;
import java.io.InputStream;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.Comparator;
import java.util.List;
import java.util.Locale;

/**
 * Where the plugin keeps its files: {@code %LOCALAPPDATA%\Xelun\plugin\bridgetap-replays\data\}.
 *
 * <p>The launcher's Replays and Islands tabs read and write the same folders, so the layout here is a
 * contract with {@code Xelun-Launcher-Rust/src/library.rs}:
 * <ul>
 *   <li>{@code data/replays/*.btreplay} — every recording, in the portable archive format the
 *       BridgeTap mod imports and the web viewer opens. {@code protected=true} in its metadata marks a
 *       saved replay that cleanup never deletes.</li>
 *   <li>{@code data/islands/*.btisland} — the player's islands; {@code data/islands/defaults/} holds
 *       the scenery shipped with the plugin.</li>
 * </ul>
 */
final class Store {
    static final String ID = "bridgetap-replays";
    static final int KEEP_UNSAVED = 50;
    private static final String[] DEFAULT_ISLANDS = {
        "Default", "Anniversary", "Fall Island", "Halloween", "Speedcubing", "Summer", "Winter",
    };

    static File root() {
        String override = System.getProperty("bridgetap.replays.home");
        if (override != null && !override.isEmpty()) {
            return new File(override);
        }
        String base = System.getenv("LOCALAPPDATA");
        if (base == null || base.isEmpty()) {
            base = System.getProperty("user.home");
        }
        return new File(new File(new File(base, "Xelun"), "plugin"), ID);
    }

    static Path replays() throws IOException {
        return Files.createDirectories(root().toPath().resolve("data").resolve("replays"));
    }

    static Path islands() throws IOException {
        return Files.createDirectories(root().toPath().resolve("data").resolve("islands"));
    }

    static Path defaultIslands() throws IOException {
        Path dir = Files.createDirectories(islands().resolve("defaults"));
        for (String name : DEFAULT_ISLANDS) {
            Path target = dir.resolve(name + ".btisland");
            if (Files.isRegularFile(target)) {
                continue;
            }
            byte[] bytes = resource("islands/defaults/" + name + ".btisland");
            if (bytes != null) {
                Files.write(target, bytes);
            }
        }
        return dir;
    }

    /** Set by the entry point when it knows where the jar is (javaagent runs, dev payload args). */
    static volatile File selfJar;

    /**
     * Reads a file packed in this plugin's jar. {@code Class.getResourceAsStream} cannot be used: the
     * payload puts the jar on the bootstrap class path, whose classes have no class loader to ask.
     * The jar is found from the entry point, or as the single jar in the plugin's own folder (the
     * launcher's install layout).
     */
    static byte[] resource(String name) {
        List<File> jars = new ArrayList<>();
        if (selfJar != null) {
            jars.add(selfJar);
        }
        File[] installed = root().listFiles((dir, file) -> file.toLowerCase(Locale.ROOT).endsWith(".jar"));
        if (installed != null) {
            jars.addAll(Arrays.asList(installed));
        }
        for (File jar : jars) {
            try (java.util.zip.ZipFile zip = new java.util.zip.ZipFile(jar)) {
                java.util.zip.ZipEntry entry = zip.getEntry(name);
                if (entry == null) {
                    continue;
                }
                try (InputStream in = zip.getInputStream(entry)) {
                    java.io.ByteArrayOutputStream out = new java.io.ByteArrayOutputStream();
                    byte[] buffer = new byte[8192];
                    int n;
                    while ((n = in.read(buffer)) > 0) {
                        out.write(buffer, 0, n);
                    }
                    return out.toByteArray();
                }
            } catch (IOException unreadable) {
                // try the next candidate
            }
        }
        return null;
    }

    /** Newest first. */
    static List<Path> listReplays() throws IOException {
        List<Path> files = list(replays(), ".btreplay");
        files.sort(Comparator.comparing(Store::modified).reversed());
        return files;
    }

    /** User islands first, then the shipped defaults; alphabetical inside each group. */
    static List<Path> listIslands() throws IOException {
        List<Path> files = list(islands(), ".btisland");
        files.sort(Comparator.comparing(p -> p.getFileName().toString().toLowerCase(Locale.ROOT)));
        List<Path> defaults = list(defaultIslands(), ".btisland");
        defaults.sort(Comparator.comparing(p -> p.getFileName().toString().toLowerCase(Locale.ROOT)));
        files.addAll(defaults);
        return files;
    }

    private static List<Path> list(Path dir, String suffix) {
        File[] entries = dir.toFile().listFiles();
        List<Path> out = new ArrayList<>();
        if (entries == null) {
            return out;
        }
        Arrays.sort(entries);
        for (File entry : entries) {
            if (entry.isFile() && entry.getName().toLowerCase(Locale.ROOT).endsWith(suffix)) {
                out.add(entry.toPath());
            }
        }
        return out;
    }

    static long modified(Path path) {
        return path.toFile().lastModified();
    }

    /** Picks a file by 1-based index or by (case-insensitive) name prefix. */
    static Path pick(List<Path> files, String query) {
        if (query == null || query.isEmpty()) {
            return files.isEmpty() ? null : files.get(0);
        }
        try {
            int index = Integer.parseInt(query);
            return index >= 1 && index <= files.size() ? files.get(index - 1) : null;
        } catch (NumberFormatException byName) {
            String wanted = query.toLowerCase(Locale.ROOT);
            for (Path file : files) {
                if (stem(file).toLowerCase(Locale.ROOT).equals(wanted)) {
                    return file;
                }
            }
            for (Path file : files) {
                if (stem(file).toLowerCase(Locale.ROOT).startsWith(wanted)) {
                    return file;
                }
            }
            return null;
        }
    }

    static String stem(Path file) {
        String name = file.getFileName().toString();
        int dot = name.lastIndexOf('.');
        return dot > 0 ? name.substring(0, dot) : name;
    }

    static String safeName(String title) {
        String name = title.replaceAll("[<>:\"/\\\\|?*\\p{Cntrl}]", "_").replaceAll("[ .]+$", "").trim();
        if (name.isEmpty()) {
            name = "Untitled";
        }
        if (name.matches("(?i)(CON|PRN|AUX|NUL|COM[1-9]|LPT[1-9])(\\..*)?")) {
            name = "_" + name;
        }
        return name.length() > 64 ? name.substring(0, 64) : name;
    }

    /** A free {@code name.ext}, {@code name (2).ext}, ... in {@code dir}. */
    static Path unique(Path dir, String stem, String ext) {
        String base = safeName(stem);
        for (int n = 1; n < 10000; n++) {
            Path candidate = dir.resolve(base + (n == 1 ? "" : " (" + n + ")") + ext);
            if (!Files.exists(candidate)) {
                return candidate;
            }
        }
        throw new IllegalStateException("too many files named " + base);
    }

    /** Deletes the oldest recordings that are neither saved nor imported, keeping {@link #KEEP_UNSAVED}. */
    static void prune() {
        try {
            int kept = 0;
            for (Path file : listReplays()) {
                ReplayFile.Info info;
                try {
                    info = ReplayFile.info(file);
                } catch (IOException unreadable) {
                    continue;
                }
                if (info.protectedSave || info.imported) {
                    continue;
                }
                if (++kept > KEEP_UNSAVED) {
                    Files.deleteIfExists(file);
                }
            }
        } catch (IOException failed) {
            Log.warn("replay cleanup failed: " + failed);
        }
    }
}
