package io.github.jaykaey.jai;

import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.Service;
import android.content.Intent;
import android.content.pm.ServiceInfo;
import android.os.IBinder;

/**
 * Keeps J.A.I. hearing while another app is in front: Android lets an app use the microphone in
 * the background only while a service of it runs in the foreground, with a notice that says so.
 * It does nothing else: his ears are the same threads of libjai.so as on the home screen.
 */
public class Ears extends Service {
    @Override
    public IBinder onBind(Intent intent) {
        return null;
    }

    @Override
    public int onStartCommand(Intent intent, int flags, int startId) {
        NotificationManager notices = getSystemService(NotificationManager.class);
        notices.createNotificationChannel(new NotificationChannel("ears", "Listening", NotificationManager.IMPORTANCE_MIN));
        Notification notice = new Notification.Builder(this, "ears")
                .setContentTitle("J.A.I. is listening")
                .setContentText("Say his name, Sir.")
                .setSmallIcon(getApplicationInfo().icon)
                .setOngoing(true)
                .build();
        try {
            startForeground(1, notice, ServiceInfo.FOREGROUND_SERVICE_TYPE_MICROPHONE);
        } catch (RuntimeException notInFront) {
            // (Android allows it only while he is in front. Without it he hears while he is.)
            stopSelf();
        }
        // (Started again without his process it would hear nothing: it comes back with the home screen.)
        return START_NOT_STICKY;
    }
}
