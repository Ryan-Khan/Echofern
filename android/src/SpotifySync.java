package io.github.ryankhan.echofern;

import android.content.*;
import android.graphics.*;
import android.net.Uri;
import android.util.Base64;
import android.util.LruCache;
import org.json.*;
import java.io.*;
import java.net.*;
import java.nio.charset.StandardCharsets;
import java.security.*;
import java.util.*;

/**
 * Official Spotify Web API + OAuth 2.0 PKCE client for Echofern Android.
 * Zero external dependencies — pure Android SDK + HttpURLConnection + LruCache.
 */
final class SpotifySync {
    static final String REDIRECT_URI = "echofern://callback";
    static final String SCOPES = "streaming user-read-email user-read-playback-state user-modify-playback-state user-read-private user-library-read playlist-read-private playlist-read-collaborative";

    static final class TrackItem {
        final String uri;
        final String title;
        final String artist;
        final String album;
        final String coverUrl;
        final long durationMs;
        TrackItem(String uri, String title, String artist, String album, String coverUrl, long durationMs) {
            this.uri = uri;
            this.title = title;
            this.artist = artist;
            this.album = album;
            this.coverUrl = coverUrl;
            this.durationMs = durationMs;
        }
        JSONObject toJson() throws JSONException {
            JSONObject o = new JSONObject();
            o.put("uri", uri);
            o.put("title", title);
            o.put("artist", artist);
            o.put("album", album);
            o.put("coverUrl", coverUrl);
            o.put("durationMs", durationMs);
            return o;
        }
        static TrackItem fromJson(JSONObject o) {
            return new TrackItem(
                o.optString("uri"), o.optString("title"), o.optString("artist"),
                o.optString("album"), o.optString("coverUrl"), o.optLong("durationMs")
            );
        }
    }

    private final SharedPreferences prefs;
    private final LruCache<String, Bitmap> artCache = new LruCache<>(64);
    final List<TrackItem> likedTracks = new ArrayList<>();
    final List<String> playlistNames = new ArrayList<>();
    String displayName = "";
    String lastStatus = "Not connected";

    SpotifySync(Context ctx) {
        prefs = ctx.getSharedPreferences("spotify_sync", Context.MODE_PRIVATE);
        displayName = prefs.getString("display_name", "");
        loadCache();
        if (isConnected()) {
            lastStatus = (displayName.isEmpty() ? "Connected" : displayName) + " \u00b7 " + likedTracks.size() + " liked";
        }
    }

    boolean isConnected() {
        return !prefs.getString("access_token", "").isEmpty()
            || !prefs.getString("refresh_token", "").isEmpty();
    }

    String getClientId() { return prefs.getString("client_id", ""); }
    void setClientId(String id) { prefs.edit().putString("client_id", id == null ? "" : id.trim()).apply(); }

    synchronized void disconnect() {
        prefs.edit()
            .remove("access_token").remove("scopes")
            .remove("refresh_token")
            .remove("expires_at")
            .remove("display_name")
            .remove("verifier")
            .remove("state")
            .apply();
        displayName = "";
        lastStatus = "Not connected";
    }

    // Build official OAuth 2.0 PKCE authorize URL
    Uri buildAuthUri(String clientId) throws Exception {
        setClientId(clientId);
        byte[] raw = new byte[48];
        new SecureRandom().nextBytes(raw);
        String verifier = Base64.encodeToString(raw, Base64.URL_SAFE | Base64.NO_WRAP | Base64.NO_PADDING);
        byte[] hash = MessageDigest.getInstance("SHA-256").digest(verifier.getBytes(StandardCharsets.US_ASCII));
        String challenge = Base64.encodeToString(hash, Base64.URL_SAFE | Base64.NO_WRAP | Base64.NO_PADDING);
        byte[] sraw = new byte[16];
        new SecureRandom().nextBytes(sraw);
        String state = Base64.encodeToString(sraw, Base64.URL_SAFE | Base64.NO_WRAP | Base64.NO_PADDING);
        prefs.edit().putString("verifier", verifier).putString("state", state).apply();

        return Uri.parse("https://accounts.spotify.com/authorize").buildUpon()
            .appendQueryParameter("client_id", clientId.trim())
            .appendQueryParameter("response_type", "code")
            .appendQueryParameter("redirect_uri", REDIRECT_URI)
            .appendQueryParameter("code_challenge_method", "S256")
            .appendQueryParameter("code_challenge", challenge)
            .appendQueryParameter("state", state)
            .appendQueryParameter("scope", SCOPES)
            .build();
    }

    // Exchange authorization code for tokens (runs on background thread)
    synchronized boolean handleCallback(Uri callback) throws Exception {
        if (callback == null || !"callback".equals(callback.getHost()) || !"echofern".equals(callback.getScheme())) return false;
        String err = callback.getQueryParameter("error");
        if (err != null) throw new IOException("Spotify sign-in cancelled: " + err);
        String code = callback.getQueryParameter("code");
        String state = callback.getQueryParameter("state");
        String expectedState = prefs.getString("state", "");
        if (code == null || code.isEmpty()) return false;
        if (expectedState.isEmpty() || !expectedState.equals(state)) {
            throw new IOException("OAuth state mismatch");
        }
        String verifier = prefs.getString("verifier", "");
        if (verifier.isEmpty()) throw new IOException("Missing sign-in verifier");
        String clientId = getClientId();
        String form = "grant_type=authorization_code"
            + "&code=" + enc(code)
            + "&redirect_uri=" + enc(REDIRECT_URI)
            + "&client_id=" + enc(clientId)
            + "&code_verifier=" + enc(verifier);
        tokenRequest(form);
        prefs.edit().remove("verifier").remove("state").apply();
        return true;
    }

    private synchronized void refreshTokenIfNeeded() throws Exception {
        long expiresAt = prefs.getLong("expires_at", 0);
        if (!prefs.getString("access_token", "").isEmpty() && System.currentTimeMillis() < expiresAt - 30_000) {
            return;
        }
        String refresh = prefs.getString("refresh_token", "");
        String clientId = getClientId();
        if (refresh.isEmpty() || clientId.isEmpty()) throw new IOException("Reconnect Spotify");
        String form = "grant_type=refresh_token"
            + "&refresh_token=" + enc(refresh)
            + "&client_id=" + enc(clientId);
        tokenRequest(form);
    }

    private void tokenRequest(String form) throws Exception {
        HttpURLConnection con = (HttpURLConnection) new URL("https://accounts.spotify.com/api/token").openConnection();
        con.setRequestMethod("POST");
        con.setRequestProperty("Content-Type", "application/x-www-form-urlencoded");
        con.setConnectTimeout(10000);
        con.setReadTimeout(12000);
        con.setDoOutput(true);
        try (OutputStream os = con.getOutputStream()) {
            os.write(form.getBytes(StandardCharsets.UTF_8));
        }
        int code = con.getResponseCode();
        String body = readAll(code >= 200 && code < 300 ? con.getInputStream() : con.getErrorStream());
        con.disconnect();
        if (code < 200 || code >= 300) throw new IOException("Spotify token error HTTP " + code);
        JSONObject j = new JSONObject(body);
        SharedPreferences.Editor ed = prefs.edit();
        if (j.has("scope")) ed.putString("scopes", j.getString("scope"));
        else if (form.startsWith("grant_type=authorization_code")) ed.putString("scopes", SCOPES);
        ed.putString("access_token", j.getString("access_token"));
        if (j.has("refresh_token")) ed.putString("refresh_token", j.getString("refresh_token"));
        long expiresIn = j.optLong("expires_in", 3600);
        ed.putLong("expires_at", System.currentTimeMillis() + expiresIn * 1000L);
        ed.apply();
    }

    private JSONObject apiGet(String url) throws Exception {
        refreshTokenIfNeeded();
        String token = prefs.getString("access_token", "");
        HttpURLConnection con = (HttpURLConnection) new URL(url).openConnection();
        con.setRequestProperty("Authorization", "Bearer " + token);
        con.setConnectTimeout(10000);
        con.setReadTimeout(12000);
        int code = con.getResponseCode();
        String body = readAll(code >= 200 && code < 300 ? con.getInputStream() : con.getErrorStream());
        con.disconnect();
        if (code < 200 || code >= 300) throw new IOException("Spotify API HTTP " + code);
        return new JSONObject(body);
    }

    private interface PageItem { void accept(JSONObject item) throws Exception; }

    private void readAllPages(String next, PageItem consume) throws Exception {
        Set<String> seen = new HashSet<>();
        while (next != null && !next.isEmpty() && !"null".equals(next)) {
            if (!next.startsWith("https://api.spotify.com/v1/") || !seen.add(next))
                throw new IOException("Invalid Spotify continuation");
            JSONObject page = apiGet(next);
            JSONArray items = page.getJSONArray("items");
            for (int i = 0; i < items.length(); i++) {
                JSONObject item = items.optJSONObject(i);
                if (item != null) consume.accept(item);
            }
            next = page.optString("next", null);
        }
    }

    void syncLibrary() throws Exception {
        JSONObject me = apiGet("https://api.spotify.com/v1/me");
        List<TrackItem> tracks = new ArrayList<>();
        readAllPages("https://api.spotify.com/v1/me/tracks?limit=50", item -> {
            JSONObject track = item.optJSONObject("track");
            if (track != null) tracks.add(parseTrack(track));
        });
        List<String> pls = new ArrayList<>();
        readAllPages("https://api.spotify.com/v1/me/playlists?limit=50",
            item -> pls.add(item.optString("name", "Playlist")));

        synchronized (this) {
            displayName = me.optString("display_name", me.optString("id", "Spotify user"));
            likedTracks.clear();
            likedTracks.addAll(tracks);
            playlistNames.clear();
            playlistNames.addAll(pls);
            lastStatus = displayName + " \u00b7 " + likedTracks.size() + " liked \u00b7 " + playlistNames.size() + " playlists";
        }
        saveCache();
    }

    // Full Spotify Catalog Search
    List<TrackItem> searchCatalog(String query) throws Exception {
        List<TrackItem> out = new ArrayList<>();
        if (query == null || query.trim().isEmpty()) return out;
        String url = "https://api.spotify.com/v1/search?type=track&limit=10&q=" + enc(query.trim());
        JSONObject root = apiGet(url);
        JSONObject tracksObj = root.optJSONObject("tracks");
        JSONArray items = tracksObj != null ? tracksObj.optJSONArray("items") : null;
        if (items != null) {
            for (int i = 0; i < items.length(); i++) {
                JSONObject t = items.optJSONObject(i);
                if (t != null && t.optBoolean("is_playable", true)) out.add(parseTrack(t));
            }
        }
        return out;
    }

    synchronized List<YtSync.Candidate> asCandidates() {
        List<YtSync.Candidate> out = new ArrayList<>();
        synchronized (this) {
            for (TrackItem t : likedTracks) {
                out.add(new YtSync.Candidate(t.uri, t.title, t.artist, t.coverUrl, false, true));
            }
        }
        return out;
    }

    Bitmap getCachedArt(String url) {
        if (url == null || url.isEmpty()) return null;
        return artCache.get(url);
    }

    Bitmap fetchArt(String url) {
        if (url == null || url.isEmpty()) return null;
        Bitmap cached = artCache.get(url);
        if (cached != null) return cached;
        try {
            HttpURLConnection con = (HttpURLConnection) new URL(url).openConnection();
            con.setConnectTimeout(6000);
            con.setReadTimeout(6000);
            try (InputStream is = con.getInputStream()) {
                Bitmap bmp = BitmapFactory.decodeStream(is);
                if (bmp != null) artCache.put(url, bmp);
                return bmp;
            } finally {
                con.disconnect();
            }
        } catch (Exception ignored) {
            return null;
        }
    }

    boolean canControl() {
        List<String> permissions = Arrays.asList(prefs.getString("scopes","").split(" "));
        return isConnected() && permissions.containsAll(Arrays.asList(
            "streaming", "user-read-playback-state", "user-modify-playback-state"));
    }

    String playbackToken() throws Exception {
        refreshTokenIfNeeded();
        if (!canControl()) throw new IOException("Reconnect Spotify for playback.");
        return prefs.getString("access_token", "");
    }

    JSONObject control(String method, String path, JSONObject payload) throws Exception {
        HttpURLConnection con = (HttpURLConnection)new URL("https://api.spotify.com/v1/me/player" + path).openConnection();
        try {
            con.setConnectTimeout(8000);
            con.setReadTimeout(10000);
            con.setInstanceFollowRedirects(false);
            con.setRequestMethod(method);
            con.setRequestProperty("Authorization", "Bearer " + playbackToken());
            if (payload != null) {
                con.setDoOutput(true);
                con.setRequestProperty("Content-Type","application/json");
                try (OutputStream os = con.getOutputStream()) {
                    os.write(payload.toString().getBytes(StandardCharsets.UTF_8));
                }
            }
            int status = con.getResponseCode();
            if (status == 403) throw new IOException("Spotify Premium and playback permission are required.");
            if (status == 404) throw new IOException("Open Spotify on a device and start playback there first.");
            if (status == 429) throw new IOException("Spotify is rate limiting playback. Try again later.");
            if (status < 200 || status >= 300) throw new IOException("Spotify player error " + status);
            return status == 200 && "GET".equals(method) ? new JSONObject(readAll(con.getInputStream())) : null;
        } finally { con.disconnect(); }
    }

    TrackItem parseTrack(JSONObject t) {
        String uri = t.optString("uri", "");
        String title = t.optString("name", "Unknown");
        long dur = t.optLong("duration_ms", 0);
        StringBuilder artists = new StringBuilder();
        JSONArray aa = t.optJSONArray("artists");
        if (aa != null) {
            for (int i = 0; i < aa.length(); i++) {
                JSONObject a = aa.optJSONObject(i);
                if (a == null) continue;
                if (artists.length() > 0) artists.append(", ");
                artists.append(a.optString("name", ""));
            }
        }
        JSONObject al = t.optJSONObject("album");
        String album = al != null ? al.optString("name", "") : "";
        String cover = "";
        if (al != null) {
            JSONArray imgs = al.optJSONArray("images");
            if (imgs != null && imgs.length() > 0) {
                JSONObject img = imgs.optJSONObject(0);
                if (img != null) cover = img.optString("url", "");
            }
        }
        return new TrackItem(uri, title, artists.toString(), album, cover, dur);
    }

    private void saveCache() {
        try {
            JSONArray arr = new JSONArray();
            for (TrackItem t : likedTracks) arr.put(t.toJson());
            JSONArray pls = new JSONArray();
            for (String p : playlistNames) pls.put(p);
            prefs.edit()
                .putString("display_name", displayName)
                .putString("liked_cache", arr.toString())
                .putString("playlists_cache", pls.toString())
                .apply();
        } catch (JSONException ignored) {}
    }

    private void loadCache() {
        likedTracks.clear();
        playlistNames.clear();
        try {
            JSONArray arr = new JSONArray(prefs.getString("liked_cache", "[]"));
            for (int i = 0; i < arr.length(); i++) likedTracks.add(TrackItem.fromJson(arr.getJSONObject(i)));
            JSONArray pls = new JSONArray(prefs.getString("playlists_cache", "[]"));
            for (int i = 0; i < pls.length(); i++) playlistNames.add(pls.getString(i));
        } catch (JSONException ignored) {}
    }

    private static String enc(String s) throws UnsupportedEncodingException {
        return URLEncoder.encode(s, "UTF-8");
    }

    private static String readAll(InputStream is) throws IOException {
        if (is == null) return "";
        StringBuilder sb = new StringBuilder();
        try (BufferedReader br = new BufferedReader(new InputStreamReader(is, StandardCharsets.UTF_8))) {
            String line;
            while ((line = br.readLine()) != null) sb.append(line).append('\n');
        }
        return sb.toString();
    }
}
