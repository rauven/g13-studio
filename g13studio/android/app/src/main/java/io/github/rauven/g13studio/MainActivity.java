package io.github.rauven.g13studio;

import android.Manifest;
import android.app.NativeActivity;
import android.content.ActivityNotFoundException;
import android.content.ClipData;
import android.content.Intent;
import android.database.Cursor;
import android.net.Uri;
import android.os.Build;
import android.os.Bundle;
import android.os.Process;
import android.provider.OpenableColumns;
import android.widget.Toast;
import java.io.ByteArrayOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.util.Queue;
import java.util.concurrent.ConcurrentLinkedQueue;

/** The window; Rust draws in it. */
public class MainActivity extends NativeActivity {
    static final int PICK = 1;
    static final int SAVE = 2;

    static final class Picked {
        final String name;
        final byte[] data;

        Picked(String name, byte[] data) {
            this.name = name;
            this.data = data;
        }
    }

    final Queue<Picked> picked = new ConcurrentLinkedQueue<>();
    byte[] saving;

    @Override
    protected void onCreate(Bundle state) {
        Bridge.start(this); // before Rust starts
        super.onCreate(state);
        startForegroundService(new Intent(this, RunningService.class));
        if (Build.VERSION.SDK_INT >= 33) {
            requestPermissions(new String[] {Manifest.permission.POST_NOTIFICATIONS}, 0);
        }
    }

    /** Going back leaves the app running, like the home button. */
    @Override
    public void onBackPressed() {
        moveTaskToBack(true);
    }

    /** Swiping the app away quits it. Rust can't start twice in one process, so end it. */
    @Override
    protected void onDestroy() {
        super.onDestroy();
        Process.killProcess(Process.myPid());
    }

    void show(Intent intent, int request) {
        try {
            startActivityForResult(intent, request);
        } catch (ActivityNotFoundException e) {
            Toast.makeText(this, "This device has no file picker", Toast.LENGTH_LONG).show();
        }
    }

    @Override
    protected void onActivityResult(int request, int result, Intent data) {
        if (result != RESULT_OK || data == null) {
            return;
        }
        if (request == SAVE) {
            save(data.getData());
        } else if (request == PICK) {
            ClipData several = data.getClipData();
            if (several == null) {
                read(data.getData());
            } else {
                for (int i = 0; i < several.getItemCount(); i++) {
                    read(several.getItemAt(i).getUri());
                }
            }
        }
    }

    private void save(Uri uri) {
        try (OutputStream out = getContentResolver().openOutputStream(uri, "wt")) {
            out.write(saving);
        } catch (IOException | RuntimeException e) {
            Toast.makeText(this, "Export failed: " + e.getMessage(), Toast.LENGTH_LONG).show();
        }
    }

    private void read(Uri uri) {
        String name = "File";
        byte[] content = null;
        try (Cursor c = getContentResolver().query(uri, new String[] {OpenableColumns.DISPLAY_NAME}, null, null, null)) {
            if (c != null && c.moveToFirst() && c.getString(0) != null) {
                name = c.getString(0);
            }
        } catch (RuntimeException ignored) {
            // the content matters more
        }
        try (InputStream in = getContentResolver().openInputStream(uri)) {
            ByteArrayOutputStream all = new ByteArrayOutputStream();
            byte[] part = new byte[8192];
            for (int n; (n = in.read(part)) > 0; ) {
                all.write(part, 0, n);
            }
            content = all.toByteArray();
        } catch (IOException | RuntimeException ignored) {
            // null tells Rust it couldn't be read
        }
        picked.add(new Picked(name, content));
    }
}
