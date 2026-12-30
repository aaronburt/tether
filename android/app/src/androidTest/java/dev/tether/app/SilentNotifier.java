package dev.tether.app;

import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.Service;
import android.content.Intent;
import android.os.Build;
import android.os.Handler;
import android.os.IBinder;
import android.os.Looper;

public class SilentNotifier extends Service {
    private static final String CHANNEL = "silent";
    private static final int WORKER = 1;
    private static final int LEFT_BEHIND = 2;
    private static final int FLEETING = 3;
    private static final int UNFINISHED = 4;
    private static final int WORKING_MS = 1_000;
    private static final int LINGERING_MS = 7_000;

    private final Handler handler = new Handler(Looper.getMainLooper());

    @Override
    public int onStartCommand(Intent intent, int flags, int startId) {
        NotificationManager manager = getSystemService(NotificationManager.class);
        manager.createNotificationChannel(
            new NotificationChannel(CHANNEL, CHANNEL, NotificationManager.IMPORTANCE_LOW));
        startForeground(WORKER, shownAtOnce(silent(intent.getStringExtra("work"))));
        manager.notify(LEFT_BEHIND, silent(intent.getStringExtra("lasting")).build());
        manager.notify(FLEETING, silent(intent.getStringExtra("brief")).build());
        manager.notify(UNFINISHED,
            silent(intent.getStringExtra("work")).setProgress(100, 40, false).build());
        handler.postDelayed(() -> manager.cancel(FLEETING), WORKING_MS);
        handler.postDelayed(() -> stopForeground(STOP_FOREGROUND_DETACH), WORKING_MS);
        handler.postDelayed(() -> {
            manager.cancelAll();
            stopSelf();
        }, WORKING_MS + LINGERING_MS);
        return START_NOT_STICKY;
    }

    @Override
    public IBinder onBind(Intent intent) {
        return null;
    }

    private Notification shownAtOnce(Notification.Builder builder) {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
            builder.setForegroundServiceBehavior(Notification.FOREGROUND_SERVICE_IMMEDIATE);
        }
        return builder.build();
    }

    private Notification.Builder silent(String text) {
        return new Notification.Builder(this, CHANNEL)
            .setSmallIcon(android.R.drawable.stat_notify_sync)
            .setContentTitle("Tether")
            .setContentText(text);
    }
}
