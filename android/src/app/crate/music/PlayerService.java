package app.crate.music;

import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.app.Service;
import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;
import android.content.IntentFilter;
import android.content.pm.ServiceInfo;
import android.graphics.Bitmap;
import android.graphics.BitmapFactory;
import android.graphics.drawable.Icon;
import android.media.AudioManager;
import android.media.MediaMetadata;
import android.media.session.MediaSession;
import android.media.session.PlaybackState;
import android.net.wifi.WifiManager;
import android.os.Build;
import android.os.IBinder;
import android.os.PowerManager;
import android.webkit.CookieManager;
import java.io.InputStream;
import java.net.HttpURLConnection;
import java.net.URL;

/** Keeps music playing with the screen off, with controls on the lock screen. */
public class PlayerService extends Service {
    private static String title = "", artist = "", artUrl, artFor;
    private static boolean on;
    private static Bitmap art;
    private static PlayerService running;
    private static boolean starting;

    private MediaSession session;
    private PowerManager.WakeLock awake;
    private WifiManager.WifiLock wifi;
    private final BroadcastReceiver unplugged = new BroadcastReceiver() {
        @Override
        public void onReceive(Context c, Intent i) {
            page("if(cur&&!M.paused)toggle()");
        }
    };

    static void update(Context c, String newTitle, String newArtist, String newArt, boolean playing) {
        title = newTitle;
        artist = newArtist;
        artUrl = newArt;
        on = playing;
        if (running != null) running.draw();
        else if (playing && !starting) {
            try {
                c.startForegroundService(new Intent(c, PlayerService.class));
                starting = true;
            } catch (Exception e) {
                // Android refuses this while the app is hidden; the next change tries again.
            }
        }
    }

    static void end(Context c) {
        on = false;
        // A service that is still starting must reach startForeground before it can stop.
        if (running != null) running.stopSelf();
        else if (starting) title = null;
    }

    private static void page(String script) {
        if (MainActivity.open != null) MainActivity.open.run(script);
    }

    @Override
    public void onCreate() {
        super.onCreate();
        running = this;
        starting = false;
        getSystemService(NotificationManager.class).createNotificationChannel(
                new NotificationChannel("playing", "Now playing", NotificationManager.IMPORTANCE_LOW));
        session = new MediaSession(this, "Tessera");
        session.setCallback(new MediaSession.Callback() {
            @Override public void onPlay() { page("if(cur&&M.paused)toggle()"); }
            @Override public void onPause() { page("if(cur&&!M.paused)toggle()"); }
            @Override public void onSkipToNext() { page("skip(1)"); }
            @Override public void onSkipToPrevious() { page("skip(-1)"); }
        });
        session.setActive(true);
        awake = getSystemService(PowerManager.class).newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "crate:playing");
        awake.setReferenceCounted(false);
        wifi = ((WifiManager) getApplicationContext().getSystemService(WIFI_SERVICE)).createWifiLock(WifiManager.WIFI_MODE_FULL_HIGH_PERF, "crate:playing");
        wifi.setReferenceCounted(false);
        IntentFilter noisy = new IntentFilter(AudioManager.ACTION_AUDIO_BECOMING_NOISY);
        registerReceiver(unplugged, noisy);
    }

    @Override
    public int onStartCommand(Intent intent, int flags, int id) {
        String action = intent == null ? null : intent.getAction();
        if ("toggle".equals(action)) page("toggle()");
        else if ("next".equals(action)) page("skip(1)");
        else if ("previous".equals(action)) page("skip(-1)");
        boolean cancelled = title == null;
        if (cancelled) title = "";
        draw();
        if (cancelled || MainActivity.open == null) stopSelf();
        return START_NOT_STICKY;
    }

    private Notification.Action button(int icon, String name, String action) {
        PendingIntent tap = PendingIntent.getService(this, action.hashCode(),
                new Intent(this, PlayerService.class).setAction(action), PendingIntent.FLAG_IMMUTABLE);
        return new Notification.Action.Builder(Icon.createWithResource("android", icon), name, tap).build();
    }

    private void draw() {
        loadArt();
        session.setMetadata(new MediaMetadata.Builder()
                .putString(MediaMetadata.METADATA_KEY_TITLE, title)
                .putString(MediaMetadata.METADATA_KEY_ARTIST, artist)
                .putBitmap(MediaMetadata.METADATA_KEY_ALBUM_ART, art)
                .build());
        session.setPlaybackState(new PlaybackState.Builder()
                .setActions(PlaybackState.ACTION_PLAY | PlaybackState.ACTION_PAUSE | PlaybackState.ACTION_PLAY_PAUSE
                        | PlaybackState.ACTION_SKIP_TO_NEXT | PlaybackState.ACTION_SKIP_TO_PREVIOUS)
                .setState(on ? PlaybackState.STATE_PLAYING : PlaybackState.STATE_PAUSED,
                        PlaybackState.PLAYBACK_POSITION_UNKNOWN, on ? 1 : 0)
                .build());
        PendingIntent back = PendingIntent.getActivity(this, 0, new Intent(this, MainActivity.class), PendingIntent.FLAG_IMMUTABLE);
        Notification n = new Notification.Builder(this, "playing")
                .setSmallIcon(R.drawable.note)
                .setContentTitle(title)
                .setContentText(artist)
                .setLargeIcon(art)
                .setContentIntent(back)
                .setVisibility(Notification.VISIBILITY_PUBLIC)
                .setOnlyAlertOnce(true)
                .addAction(button(android.R.drawable.ic_media_previous, "Previous", "previous"))
                .addAction(button(on ? android.R.drawable.ic_media_pause : android.R.drawable.ic_media_play, on ? "Pause" : "Play", "toggle"))
                .addAction(button(android.R.drawable.ic_media_next, "Next", "next"))
                .setStyle(new Notification.MediaStyle().setMediaSession(session.getSessionToken()).setShowActionsInCompactView(0, 1, 2))
                .build();
        if (Build.VERSION.SDK_INT >= 29) startForeground(1, n, ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PLAYBACK);
        else startForeground(1, n);
        if (on) {
            awake.acquire(4 * 60 * 60 * 1000L);
            wifi.acquire();
        } else {
            if (awake.isHeld()) awake.release();
            if (wifi.isHeld()) wifi.release();
        }
    }

    private void loadArt() {
        final String url = artUrl;
        if (url == null ? artFor == null : url.equals(artFor)) return;
        artFor = url;
        art = null;
        if (url == null) return;
        final String cookie = CookieManager.getInstance().getCookie(url);
        new Thread(new Runnable() {
            public void run() {
                try {
                    HttpURLConnection c = (HttpURLConnection) new URL(url).openConnection();
                    c.setInstanceFollowRedirects(false);
                    c.setConnectTimeout(6000);
                    c.setReadTimeout(6000);
                    if (cookie != null) c.setRequestProperty("Cookie", cookie);
                    BitmapFactory.Options small = new BitmapFactory.Options();
                    small.inSampleSize = 2;
                    final Bitmap found;
                    try (InputStream in = c.getInputStream()) {
                        found = BitmapFactory.decodeStream(in, null, small);
                    }
                    new android.os.Handler(android.os.Looper.getMainLooper()).post(new Runnable() {
                        public void run() {
                            if (found == null || !url.equals(artFor)) return;
                            art = found;
                            if (running != null) running.draw();
                        }
                    });
                } catch (Exception e) {
                    // No cover: the notification shows without one.
                }
            }
        }).start();
    }

    @Override
    public void onDestroy() {
        running = null;
        unregisterReceiver(unplugged);
        if (awake.isHeld()) awake.release();
        if (wifi.isHeld()) wifi.release();
        session.release();
        super.onDestroy();
    }

    @Override
    public IBinder onBind(Intent intent) {
        return null;
    }
}
