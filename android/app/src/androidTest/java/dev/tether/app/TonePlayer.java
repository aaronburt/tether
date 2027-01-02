package dev.tether.app;

import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.Service;
import android.content.Intent;
import android.media.AudioAttributes;
import android.media.AudioFormat;
import android.media.AudioTrack;
import android.os.IBinder;
import java.util.function.Consumer;

public class TonePlayer extends Service {
    static final int LEFT = 440;
    static final int RIGHT = 880;
    private static final int RATE = 48_000;
    private static final int LOUD = 8_000;
    private static final String CHANNEL = "tone";
    private static final String COMPONENT = "dev.tether.app.test/dev.tether.app.TonePlayer";

    private AudioTrack track;

    static void start(Consumer<String> shell) {
        shell.accept("am start-foreground-service -n " + COMPONENT);
    }

    static void stop(Consumer<String> shell) {
        shell.accept("am stopservice -n " + COMPONENT);
    }

    @Override
    public int onStartCommand(Intent intent, int flags, int startId) {
        getSystemService(NotificationManager.class).createNotificationChannel(
            new NotificationChannel(CHANNEL, CHANNEL, NotificationManager.IMPORTANCE_LOW));
        startForeground(1, new Notification.Builder(this, CHANNEL)
            .setSmallIcon(android.R.drawable.ic_media_play)
            .setContentTitle("Tone")
            .build());
        if (track == null) {
            track = tone();
            track.play();
        }
        return START_NOT_STICKY;
    }

    @Override
    public void onDestroy() {
        if (track != null) track.release();
        super.onDestroy();
    }

    @Override
    public IBinder onBind(Intent intent) {
        return null;
    }

    private static AudioTrack tone() {
        short[] second = new short[RATE * 2];
        for (int at = 0; at < RATE; at++) {
            second[at * 2] = (short) (LOUD * Math.sin(2 * Math.PI * LEFT * at / RATE));
            second[at * 2 + 1] = (short) (LOUD * Math.sin(2 * Math.PI * RIGHT * at / RATE));
        }
        AudioTrack track = new AudioTrack.Builder()
            .setAudioAttributes(new AudioAttributes.Builder()
                .setUsage(AudioAttributes.USAGE_MEDIA)
                .build())
            .setAudioFormat(new AudioFormat.Builder()
                .setEncoding(AudioFormat.ENCODING_PCM_16BIT)
                .setSampleRate(RATE)
                .setChannelMask(AudioFormat.CHANNEL_OUT_STEREO)
                .build())
            .setBufferSizeInBytes(second.length * 2)
            .setTransferMode(AudioTrack.MODE_STATIC)
            .build();
        track.write(second, 0, second.length);
        track.setLoopPoints(0, RATE, -1);
        return track;
    }
}
