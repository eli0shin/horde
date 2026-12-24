package com.eli0shin.horde;

import android.app.Service;
import android.content.Context;
import android.content.Intent;
import android.os.Handler;
import android.os.IBinder;
import android.os.Looper;

// Android 15 and later cut an app's network, and end its open sockets, 5 s after it leaves the screen
// unless one of its services is running.
public final class KeepConnection extends Service {
    private static final Handler MAIN = new Handler(Looper.getMainLooper());
    private static final Runnable OVER = HordeView::letGo;

    static void start(Context context, long ms) {
        MAIN.removeCallbacks(OVER);
        try {
            context.startService(new Intent(context, KeepConnection.class));
            MAIN.postDelayed(OVER, ms);
        } catch (IllegalStateException e) {
            HordeView.letGo();
        }
    }

    static void stop(Context context) {
        MAIN.removeCallbacks(OVER);
        context.stopService(new Intent(context, KeepConnection.class));
    }

    @Override
    public int onStartCommand(Intent intent, int flags, int id) {
        return START_NOT_STICKY;
    }

    @Override
    public IBinder onBind(Intent intent) {
        return null;
    }
}
