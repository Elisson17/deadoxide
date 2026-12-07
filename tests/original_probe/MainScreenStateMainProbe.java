import java.lang.reflect.Field;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.List;
import zombie.ZomboidFileSystem;
import zombie.characters.IsoPlayer;
import zombie.core.Core;
import zombie.core.Translator;
import zombie.core.logger.LoggerManager;
import zombie.core.raknet.VoiceManager;
import zombie.debug.DebugLog;
import zombie.debug.DebugType;
import zombie.debug.LogSeverity;
import zombie.gameStates.MainScreenState;
import zombie.util.StringUtils;

/** Oracle probe (tools/oracle.sh msmain): zombie.gameStates.MainScreenState.main's two argument passes over the
 * argument vectors of tests/msmain_cases.txt.
 *
 * What runs of the ORIGINAL: main itself up to its guard (mainHasRan set by reflection, then main(new String[0]) must
 * throw its RuntimeException; past the guard main calls Display.init, which needs a window and the natives). The
 * argument loops cannot run headless (they sit between Display.init, the console.txt redirection, Bullet.init and
 * Display.setIcon), so this probe holds a TRANSCRIPTION of the two loops (same order, same tests, same nx++) and calls
 * from it the original callees on the real statics: Core.setConsoleDotTxtSizeKB(String) on Core.getInstance(),
 * StringUtils.tryParseBoolean, LoggerManager.setUseTimeStampedLogFileNames / setLogFilePrefixRaw (with
 * ZomboidFileSystem.processStringToValidFileName), DebugLog.setLogEnabledFromCommandLine on the DebugType enum,
 * ZomboidFileSystem.setModFoldersOrder, System.setProperty, and the statics Core.safeMode/safeModeForced/soundDisabled/
 * antiCheats/debug/useViewports/imGui, IsoPlayer.isTestAIMode, VoiceManager.voipDisabled, Translator.debug; then it
 * reads them back. NOT run: ZomboidFileSystem.setCacheDir (it creates the folder; the string main passes is printed),
 * DebugLog.log (the "unknown option" line's text is printed, not DebugLog's console format), loadDebugConfig and
 * Attribute.init (only whether main would call them). The property listing filter is transcribed too and applied to
 * the prop lines of the cases file (no original code beyond String). Prints a block per case; booleans as Java prints. */
public class MainScreenStateMainProbe {
    static final String[] KEYS = {"args.server.connect", "args.server.password", "zomboid.steam"};

    static Field field(Class<?> c, String n) throws Exception {
        Field f = c.getDeclaredField(n);
        f.setAccessible(true);
        return f;
    }

    /** "\\uXXXX" escapes of the cases file (it is kept ASCII) */
    static String unescape(String s) {
        StringBuilder sb = new StringBuilder();
        for (int i = 0; i < s.length(); i++) {
            char c = s.charAt(i);
            if (c == '\\' && i + 1 < s.length() && s.charAt(i + 1) == 'u' && hex(s, i + 2)) {
                sb.append((char) Integer.parseInt(s.substring(i + 2, i + 6), 16));
                i += 5;
            } else {
                sb.append(c);
            }
        }
        return sb.toString();
    }

    static boolean hex(String s, int i) {
        if (i + 4 > s.length()) return false;
        for (int k = i; k < i + 4; k++) {
            if (Character.digit(s.charAt(k), 16) < 0) return false;
        }
        return true;
    }

    public static void main(String[] a) throws Exception {
        List<String> lines = Files.readAllLines(Path.of(a[0]), StandardCharsets.UTF_8);
        StringBuilder sb = new StringBuilder();
        // the guard: main likes to be ran once
        field(MainScreenState.class, "mainHasRan").setBoolean(null, true);
        try {
            MainScreenState.main(new String[0]);
            sb.append("guard none\n");
        } catch (RuntimeException e) {
            sb.append("guard ").append(e.getClass().getName()).append(": ").append(e.getMessage()).append('\n');
        }
        Field kbField = field(Core.class, "consoleDotTxtSizeKb");
        Field tsField = field(LoggerManager.class, "useTimeStampedLogFileNames");
        Field prefixField = field(LoggerManager.class, "debugLogFilePrefix");
        Field modOrderField = field(ZomboidFileSystem.class, "modFoldersOrder");
        int caseNo = 0;
        for (String line : lines) {
            if (line.isEmpty() || line.startsWith("#")) continue;
            String[] f = line.split("\t", -1);
            if (f[0].equals("prop")) {
                String key = unescape(f[1]);
                String val = f.length > 2 ? unescape(f[2]) : "";
                // transcription of main's listing loop body
                if (val.length() > 40) {
                    val = val.substring(0, 37) + "...";
                }
                if (!key.contains("user") && !key.contains("path") && !key.contains("dir")) {
                    sb.append("println ").append(key + "=" + val).append('\n');
                } else {
                    sb.append("trace ").append(key + "=" + val).append('\n');
                }
                continue;
            }
            // reset the statics main touches to their initial values
            kbField.setInt(Core.getInstance(), 5120);
            tsField.setBoolean(null, true);
            prefixField.set(null, "");
            modOrderField.set(ZomboidFileSystem.instance, null);
            for (DebugType t : DebugType.values()) t.setLogSeverity(LogSeverity.Trace); // sentinel: never set by main
            Core.safeMode = Core.safeModeForced = Core.soundDisabled = Core.antiCheats = Core.debug = false;
            Core.useViewports = Core.imGui = false;
            IsoPlayer.isTestAIMode = false;
            VoiceManager.voipDisabled = false;
            Translator.debug = false;
            for (String k : KEYS) System.clearProperty(k);
            System.clearProperty("zomboid.ConsoleDotTxtSizeKB");
            System.clearProperty("debug");
            if (!f[1].equals("-")) {
                for (String kv : f[1].split(";")) {
                    int eq = kv.indexOf('=');
                    String k = kv.substring(0, eq), v = unescape(kv.substring(eq + 1));
                    System.setProperty(k.equals("kb") ? "zomboid.ConsoleDotTxtSizeKB" : k, v);
                }
            }
            String[] args = new String[f.length - 2];
            for (int i = 2; i < f.length; i++) args[i - 2] = f[i].equals("<null>") ? null : unescape(f[i]);
            String cacheDir = null;
            List<String> logged = new ArrayList<>();
            String exception = null;
            // ---- transcription of main, first pass ----
            String consoleDotTxtSizeString = System.getProperty("zomboid.ConsoleDotTxtSizeKB");
            Core.getInstance().setConsoleDotTxtSizeKB(consoleDotTxtSizeString);
            for (int n = 0; n < args.length; n++) {
                if (args[n] != null) {
                    if (args[n].startsWith("-cachedir=")) {
                        cacheDir = args[n].replace("-cachedir=", "").trim(); // ZomboidFileSystem.instance.setCacheDir(...)
                    } else if (args[n].startsWith("-console_dot_txt_size_kb=")) {
                        consoleDotTxtSizeString = args[n].replace("-console_dot_txt_size_kb=", "").trim();
                        Core.getInstance().setConsoleDotTxtSizeKB(consoleDotTxtSizeString);
                    } else if (args[n].startsWith("-useTimeStampedLogFileNames=")) {
                        boolean b = StringUtils.tryParseBoolean(args[n].replace("-useTimeStampedLogFileNames=", "").trim());
                        LoggerManager.setUseTimeStampedLogFileNames(b);
                    } else if (args[n].startsWith("-debugLogFile=")) {
                        String debugLogFileName = args[n].replace("-debugLogFile=", "").trim();
                        LoggerManager.setLogFilePrefixRaw(debugLogFileName);
                    }
                }
            }
            // ---- transcription of main, second pass ----
            String debugcfg = null;
            try {
                for (int nx = 0; nx < args.length; nx++) {
                    if (args[nx] != null
                        && !args[nx].startsWith("-cachedir=")
                        && !args[nx].startsWith("-useTimeStampedLogFileNames=")
                        && !args[nx].startsWith("-debugLogFile=")) {
                        if (args[nx].contains("safemode")) {
                            Core.safeMode = true;
                            Core.safeModeForced = true;
                        } else if (args[nx].equals("-nosound")) {
                            Core.soundDisabled = true;
                        } else if (args[nx].equals("-aitest")) {
                            IsoPlayer.isTestAIMode = true;
                        } else if (args[nx].equals("-novoip")) {
                            VoiceManager.voipDisabled = true;
                        } else if (args[nx].equals("-anti-cheats")) {
                            Core.antiCheats = true;
                        } else if (args[nx].equals("-debug")) {
                            Core.debug = true;
                        } else if (args[nx].equals("-imguidebugviewports")) {
                            Core.useViewports = true;
                            Core.debug = true;
                            Core.imGui = true;
                        } else if (args[nx].equals("-imgui")) {
                            Core.imGui = true;
                            Core.debug = true;
                        } else if (args[nx].startsWith("-debuglog=")) {
                            for (String t : args[nx].replace("-debuglog=", "").split(",")) {
                                DebugLog.setLogEnabledFromCommandLine(t);
                            }
                        } else if (args[nx].equals("+connect")) {
                            if (nx + 1 < args.length) {
                                System.setProperty("args.server.connect", args[nx + 1]);
                            }
                            nx++;
                        } else if (args[nx].equals("+password")) {
                            if (nx + 1 < args.length) {
                                System.setProperty("args.server.password", args[nx + 1]);
                            }
                            nx++;
                        } else if (args[nx].contains("-debugtranslation")) {
                            Translator.debug = true;
                        } else if ("-modfolders".equals(args[nx])) {
                            if (nx + 1 < args.length) {
                                ZomboidFileSystem.instance.setModFoldersOrder(args[nx + 1]);
                            }
                            nx++;
                        } else if (args[nx].equals("-nosteam")) {
                            System.setProperty("zomboid.steam", "0");
                        } else if (args[nx].startsWith("-debugcfg=")) {
                            debugcfg = args[nx].replace("-debugcfg=", "");
                        } else {
                            logged.add("unknown option \"" + args[nx] + "\""); // DebugLog.log(...)
                        }
                    }
                }
            } catch (NullPointerException e) {
                exception = "NullPointerException";
            }
            boolean loadDebugConfig = exception == null && (Core.debug || System.getProperty("debug") != null);
            // ---- print ----
            sb.append("case ").append(caseNo++).append('\n');
            if (exception != null) sb.append("exception ").append(exception).append('\n');
            sb.append("consoleDotTxtSizeString=").append(consoleDotTxtSizeString).append(" consoleDotTxtSizeKB=")
                .append(Core.getInstance().getConsoleDotTxtSizeKB()).append('\n');
            sb.append("cachedir=").append(cacheDir).append('\n');
            sb.append("useTimeStampedLogFileNames=").append(LoggerManager.getUseTimeStampedLogFileNames())
                .append(" logFilePrefix=").append(LoggerManager.getDebugLogFilePrefix()).append('\n');
            sb.append("safeMode=").append(Core.safeMode).append(" safeModeForced=").append(Core.safeModeForced)
                .append(" soundDisabled=").append(Core.soundDisabled).append(" isTestAIMode=").append(IsoPlayer.isTestAIMode)
                .append(" voipDisabled=").append(VoiceManager.voipDisabled).append(" antiCheats=").append(Core.antiCheats)
                .append(" debug=").append(Core.debug).append(" useViewports=").append(Core.useViewports)
                .append(" imGui=").append(Core.imGui).append(" translatorDebug=").append(Translator.debug).append('\n');
            for (String k : KEYS) sb.append("property ").append(k).append('=').append(System.getProperty(k)).append('\n');
            sb.append("modFoldersOrder=").append(modOrderField.get(ZomboidFileSystem.instance)).append('\n');
            for (DebugType t : DebugType.values()) {
                if (t.getLogSeverity() != LogSeverity.Trace) {
                    sb.append("debugType ").append(t.name()).append(' ').append(t.getLogSeverity().name()).append('\n');
                }
            }
            sb.append("debugcfg=").append(debugcfg).append(" loadDebugConfig=").append(loadDebugConfig)
                .append(" attributeInit=").append(loadDebugConfig).append('\n');
            for (String l : logged) sb.append("log ").append(l).append('\n');
        }
        System.out.print(sb);
    }
}
