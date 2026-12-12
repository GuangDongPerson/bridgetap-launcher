package com.bridger.replays;

import com.bridger.compat.chat.ChatCommand;
import com.bridger.compat.chat.ChatReply;
import com.bridger.compat.chat.ChatRouter;
import com.bridger.compat.chat.Routers;
import java.io.IOException;
import java.nio.file.Files;
import java.nio.file.Path;
import java.text.SimpleDateFormat;
import java.util.Arrays;
import java.util.Date;
import java.util.List;
import java.util.Locale;

/** {@code /btr} (replays) and {@code /island}, registered with the chat-commands plugin. */
final class Commands {
    private static final int PAGE = 8;

    static void install() {
        ChatRouter router;
        try {
            router = Routers.find();
        } catch (Throwable absent) {
            router = null;
        }
        if (router == null) {
            Log.warn("chat-commands is not enabled: /btr and /island are unavailable (the launcher's Replays tab still works)");
            return;
        }
        boolean replays = router.register(Store.ID, new Replays());
        boolean islands = router.register(Store.ID + "-islands", new IslandCommand());
        Log.info("commands: /btr " + (replays ? "registered" : "CONFLICT") + ", /island " + (islands ? "registered" : "CONFLICT"));
    }

    static final class Replays implements ChatCommand {
        @Override
        public String name() {
            return "btr";
        }

        @Override
        public String[] aliases() {
            return new String[] {"replay", "replays"};
        }

        @Override
        public boolean handle(String raw, String[] args, ChatReply reply) {
            try {
                run(args, reply);
            } catch (Exception failed) {
                reply.line("§c" + (failed.getMessage() == null ? failed.toString() : failed.getMessage()));
                Log.warn("/btr " + String.join(" ", args) + " failed", failed);
            }
            return true;
        }

        private void run(String[] args, ChatReply reply) throws Exception {
            String sub = args.length == 0 ? "help" : args[0].toLowerCase(Locale.ROOT);
            String rest = args.length > 1 ? String.join(" ", Arrays.copyOfRange(args, 1, args.length)) : "";
            switch (sub) {
                case "menu":
                case "open":
                    Plugin.openMenu();
                    return;
                case "list":
                case "ls":
                    list(args.length > 1 ? parse(args[1], 1) : 1, reply);
                    return;
                case "play":
                case "p": {
                    Boolean here = null;
                    String query = rest;
                    if (query.toLowerCase(Locale.ROOT).endsWith(" here") || query.equalsIgnoreCase("here")) {
                        here = Boolean.TRUE;
                        query = query.length() > 4 ? query.substring(0, query.length() - 5).trim() : "";
                    }
                    Path file = Store.pick(Store.listReplays(), query);
                    if (file == null) {
                        reply.line("§cNo replay " + (query.isEmpty() ? "recorded yet" : "matches '" + query + "'") + ". §7/btr list");
                        return;
                    }
                    Plugin.play(file, here);
                    return;
                }
                case "stop":
                    reply.line(Plugin.stopPlayback() ? "§bReplay stopped." : "§7No replay is playing.");
                    return;
                case "pause":
                    Plugin.withPlayback(reply, p -> p.togglePause());
                    return;
                case "speed":
                    Plugin.withPlayback(reply, p -> p.setSpeed(Float.parseFloat(args.length > 1 ? args[1].replace("x", "") : "1")));
                    return;
                case "seek":
                    Plugin.withPlayback(reply, p -> p.seek(Double.parseDouble(args.length > 1 ? args[1] : "0") * 20));
                    return;
                case "cam":
                case "camera":
                    Plugin.withPlayback(reply, p -> {
                        if (args.length > 1) {
                            p.setMode(Playback.Camera.valueOf(args[1].toUpperCase(Locale.ROOT)));
                        } else {
                            p.cycleCamera();
                        }
                        reply.line("§bCamera: §f" + p.mode());
                    });
                    return;
                case "save":
                case "keep": {
                    Path file = Store.pick(Store.listReplays(), rest);
                    if (file == null) {
                        reply.line("§cNo such replay.");
                        return;
                    }
                    ReplayFile.updateMetadata(file, "protected", "true");
                    reply.line("§bSaved §f" + Store.stem(file) + "§7 - it will not be cleaned up.");
                    return;
                }
                case "rename": {
                    if (args.length < 3) {
                        reply.line("§e/btr rename <#> <new name>");
                        return;
                    }
                    Path file = Store.pick(Store.listReplays(), args[1]);
                    if (file == null) {
                        reply.line("§cNo such replay.");
                        return;
                    }
                    String name = String.join(" ", Arrays.copyOfRange(args, 2, args.length)).trim();
                    ReplayFile.updateMetadata(file, "name", name);
                    ReplayFile.updateMetadata(file, "protected", "true");
                    Path target = Store.unique(file.getParent(), name, ".btreplay");
                    Files.move(file, target);
                    reply.line("§bRenamed to §f" + Store.stem(target));
                    return;
                }
                case "delete":
                case "del": {
                    Path file = Store.pick(Store.listReplays(), rest);
                    if (file == null || rest.isEmpty()) {
                        reply.line("§e/btr delete <#>");
                        return;
                    }
                    Files.delete(file);
                    reply.line("§bDeleted §f" + Store.stem(file));
                    return;
                }
                case "rec":
                case "record":
                    reply.line(Plugin.toggleManualRecording());
                    return;
                case "auto": {
                    boolean on = args.length < 2 || !args[1].equalsIgnoreCase("off");
                    Plugin.recorder().setEnabled(on);
                    reply.line("§bAutomatic recording " + (on ? "§aON" : "§cOFF"));
                    return;
                }
                case "folder":
                    reply.line("§7" + Store.replays().toAbsolutePath());
                    return;
                default:
                    help(reply);
            }
        }

        private static void list(int page, ChatReply reply) throws IOException {
            List<Path> files = Store.listReplays();
            if (files.isEmpty()) {
                reply.line("§7No replays yet. Bridge with BridgeTap running, or use §f/btr rec§7.");
                return;
            }
            int pages = (files.size() + PAGE - 1) / PAGE;
            int p = Math.max(1, Math.min(pages, page));
            reply.line("§b§lReplays §7(page " + p + "/" + pages + ")");
            SimpleDateFormat when = new SimpleDateFormat("MM-dd HH:mm");
            for (int i = (p - 1) * PAGE; i < Math.min(files.size(), p * PAGE); i++) {
                Path file = files.get(i);
                String line;
                try {
                    ReplayFile.Info info = ReplayFile.info(file);
                    line = String.format("§f%d. %s%.2fs §7%s %s%s", i + 1,
                        "SUCCESS".equals(info.status) ? "§a" : "§c", info.time,
                        when.format(new Date(info.created > 0 ? info.created : Store.modified(file))),
                        info.protectedSave ? "§e★ " : "", "§7" + Store.stem(file));
                } catch (IOException unreadable) {
                    line = "§f" + (i + 1) + ". §8" + Store.stem(file) + " (unreadable)";
                }
                reply.line(line);
            }
            reply.line("§7/btr play <#> [here] · /btr save <#> · /btr list " + Math.min(pages, p + 1));
        }

        private static void help(ChatReply reply) {
            reply.line("§b§lBridgeTap Replays");
            reply.line("§f/btr list §7- recordings, newest first");
            reply.line("§f/btr play [#|name] [here] §7- watch one (here = rebuild it in front of you)");
            reply.line("§f/btr stop · pause · speed <x> · seek <s> · cam [free|pov]");
            reply.line("§f/btr save <#> · rename <#> <name> · delete <#>");
            reply.line("§f/btr rec §7- start/stop a manual recording · §f/btr auto on|off");
            reply.line("§f/island §7- custom islands");
            reply.line(Playback.helpLine());
        }
    }

    static final class IslandCommand implements ChatCommand {
        @Override
        public String name() {
            return "island";
        }

        @Override
        public String[] aliases() {
            return new String[] {"islands", "isl"};
        }

        @Override
        public boolean handle(String raw, String[] args, ChatReply reply) {
            try {
                run(args, reply);
            } catch (Exception failed) {
                reply.line("§c" + (failed.getMessage() == null ? failed.toString() : failed.getMessage()));
                Log.warn("/island " + String.join(" ", args) + " failed", failed);
            }
            return true;
        }

        private void run(String[] args, ChatReply reply) throws Exception {
            String sub = args.length == 0 ? "help" : args[0].toLowerCase(Locale.ROOT);
            switch (sub) {
                case "list":
                case "ls": {
                    List<Path> files = Store.listIslands();
                    Path defaults = Store.defaultIslands();
                    reply.line("§b§lIslands");
                    for (int i = 0; i < files.size(); i++) {
                        Path file = files.get(i);
                        boolean shipped = file.getParent().equals(defaults);
                        reply.line("§f" + (i + 1) + ". " + (shipped ? "§7" : "§a") + Store.stem(file) + (shipped ? " §8(default)" : ""));
                    }
                    reply.line("§7/island place <#|name> [rotation 0-3]");
                    return;
                }
                case "place":
                case "apply": {
                    int rotation = 0;
                    String[] rest = Arrays.copyOfRange(args, 1, args.length);
                    if (rest.length > 1 && rest[rest.length - 1].matches("[0-3]")) {
                        rotation = Integer.parseInt(rest[rest.length - 1]);
                        rest = Arrays.copyOf(rest, rest.length - 1);
                    }
                    Path file = Store.pick(Store.listIslands(), String.join(" ", rest));
                    if (file == null) {
                        reply.line("§cNo such island. §7/island list");
                        return;
                    }
                    int[] result = Plugin.islands().place(Plugin.mc(), file, rotation, null);
                    reply.line("§bPlaced §f" + Store.stem(file) + "§7 (" + result[0] + " blocks"
                        + (result[1] > 0 ? ", " + result[1] + " skipped" : "") + "). §f/island rotate§7, §f/island clear");
                    return;
                }
                case "rotate": {
                    int[] result = Plugin.islands().rotate(Plugin.mc());
                    reply.line("§bRotated §7(" + result[0] + " blocks)");
                    return;
                }
                case "clear":
                case "remove":
                    if (!Plugin.islands().active()) {
                        reply.line("§7No island placed.");
                        return;
                    }
                    Plugin.islands().clear(Plugin.mc());
                    reply.line("§bIsland removed, original blocks restored.");
                    return;
                case "save":
                case "copy": {
                    if (args.length < 2) {
                        reply.line("§e/island save <name> [radius]");
                        return;
                    }
                    int radius = 6;
                    String[] rest = Arrays.copyOfRange(args, 1, args.length);
                    if (rest.length > 1 && rest[rest.length - 1].matches("\\d{1,2}")) {
                        radius = Integer.parseInt(rest[rest.length - 1]);
                        rest = Arrays.copyOf(rest, rest.length - 1);
                    }
                    Path saved = Plugin.islands().capture(Plugin.mc(), String.join(" ", rest), radius);
                    reply.line("§bSaved island §f" + Store.stem(saved) + "§7 - share the .btisland from the launcher's Islands tab.");
                    return;
                }
                case "folder":
                    reply.line("§7" + Store.islands().toAbsolutePath());
                    return;
                default:
                    reply.line("§b§lBridgeTap Islands");
                    reply.line("§f/island list §7- your islands and the defaults");
                    reply.line("§f/island place <#|name> [0-3] §7- build it under your feet (client-side)");
                    reply.line("§f/island rotate · /island clear");
                    reply.line("§f/island save <name> [radius] §7- save the scenery around you");
            }
        }
    }

    private static int parse(String text, int fallback) {
        try {
            return Integer.parseInt(text);
        } catch (NumberFormatException bad) {
            return fallback;
        }
    }
}
