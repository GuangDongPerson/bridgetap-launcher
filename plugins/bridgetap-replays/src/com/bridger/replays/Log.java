package com.bridger.replays;

import java.io.File;
import java.io.FileOutputStream;
import java.io.OutputStreamWriter;
import java.io.Writer;
import java.nio.charset.StandardCharsets;
import java.text.SimpleDateFormat;
import java.util.Date;

/** Appends to {@code <plugin>/logs/plugin.log}, which the launcher shows in its log view. */
final class Log {
    private static final long MAX_BYTES = 2L * 1024 * 1024;

    static void info(String line) {
        write("INFO", line);
    }

    static void warn(String line) {
        write("WARN", line);
    }

    static void warn(String line, Throwable error) {
        StringBuilder text = new StringBuilder(line).append(": ").append(error);
        StackTraceElement[] frames = error.getStackTrace();
        for (int i = 0; i < frames.length && i < 8; i++) {
            text.append("\n    at ").append(frames[i]);
        }
        write("WARN", text.toString());
    }

    private static synchronized void write(String level, String line) {
        try {
            File dir = new File(Store.root(), "logs");
            if (!dir.isDirectory() && !dir.mkdirs()) {
                return;
            }
            File file = new File(dir, "plugin.log");
            if (file.length() > MAX_BYTES) {
                File old = new File(dir, "plugin.log.1");
                old.delete();
                file.renameTo(old);
            }
            String stamp = new SimpleDateFormat("yyyy-MM-dd HH:mm:ss").format(new Date());
            try (Writer out = new OutputStreamWriter(new FileOutputStream(file, true), StandardCharsets.UTF_8)) {
                out.write(stamp + " [" + level + "] " + line + "\r\n");
            }
        } catch (Throwable ignored) {
            // logging must never break the game
        }
    }
}
