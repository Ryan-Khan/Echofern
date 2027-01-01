package io.github.ryankhan.echofern;

import android.app.*;
import android.content.*;
import android.media.*;
import android.media.session.*;
import android.net.Uri;
import android.os.*;
import android.provider.OpenableColumns;
import android.database.Cursor;
import org.json.JSONArray;
import java.util.*;

public final class Player extends Service {
    final class Link extends Binder { Player get() { return Player.this; } }
    final ArrayList<Uri> tracks = new ArrayList<>();
    final HashMap<Uri,String> titles = new HashMap<>();
    final Set<String> hearts = new HashSet<>();
    Runnable notifyUI;
    MediaPlayer audio;
    MediaSession session;
    AudioManager manager;
    AudioFocusRequest focus;
    boolean ready, repeat, shuffle, resume;
    int index = -1;
    String error = "";
    final AudioAttributes attributes = new AudioAttributes.Builder().setUsage(AudioAttributes.USAGE_MEDIA)
        .setContentType(AudioAttributes.CONTENT_TYPE_MUSIC).build();
    final BroadcastReceiver unplugged = new BroadcastReceiver() {
        public void onReceive(Context c, Intent i) { pause(); }
    };

    public IBinder onBind(Intent intent) { return new Link(); }
    SharedPreferences prefs() { return getSharedPreferences("library", MODE_PRIVATE); }
    public void onCreate() {
        super.onCreate();
        manager = getSystemService(AudioManager.class);
        focus = new AudioFocusRequest.Builder(AudioManager.AUDIOFOCUS_GAIN).setAudioAttributes(attributes)
            .setOnAudioFocusChangeListener(change -> {
                if (change == AudioManager.AUDIOFOCUS_GAIN && resume) play();
                if (change < 0) {
                    boolean transientLoss = change != AudioManager.AUDIOFOCUS_LOSS && playing();
                    pause();
                    resume = transientLoss;
                }
            }).build();
        session = new MediaSession(this, "Echofern");
        session.setCallback(new MediaSession.Callback() {
            public void onPlay() { play(); }
            public void onPause() { pause(); }
            public void onSkipToNext() { skip(1); }
            public void onSkipToPrevious() { skip(-1); }
            public void onSeekTo(long ms) { if (ready) audio.seekTo((int)ms); }
            public void onStop() { stopPlayer(); }
        });
        getSystemService(NotificationManager.class).createNotificationChannel(
            new NotificationChannel("music","Playback",NotificationManager.IMPORTANCE_LOW));
        IntentFilter filter = new IntentFilter(AudioManager.ACTION_AUDIO_BECOMING_NOISY);
        if (Build.VERSION.SDK_INT >= 33) registerReceiver(unplugged, filter, RECEIVER_NOT_EXPORTED);
        else registerReceiver(unplugged, filter);
        hearts.addAll(prefs().getStringSet("hearts",Collections.emptySet()));
        try {
            JSONArray list = new JSONArray(prefs().getString("tracks","[]"));
            for (int i=0; i<list.length(); i++) add(Uri.parse(list.getString(i)));
        } catch (org.json.JSONException ignored) { error = "Couldn’t restore your list."; }
    }
    void add(Uri uri) {
        if (!"content".equals(uri.getScheme()) || tracks.contains(uri)) return;
        String name = uri.getLastPathSegment();
        try (Cursor c = getContentResolver().query(uri,new String[]{OpenableColumns.DISPLAY_NAME},null,null,null)) {
            if (c != null && c.moveToFirst()) name = c.getString(0);
        } catch (RuntimeException e) { error = "Choose the missing file again."; }
        titles.put(uri, name == null ? "Audio" : name.replaceFirst("(?i)\\.[a-z0-9]{2,5}$",""));
        tracks.add(uri);
    }
    void save() {
        JSONArray list = new JSONArray();
        for (Uri uri:tracks) list.put(uri.toString());
        prefs().edit().putString("tracks", list.toString()).putStringSet("hearts", new HashSet<>(hearts)).apply();
        changed();
    }
    void remove(Uri uri) {
        int i = tracks.indexOf(uri);
        if (i < 0) return;
        if (index == i) stopPlayer();
        else if (i < index) index--;
        tracks.remove(i);
        titles.remove(uri);
        hearts.remove(uri.toString());
        try { getContentResolver().releasePersistableUriPermission(uri,Intent.FLAG_GRANT_READ_URI_PERMISSION); }
        catch (SecurityException ignored) {}
        save();
    }
    void changed() { if (notifyUI != null) notifyUI.run(); }
    boolean playing() { return ready && audio.isPlaying(); }
    Uri current() { return index >= 0 ? tracks.get(index) : null; }
    String title() { return index >= 0 ? titles.get(current()) : "Nothing playing"; }
    void select(int i) {
        if (i < 0 || i >= tracks.size()) return;
        startForegroundService(new Intent(this,Player.class));
        release();
        index = i;
        error = "";
        audio = new MediaPlayer();
        update();
        try {
            audio.setAudioAttributes(attributes);
            audio.setOnPreparedListener(mp -> { if (mp == audio) { ready = true; play(); } });
            audio.setOnCompletionListener(mp -> { if (repeat) select(index); else skip(1); });
            audio.setOnErrorListener((mp,w,e) -> { if (mp == audio) failed(); return true; });
            audio.setDataSource(this, current());
            audio.prepareAsync();
        } catch (Exception e) { failed(); }
    }
    void failed() { error = "Can’t play this file. Try adding it again."; stopPlayer(); }
    void skip(int step) {
        int n = tracks.size();
        if (n == 0) return;
        if (shuffle && n > 1 && step == 1) step += new Random().nextInt(n-1);
        select(index < 0 ? 0 : (index + step + n) % n);
    }
    void play() {
        if (index < 0) { select(0); return; }
        if (!ready) return;
        resume = false;
        if (manager.requestAudioFocus(focus) == AudioManager.AUDIOFOCUS_REQUEST_GRANTED) {
            error = "";
            audio.start();
        } else error = "Audio is busy. Try again.";
        update();
    }
    void pause() {
        resume = false;
        if (playing()) { audio.pause(); update(); }
    }
    void toggle() { if (playing()) pause(); else play(); }
    PendingIntent command(String name) {
        return PendingIntent.getService(this,0,new Intent(this,Player.class).setAction(name),PendingIntent.FLAG_IMMUTABLE);
    }
    public int onStartCommand(Intent intent, int flags, int id) {
        String cmd = intent == null ? null : intent.getAction();
        if ("toggle".equals(cmd)) toggle();
        if ("prev".equals(cmd)) skip(-1);
        if ("next".equals(cmd)) skip(1);
        if ("stop".equals(cmd)) stopPlayer();
        return START_NOT_STICKY;
    }
    void update() {
        boolean active = playing();
        session.setActive(true);
        session.setMetadata(new MediaMetadata.Builder().putString(MediaMetadata.METADATA_KEY_TITLE,title())
            .putLong(MediaMetadata.METADATA_KEY_DURATION,ready ? audio.getDuration() : -1).build());
        session.setPlaybackState(new PlaybackState.Builder().setActions(PlaybackState.ACTION_PLAY | PlaybackState.ACTION_PAUSE |
            PlaybackState.ACTION_SKIP_TO_NEXT | PlaybackState.ACTION_SKIP_TO_PREVIOUS | PlaybackState.ACTION_SEEK_TO | PlaybackState.ACTION_STOP)
            .setState(!ready ? PlaybackState.STATE_BUFFERING : active ? PlaybackState.STATE_PLAYING : PlaybackState.STATE_PAUSED,
                ready ? audio.getCurrentPosition() : 0,active ? 1 : 0).build());
        Notification note = new Notification.Builder(this,"music").setSmallIcon(android.R.drawable.ic_media_play)
            .setContentTitle(title()).setContentText("Echofern").setOngoing(active)
            .setStyle(new Notification.MediaStyle().setMediaSession(session.getSessionToken()).setShowActionsInCompactView(0,1,2))
            .setContentIntent(PendingIntent.getActivity(this,0,new Intent(this,Home.class),PendingIntent.FLAG_IMMUTABLE))
            .addAction(android.R.drawable.ic_media_previous,"Previous",command("prev"))
            .addAction(active ? android.R.drawable.ic_media_pause : android.R.drawable.ic_media_play,active ? "Pause" : "Play",command("toggle"))
            .addAction(android.R.drawable.ic_media_next,"Next",command("next"))
            .addAction(android.R.drawable.ic_delete,"Stop",command("stop")).build();
        startForeground(1,note);
        changed();
    }
    void release() {
        ready = resume = false;
        if (audio != null) audio.release();
        audio = null;
        manager.abandonAudioFocusRequest(focus);
    }
    void stopPlayer() {
        release();
        index = -1;
        session.setActive(false);
        stopForeground(STOP_FOREGROUND_REMOVE);
        stopSelf();
        changed();
    }
    public void onDestroy() {
        unregisterReceiver(unplugged);
        release();
        session.release();
        super.onDestroy();
    }
}
