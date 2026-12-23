package io.github.rauven.g13studio;

import android.app.ActivityManager;
import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.app.Service;
import android.content.Intent;
import android.os.IBinder;
import android.os.Process;

/** Keeps the app running behind the game, with a notification to open or quit it. */
public class RunningService extends Service {
    private static final String QUIT = "quit";

    @Override
    public int onStartCommand(Intent intent, int flags, int id) {
        if (intent != null && QUIT.equals(intent.getAction())) {
            for (ActivityManager.AppTask task : getSystemService(ActivityManager.class).getAppTasks()) {
                task.finishAndRemoveTask();
            }
            stopForeground(STOP_FOREGROUND_REMOVE);
            stopSelf();
            Process.killProcess(Process.myPid());
            return START_NOT_STICKY;
        }
        getSystemService(NotificationManager.class).createNotificationChannel(
                new NotificationChannel("running", "Running", NotificationManager.IMPORTANCE_LOW));
        PendingIntent open = PendingIntent.getActivity(this, 0,
                new Intent(this, MainActivity.class), PendingIntent.FLAG_IMMUTABLE);
        PendingIntent quit = PendingIntent.getService(this, 0,
                new Intent(this, RunningService.class).setAction(QUIT), PendingIntent.FLAG_IMMUTABLE);
        startForeground(1, new Notification.Builder(this, "running")
                .setSmallIcon(android.R.drawable.ic_media_play)
                .setContentTitle("G13 Studio is running")
                .setContentIntent(open)
                .addAction(new Notification.Action.Builder(null, "Quit", quit).build())
                .setOngoing(true)
                .build());
        return START_NOT_STICKY;
    }

    @Override
    public IBinder onBind(Intent intent) {
        return null;
    }
}
