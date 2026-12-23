package io.github.rauven.g13studio;

import android.app.PendingIntent;
import android.content.ComponentName;
import android.content.Intent;
import android.content.ServiceConnection;
import android.content.pm.PackageManager;
import android.hardware.usb.UsbConstants;
import android.hardware.usb.UsbDevice;
import android.hardware.usb.UsbDeviceConnection;
import android.hardware.usb.UsbEndpoint;
import android.hardware.usb.UsbInterface;
import android.hardware.usb.UsbManager;
import android.hardware.usb.UsbRequest;
import android.net.Uri;
import android.os.IBinder;
import android.util.Log;
import java.nio.ByteBuffer;
import java.util.Arrays;
import java.util.concurrent.TimeoutException;
import rikka.shizuku.Shizuku;

/** What the Rust side calls (see bridge.rs), from its own threads. Nothing here may throw. */
final class Bridge {
    private static final String TAG = "G13Studio";
    private static final String SHIZUKU = "moe.shizuku.privileged.api";

    static {
        System.loadLibrary("g13_studio");
    }

    private static native void init();

    private static MainActivity activity;

    /** Called once: the process ends with its activity. */
    static void start(MainActivity a) {
        activity = a;
        init();
        Shizuku.addBinderReceivedListenerSticky(Bridge::connectOutput);
        Shizuku.addRequestPermissionResultListener((code, result) -> connectOutput());
    }

    // ------------------------------------------------------------------ USB

    private static UsbDeviceConnection usb;
    private static UsbInterface usbInterface;
    private static UsbEndpoint usbOut;
    private static UsbRequest usbRequest;
    /** Exactly one packet long. A G13 report fills a whole packet, so a longer read would only
     * finish after several reports, leaving keys and the stick stuck until then. */
    private static ByteBuffer usbBuffer;
    private static boolean usbWaiting;
    /** The device we last asked the user about, so that we ask once each time it's plugged in. */
    private static String usbAsked;

    static boolean usbOpen(int vendor, int product) {
        usbClose();
        UsbManager manager = activity.getSystemService(UsbManager.class);
        UsbDevice device = null;
        for (UsbDevice d : manager.getDeviceList().values()) {
            if (d.getVendorId() == vendor && d.getProductId() == product) {
                device = d;
            }
        }
        if (device == null) {
            usbAsked = null;
            return false;
        }
        if (!manager.hasPermission(device)) {
            if (!device.getDeviceName().equals(usbAsked)) {
                usbAsked = device.getDeviceName();
                Intent answer = new Intent("usb-permission").setPackage(activity.getPackageName());
                manager.requestPermission(device, PendingIntent.getBroadcast(activity, 0, answer, PendingIntent.FLAG_IMMUTABLE));
            }
            return false;
        }
        try {
            UsbEndpoint in = null;
            usbInterface = device.getInterface(0);
            for (int i = 0; i < usbInterface.getEndpointCount(); i++) {
                UsbEndpoint e = usbInterface.getEndpoint(i);
                if (e.getDirection() == UsbConstants.USB_DIR_IN) {
                    in = e;
                } else {
                    usbOut = e;
                }
            }
            if (in != null) {
                usbBuffer = ByteBuffer.allocateDirect(in.getMaxPacketSize());
            }
            usb = manager.openDevice(device);
            usbRequest = new UsbRequest();
            if (in != null && usb != null && usb.claimInterface(usbInterface, true) && usbRequest.initialize(usb, in)) {
                return true;
            }
        } catch (RuntimeException e) {
            Log.w(TAG, "Opening the G13", e);
        }
        usbClose();
        return false;
    }

    private static void usbClose() {
        if (usbRequest != null) {
            usbRequest.close();
        }
        if (usb != null) {
            usb.close();
        }
        usbRequest = null;
        usb = null;
        usbOut = null;
        usbWaiting = false;
    }

    /** The next report, empty if none came in time, null if the G13 is gone. The request stays
     * queued between calls, so no report is lost. */
    static byte[] usbRead(int timeoutMs) {
        try {
            if (!usbWaiting) {
                usbBuffer.clear();
                if (!usbRequest.queue(usbBuffer)) {
                    return null;
                }
                usbWaiting = true;
            }
            if (usb.requestWait(timeoutMs) != usbRequest) {
                return null;
            }
            usbWaiting = false;
            usbBuffer.flip();
            byte[] report = new byte[usbBuffer.remaining()];
            usbBuffer.get(report);
            return report;
        } catch (TimeoutException e) {
            return new byte[0];
        } catch (RuntimeException e) {
            Log.w(TAG, "Reading the G13", e);
            return null;
        }
    }

    static boolean usbSend(byte[] report, boolean feature) {
        try {
            if (!feature && usbOut != null) {
                return usb.bulkTransfer(usbOut, report, report.length, 1000) == report.length;
            }
            int type = feature ? 3 : 2;
            // HID "set report"
            return usb.controlTransfer(0x21, 9, type << 8 | (report[0] & 0xFF), usbInterface.getId(),
                    report, report.length, 1000) == report.length;
        } catch (RuntimeException e) {
            Log.w(TAG, "Writing to the G13", e);
            return false;
        }
    }

    static byte[] usbGetFeature(int id, int length) {
        try {
            byte[] data = new byte[length];
            // HID "get report"
            int n = usb.controlTransfer(0xA1, 1, 3 << 8 | id, usbInterface.getId(), data, length, 1000);
            return n < 0 ? null : Arrays.copyOf(data, n);
        } catch (RuntimeException e) {
            Log.w(TAG, "Reading from the G13", e);
            return null;
        }
    }

    // --------------------------------------------------------------- output

    private static volatile IOutput output;

    private static final ServiceConnection CONNECTION = new ServiceConnection() {
        @Override
        public void onServiceConnected(ComponentName name, IBinder binder) {
            output = IOutput.Stub.asInterface(binder);
        }

        @Override
        public void onServiceDisconnected(ComponentName name) {
            output = null;
        }
    };

    private static boolean allowed() {
        return Shizuku.pingBinder() && !Shizuku.isPreV11()
                && Shizuku.checkSelfPermission() == PackageManager.PERMISSION_GRANTED;
    }

    private static void connectOutput() {
        try {
            if (allowed() && !outputReady()) {
                int version = (int) activity.getPackageManager()
                        .getPackageInfo(activity.getPackageName(), 0).getLongVersionCode();
                Shizuku.bindUserService(new Shizuku.UserServiceArgs(new ComponentName(activity, OutputService.class))
                        .processNameSuffix("output").tag("output").version(version).daemon(false), CONNECTION);
            }
        } catch (RuntimeException | PackageManager.NameNotFoundException e) {
            Log.w(TAG, "Connecting to Shizuku", e);
        }
    }

    static boolean outputReady() {
        IOutput o = output;
        return o != null && o.asBinder().isBinderAlive();
    }

    static void askOutput() {
        activity.runOnUiThread(() -> {
            try {
                if (allowed()) {
                    connectOutput();
                } else if (Shizuku.pingBinder() && !Shizuku.isPreV11() && !Shizuku.shouldShowRequestPermissionRationale()) {
                    Shizuku.requestPermission(0);
                } else {
                    // Not running, or the user refused earlier: both are changed in Shizuku itself.
                    Intent open = activity.getPackageManager().getLaunchIntentForPackage(SHIZUKU);
                    activity.startActivity(open != null ? open
                            : new Intent(Intent.ACTION_VIEW, Uri.parse("https://shizuku.rikka.app/download/")));
                }
            } catch (RuntimeException e) {
                Log.w(TAG, "Asking for Shizuku", e);
            }
        });
    }

    private interface Call {
        void on(IOutput output) throws Exception;
    }

    /** Null if it worked, else what went wrong. */
    private static String send(Call call) {
        IOutput o = output;
        if (o == null) {
            return "Not sent: Shizuku isn't connected";
        }
        try {
            call.on(o);
            return null;
        } catch (Exception e) {
            return e.getMessage() != null ? e.getMessage() : e.toString();
        }
    }

    static String write(int device, byte[] events) {
        return send(o -> o.write(device, events));
    }

    static void close(int device) {
        send(o -> o.close(device));
    }

    static String launch(String target) {
        return send(o -> o.launch(target));
    }

    static String apps() {
        String[] list = {""};
        send(o -> list[0] = o.apps());
        return list[0];
    }

    // ---------------------------------------------------------------- files

    static void pickFiles() {
        Intent pick = new Intent(Intent.ACTION_OPEN_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE)
                .setType("*/*").putExtra(Intent.EXTRA_ALLOW_MULTIPLE, true);
        activity.runOnUiThread(() -> activity.show(pick, MainActivity.PICK));
    }

    /** The next picked file's name, or null; then takeFileData gives its content. */
    static String takeFileName() {
        MainActivity.Picked next = activity.picked.peek();
        return next == null ? null : next.name;
    }

    /** Null if it couldn't be read. */
    static byte[] takeFileData() {
        MainActivity.Picked next = activity.picked.poll();
        return next == null ? null : next.data;
    }

    static void saveFile(String name, byte[] data) {
        Intent save = new Intent(Intent.ACTION_CREATE_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE)
                .setType("application/json").putExtra(Intent.EXTRA_TITLE, name);
        activity.runOnUiThread(() -> {
            activity.saving = data;
            activity.show(save, MainActivity.SAVE);
        });
    }

    private Bridge() {}
}
