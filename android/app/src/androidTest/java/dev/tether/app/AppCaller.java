package dev.tether.app;

import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.app.Person;
import android.app.Service;
import android.content.ComponentName;
import android.content.Intent;
import android.net.Uri;
import android.os.Bundle;
import android.os.Handler;
import android.os.IBinder;
import android.os.Looper;
import android.telecom.PhoneAccount;
import android.telecom.PhoneAccountHandle;
import android.telecom.TelecomManager;

public class AppCaller extends Service {
    private static final String CHANNEL = "calls";
    private static final int CALL = 5;
    private static final int RINGING_MS = 8_000;

    private final Handler handler = new Handler(Looper.getMainLooper());

    @Override
    public int onStartCommand(Intent intent, int flags, int startId) {
        String caller = intent.getStringExtra("caller");
        getSystemService(NotificationManager.class).createNotificationChannel(
            new NotificationChannel(CHANNEL, CHANNEL, NotificationManager.IMPORTANCE_HIGH));
        startForeground(CALL, notice().setContentTitle("Tether").build());
        AppCallConnections.onRinging = () -> startForeground(CALL, ringing(caller));
        ring();
        handler.postDelayed(() -> {
            AppCallConnections.hangUp();
            stopForeground(STOP_FOREGROUND_REMOVE);
            stopSelf();
        }, RINGING_MS);
        return START_NOT_STICKY;
    }

    @Override
    public IBinder onBind(Intent intent) {
        return null;
    }

    private void ring() {
        TelecomManager telecom = getSystemService(TelecomManager.class);
        PhoneAccountHandle account = new PhoneAccountHandle(
            new ComponentName(this, AppCallConnections.class), CHANNEL);
        telecom.registerPhoneAccount(PhoneAccount.builder(account, "Test calls")
            .setCapabilities(PhoneAccount.CAPABILITY_SELF_MANAGED)
            .build());
        Bundle extras = new Bundle();
        extras.putParcelable(TelecomManager.EXTRA_INCOMING_CALL_ADDRESS,
            Uri.fromParts(PhoneAccount.SCHEME_TEL, "5550103", null));
        telecom.addNewIncomingCall(account, extras);
    }

    private Notification ringing(String caller) {
        PendingIntent press = PendingIntent.getBroadcast(this, 0,
            new Intent("dev.tether.app.test.CALL").setPackage(getPackageName()),
            PendingIntent.FLAG_IMMUTABLE);
        Person person = new Person.Builder().setName(caller).build();
        return notice()
            .setContentText("Incoming voice call")
            .setCategory(Notification.CATEGORY_CALL)
            .setStyle(Notification.CallStyle.forIncomingCall(person, press, press))
            .build();
    }

    private Notification.Builder notice() {
        return new Notification.Builder(this, CHANNEL)
            .setSmallIcon(android.R.drawable.stat_sys_phone_call)
            .setForegroundServiceBehavior(Notification.FOREGROUND_SERVICE_IMMEDIATE);
    }
}
