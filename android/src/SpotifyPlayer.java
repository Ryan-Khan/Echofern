package io.github.ryankhan.echofern;

import android.app.*;
import android.content.Intent;
import android.net.Uri;
import android.os.*;
import android.view.*;
import android.webkit.*;
import java.io.*;
import java.util.*;
import java.util.concurrent.*;
import java.util.function.Consumer;
import org.json.*;

// The SDK owns decoding and DRM. Playback commands always target a specific
// device. Using an existing Connect device needs an explicit action.
final class SpotifyPlayer {
    private static final String ORIGIN = "https://appassets.androidplatform.net";
    private final Activity host;
    private final Handler main;
    private final SpotifySync api;
    private final Runnable refresh;
    private final Consumer<String> notice;
    private final ExecutorService network = Executors.newSingleThreadExecutor();
    private WebView browser;
    private String device;
    private volatile int epoch;
    private long started, polled, observed;
    private boolean polling, tokenPending, sent, reading;
    private int position;
    private List<String> queue;
    SpotifySync.TrackItem track;
    boolean playing;
    boolean active() { return track != null; }
    boolean embedded() { return browser != null; }
    int position() {
        long elapsed = playing ? SystemClock.elapsedRealtime() - observed : 0;
        return (int)Math.min(track.durationMs, position + elapsed);
    }

    SpotifyPlayer(Activity host, Handler main, SpotifySync api, Runnable refresh, Consumer<String> notice) {
        this.host = host;
        this.main = main;
        this.api = api;
        this.refresh = refresh;
        this.notice = notice;
    }

    void attach() {
        if (browser == null) return;
        if (browser.getParent() instanceof ViewGroup) ((ViewGroup)browser.getParent()).removeView(browser);
        host.addContentView(browser, new ViewGroup.LayoutParams(1,1));
    }

    void start(SpotifySync.TrackItem item, List<String> uris) {
        stop();
        if (!item.uri.matches("spotify:track:[A-Za-z0-9]+")) { notice.accept("Invalid Spotify song."); return; }
        track = item;
        queue = uris;
        position = 0;
        started = SystemClock.elapsedRealtime();
        refresh.run();
        int request = epoch;
        try (InputStream stream = host.getAssets().open("playback.html");
             Scanner scanner = new Scanner(stream, "UTF-8")) {
            String html = scanner.useDelimiter("\\A").next();
            browser = new WebView(host);
            attach();
            browser.setImportantForAccessibility(View.IMPORTANT_FOR_ACCESSIBILITY_NO);
            WebSettings settings = browser.getSettings();
            settings.setAllowFileAccess(false);
            settings.setAllowContentAccess(false);
            settings.setJavaScriptEnabled(true);
            settings.setDomStorageEnabled(true);
            settings.setMediaPlaybackRequiresUserGesture(false);
            browser.setWebViewClient(new WebViewClient() {
                @Override public boolean shouldOverrideUrlLoading(WebView v, WebResourceRequest r) {
                    return r.isForMainFrame() || !"https".equals(r.getUrl().getScheme());
                }
                @Override public boolean onRenderProcessGone(WebView v, RenderProcessGoneDetail d) {
                    if (epoch == request) fallback("Spotify’s player closed.");
                    return true;
                }
            });
            browser.setWebChromeClient(new WebChromeClient() {
                @Override public void onPermissionRequest(PermissionRequest r) {
                    Uri origin = r.getOrigin();
                    if (request == epoch && "https".equals(origin.getScheme())
                            && Arrays.asList("appassets.androidplatform.net","sdk.scdn.co").contains(origin.getHost())
                            && Arrays.asList(r.getResources()).contains(PermissionRequest.RESOURCE_PROTECTED_MEDIA_ID))
                        r.grant(new String[]{PermissionRequest.RESOURCE_PROTECTED_MEDIA_ID});
                    else r.deny();
                }
            });
            browser.loadDataWithBaseURL(ORIGIN + "/", html, "text/html", "UTF-8", null);
        } catch (Exception e) { fallback("This device can’t load Spotify’s web player."); }
    }

    private boolean trusted() { return browser != null && (ORIGIN + "/").equals(browser.getUrl()); }

    void tick() {
        long now = SystemClock.elapsedRealtime();
        if (!active()) return;
        if (embedded() && device == null && now-started > 15000) {
            fallback("Spotify’s player didn’t start on this device.");
            return;
        }
        int request = epoch;
        if (trusted() && !reading) {
            reading = true;
            browser.evaluateJavascript("typeof bridge === 'undefined' ? null : bridge.status()", json -> {
                if (epoch != request) return;
                reading = false;
                if (json == null || json.equals("null")) return;
                try {
                    JSONArray status = new JSONArray(json);
                    if (!status.getString(1).isEmpty()) { fallback("Spotify’s web player is unavailable."); return; }
                    if (status.getBoolean(2) && !tokenPending) supplyToken(request);
                    if (device == null && !status.getString(0).isEmpty()) {
                        device = status.getString(0);
                        sendQueue();
                    }
                } catch (JSONException e) { fallback("Invalid player response."); }
            });
        }
        if (sent && !polling && now - polled >= 5000) {
            polled = now;
            polling = true;
            network.execute(() -> {
                try {
                    JSONObject state = api.control("GET", "", null);
                    main.post(() -> {
                        if (request != epoch) return;
                        polling = false;
                        if (state == null || !device.equals(state.optJSONObject("device") == null ? null :
                                state.optJSONObject("device").optString("id"))) {
                            stop();
                            return;
                        }
                        JSONObject current = state.optJSONObject("item");
                        if (current == null) { stop(); return; }
                        track = api.parseTrack(current);
                        position = state.optInt("progress_ms",0);
                        observed = SystemClock.elapsedRealtime();
                        playing = state.optBoolean("is_playing");
                        if (!track.coverUrl.isEmpty() && api.getCachedArt(track.coverUrl) == null) {
                            String url = track.coverUrl;
                            network.execute(() -> {
                                if (api.fetchArt(url) != null) main.post(() -> { if (request == epoch) refresh.run(); });
                            });
                        }
                        refresh.run();
                    });
                } catch (Exception e) { error(request, e); }
            });
        }
    }

    private void supplyToken(int request) {
        tokenPending = true;
        network.execute(() -> {
            try {
                String token = api.playbackToken();
                main.post(() -> {
                    if (epoch != request || !trusted()) return;
                    browser.evaluateJavascript("bridge.supply(" + JSONObject.quote(token) + ")", null);
                    tokenPending = false;
                });
            } catch (Exception e) { error(request, e); }
        });
    }

    private void fallback(String message) {
        SpotifySync.TrackItem item = track;
        List<String> songs = queue;
        stop();
        if (item == null || host.isFinishing() || host.isDestroyed()) return;
        new AlertDialog.Builder(host).setTitle("Play with Spotify")
            .setMessage(message + " With Premium you can use the currently active Spotify Connect device.")
            .setPositiveButton("Use Connect", (d,w) -> {
                track = item;
                queue = songs;
                position = 0;
                refresh.run();
                sendQueue();
            }).setNeutralButton("Open Spotify", (d,w) -> {
                try { host.startActivity(new Intent(Intent.ACTION_VIEW, Uri.parse("https://open.spotify.com/track/" + item.uri.substring(14)))); }
                catch (Exception e) { notice.accept("No app could open Spotify."); }
            }).setNegativeButton("Cancel", null).show();
    }

    private void sendQueue() {
        int request = epoch;
        String target = device;
        List<String> songs = queue;
        network.execute(() -> {
            try {
                String id = target;
                if (id == null) {
                    JSONObject state = api.control("GET","",null);
                    JSONObject current = state == null ? null : state.optJSONObject("device");
                    if (current == null || current.isNull("id"))
                        throw new IOException("Start Spotify on a device before using Connect.");
                    id = current.getString("id");
                }
                if (request != epoch) return;
                api.control("PUT","/play?device_id=" + Uri.encode(id),new JSONObject().put("uris",new JSONArray(songs)));
                String confirmed = id;
                main.post(() -> {
                    if (request != epoch) return;
                    device = confirmed;
                    sent = playing = true;
                    observed = SystemClock.elapsedRealtime();
                    polled = observed - 3500;
                    refresh.run();
                });
            } catch (Exception e) { error(request, e); }
        });
    }

    void toggle() { command(playing ? "pause" : "play"); }
    void command(String action) {
        if (!sent) return;
        String endpoint = "/" + action + (action.contains("?") ? "&" : "?") + "device_id=" + Uri.encode(device);
        int request = epoch;
        network.execute(() -> {
            try {
                if (request != epoch) return;
                api.control(action.equals("next") || action.equals("previous") ? "POST" : "PUT",endpoint,null);
                main.post(() -> { if (request == epoch) polled = SystemClock.elapsedRealtime() - 4300; });
            } catch (Exception e) { error(request, e); }
        });
    }

    private void error(int request, Exception e) {
        main.post(() -> {
            if (request != epoch) return;
            String msg = e instanceof IOException && e.getMessage() != null ? e.getMessage() : "Playback failed.";
            if (embedded() && !sent) fallback(msg);
            else { stop(); notice.accept(msg); }
        });
    }

    void stop() {
        epoch++;
        if (browser != null) {
            if (browser.getParent() instanceof ViewGroup) ((ViewGroup)browser.getParent()).removeView(browser);
            browser.destroy();
            browser = null;
        }
        device = null;
        track = null;
        queue = null;
        playing = sent = tokenPending = polling = reading = false;
        refresh.run();
    }

    void destroy() { stop(); network.shutdownNow(); }
}
