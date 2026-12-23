package io.github.rauven.g13studio;

import android.app.ActivityManager;
import android.content.Context;
import android.content.Intent;
import android.content.pm.PackageManager;
import android.os.ParcelFileDescriptor;
import android.system.Os;
import java.io.File;
import java.io.FileOutputStream;
import java.io.IOException;
import java.util.HashMap;
import java.util.LinkedHashSet;
import java.util.Map;
import java.util.Set;

/** Runs in a process that Shizuku starts as Android's shell user, which may create input devices. */
public class OutputService extends IOutput.Stub {
    static {
        System.loadLibrary("g13_studio");
    }

    /** Create an input device: its file descriptor, or a negative error number. */
    private static native int create(int device);

    private final Context context;
    private final Map<Integer, FileOutputStream> devices = new HashMap<>();

    public OutputService(Context context) {
        this.context = context;
    }

    @Override
    public void destroy() {
        System.exit(0); // the devices, and any keys held on them, go with the process
    }

    @Override
    public synchronized void write(int device, byte[] events) {
        try {
            FileOutputStream out = devices.get(device);
            if (out == null) {
                int fd = create(device);
                if (fd < 0) {
                    throw new IllegalStateException("Android refused a virtual input device: " + Os.strerror(-fd));
                }
                out = new ParcelFileDescriptor.AutoCloseOutputStream(ParcelFileDescriptor.adoptFd(fd));
                devices.put(device, out);
                Thread.sleep(500); // Android misses events until it has found the device
            }
            out.write(events);
        } catch (IOException | InterruptedException e) {
            throw new IllegalStateException("Couldn't send input: " + e.getMessage());
        }
    }

    @Override
    public synchronized void close(int device) {
        FileOutputStream out = devices.remove(device);
        if (out != null) {
            try {
                out.close();
            } catch (IOException ignored) {
                // it's gone either way
            }
        }
    }

    /** A line per open app, the one in front first: package, tab, name. */
    @Override
    public String apps() {
        PackageManager packages = context.getPackageManager();
        Set<String> found = new LinkedHashSet<>();
        for (ActivityManager.RunningTaskInfo task : context.getSystemService(ActivityManager.class).getRunningTasks(50)) {
            if (task.topActivity != null) {
                found.add(task.topActivity.getPackageName());
            }
        }
        StringBuilder out = new StringBuilder();
        for (String name : found) {
            String label = name;
            try {
                label = packages.getApplicationLabel(packages.getApplicationInfo(name, 0)).toString();
            } catch (PackageManager.NameNotFoundException ignored) {
                // the package name will do
            }
            out.append(name).append('\t').append(label.replace('\n', ' ')).append('\n');
        }
        return out.toString();
    }

    @Override
    public void launch(String target) {
        String[] command;
        if (target.contains("://")) {
            command = new String[] {"am", "start", "-a", Intent.ACTION_VIEW, "-d", target};
        } else {
            Intent intent = context.getPackageManager().getLaunchIntentForPackage(target);
            if (intent == null) {
                throw new IllegalStateException("No app called " + target);
            }
            command = new String[] {"am", "start", "-a", Intent.ACTION_MAIN, "-c", Intent.CATEGORY_LAUNCHER,
                    "-f", "0x10200000", "-n", intent.getComponent().flattenToString()};
        }
        try {
            new ProcessBuilder(command).redirectErrorStream(true).redirectOutput(new File("/dev/null")).start();
        } catch (IOException e) {
            throw new IllegalStateException("Couldn't open " + target + ": " + e.getMessage());
        }
    }
}
