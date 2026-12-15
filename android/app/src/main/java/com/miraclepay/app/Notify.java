// MiraclePay v0.0.1 — Notify.java
// Clean-room implementation. Original code written for MiraclePay.
package com.miraclepay.app;

import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.content.Context;
import android.content.Intent;
import android.os.Build;

import androidx.core.app.NotificationCompat;

/**
 * Notification plumbing for the forwarder (Wave 42 + Challenge W7).
 *
 * <p>Two channels:
 * <ul>
 *   <li>{@link #CHANNEL_FORWARDING} — low importance, for the
 *       foreground notification WorkManager shows while a forward
 *       runs as a foreground (dataSync) execution. Forwarding status
 *       must never buzz the phone.</li>
 *   <li>{@link #CHANNEL_ALERTS} — default importance, for permanent
 *       forwarding failures only (Challenge Wave 7). A message that
 *       will never reach the server without the user's intervention
 *       is worth one visible alert; transient retries are not.</li>
 * </ul>
 */
final class Notify {

    /** Channel for forwarding/foreground notifications. */
    static final String CHANNEL_FORWARDING = "forwarding";

    /** Channel for permanent-failure alerts (Challenge Wave 7). */
    static final String CHANNEL_ALERTS = "alerts";

    /** Id of the worker's foreground notification. */
    static final int FOREGROUND_NOTIFICATION_ID = 4201;

    /** Id of the permanent-failure alert notification. */
    static final int FAILURE_NOTIFICATION_ID = 4202;

    private Notify() {
    }

    /** Create the channels (idempotent; required on Android 8+). */
    static void ensureChannel(Context context) {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.O) {
            return;
        }
        NotificationManager manager =
                (NotificationManager) context.getSystemService(Context.NOTIFICATION_SERVICE);
        if (manager == null) {
            return;
        }
        if (manager.getNotificationChannel(CHANNEL_FORWARDING) == null) {
            NotificationChannel channel = new NotificationChannel(
                    CHANNEL_FORWARDING,
                    context.getString(R.string.notify_channel_name),
                    NotificationManager.IMPORTANCE_LOW);
            channel.setDescription(context.getString(R.string.notify_channel_description));
            manager.createNotificationChannel(channel);
        }
        if (manager.getNotificationChannel(CHANNEL_ALERTS) == null) {
            NotificationChannel channel = new NotificationChannel(
                    CHANNEL_ALERTS,
                    context.getString(R.string.notify_alerts_channel_name),
                    NotificationManager.IMPORTANCE_DEFAULT);
            channel.setDescription(
                    context.getString(R.string.notify_alerts_channel_description));
            manager.createNotificationChannel(channel);
        }
    }

    /** The quiet notification used for foreground execution. */
    static Notification foregroundNotification(Context context) {
        ensureChannel(context);
        return new NotificationCompat.Builder(context, CHANNEL_FORWARDING)
                .setContentTitle(context.getString(R.string.app_name))
                .setContentText(context.getString(R.string.notify_forwarding_text))
                .setSmallIcon(R.drawable.ic_stat_miraclepay)
                .setOngoing(true)
                .setPriority(NotificationCompat.PRIORITY_LOW)
                .build();
    }

    /**
     * Post a permanent-failure alert (Challenge Wave 7). Callers must
     * only invoke this on permanent failure paths — never for a
     * transient error WorkManager will retry. Tapping the alert opens
     * the main screen, where the outbox shows the failed entry.
     */
    static void notifyFailure(Context context, String reason) {
        ensureChannel(context);
        NotificationManager manager =
                (NotificationManager) context.getSystemService(Context.NOTIFICATION_SERVICE);
        if (manager == null) {
            return;
        }
        Intent intent = new Intent(context, MainActivity.class);
        intent.setFlags(Intent.FLAG_ACTIVITY_NEW_TASK | Intent.FLAG_ACTIVITY_CLEAR_TOP);
        PendingIntent pendingIntent = PendingIntent.getActivity(
                context, 0, intent,
                PendingIntent.FLAG_UPDATE_CURRENT | PendingIntent.FLAG_IMMUTABLE);
        String text = reason == null ? "" : reason;
        Notification notification = new NotificationCompat.Builder(context, CHANNEL_ALERTS)
                .setContentTitle(context.getString(R.string.notify_failure_title))
                .setContentText(text)
                .setStyle(new NotificationCompat.BigTextStyle().bigText(text))
                .setSmallIcon(R.drawable.ic_stat_miraclepay)
                .setContentIntent(pendingIntent)
                .setAutoCancel(true)
                .setPriority(NotificationCompat.PRIORITY_DEFAULT)
                .build();
        manager.notify(FAILURE_NOTIFICATION_ID, notification);
    }
}
