package dev.tether.app;

import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.Service;
import android.content.Intent;
import android.os.Handler;
import android.os.IBinder;
import android.os.Looper;

public class SilentNotifier extends Service {
    private static final String CHANNEL = "silent";
    private static final int WORKER = 1;
    private static final int LEFT_BEHIND = 2;
    private static final int WORKING_MS = 1_000;
    private static final int LINGERING_MS = 1_000;

    private final Handler handler = new Handler(Looper.getMainLooper());

    @Override
    public int onStartCommand(Intent intent, int flags, int startId) {
        NotificationManager manager = getSystemService(NotificationManager.class);
        manager.createNotificationChannel(
            new NotificationChannel(CHANNEL, CHANNEL, NotificationManager.IMPORTANCE_LOW));
        startForeground(WORKER, silent(intent.getStringExtra("brief")));
        manager.notify(LEFT_BEHIND, silent(intent.getStringExtra("lasting")));
        handler.postDelayed(() -> stopForeground(STOP_FOREGROUND_DETACH), WORKING_MS);
        handler.postDelayed(() -> {
            manager.cancel(WORKER);
            stopSelf();
        }, WORKING_MS + LINGERING_MS);
        return START_NOT_STICKY;
    }

    @Override
    public IBinder onBind(Intent intent) {
        return null;
    }

    private Notification silent(String text) {
        return new Notification.Builder(this, CHANNEL)
            .setSmallIcon(android.R.drawable.stat_notify_sync)
            .setContentTitle("Tether")
            .setContentText(text)
            .build();
    }
}
