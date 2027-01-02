package io.github.ryankhan.echofern;

import android.app.Activity;
import android.content.Intent;
import android.content.SharedPreferences;
import com.google.android.gms.auth.api.identity.*;
import com.google.android.gms.common.api.Scope;
import java.util.Collections;
import java.util.function.Consumer;

// Google Play services holds the account grant. Access tokens only live in memory.
final class GoogleMusic {
    static final int REQUEST = 928;
    private final Activity host;
    private final SharedPreferences prefs;
    private final Consumer<String> status;
    private final Scope scope = new Scope("https://www.googleapis.com/auth/youtube.readonly");
    private Consumer<String> pending;
    private boolean interactive;
    private String token;
    private int generation;
    GoogleMusic(Activity host, Consumer<String> status) {
        this.host = host;
        this.status = status;
        prefs = host.getSharedPreferences("yt_sync", 0);
    }
    boolean connected() { return prefs.getBoolean("google", false); }
    boolean busy() { return pending != null; }
    void authorize(boolean prompt, Consumer<String> callback) {
        if (busy()) return;
        pending = callback;
        interactive = prompt;
        int request = ++generation;
        AuthorizationRequest auth = AuthorizationRequest.builder()
            .setRequestedScopes(Collections.singletonList(scope)).build();
        Identity.getAuthorizationClient(host).authorize(auth)
            .addOnSuccessListener(result -> {
                if (generation != request || host.isDestroyed()) return;
                if (!result.hasResolution()) { accept(result); return; }
                if (!prompt) { fail("Reconnect Google in YT Sync."); return; }
                try {
                    host.startIntentSenderForResult(result.getPendingIntent().getIntentSender(),
                        REQUEST, null, 0, 0, 0);
                } catch (Exception e) { fail("Unable to open Google. Check Play services."); }
            }).addOnFailureListener(error -> {
                if (generation == request && !host.isDestroyed())
                    fail("Google authorization unavailable. Check Play services and the Android OAuth registration.");
            });
    }
    void result(int code, Intent data) {
        if (!busy()) return;
        if (code != Activity.RESULT_OK || data == null) { fail("Google sign-in canceled."); return; }
        try {
            accept(Identity.getAuthorizationClient(host).getAuthorizationResultFromIntent(data));
        } catch (Exception e) { fail("Could not authorize YouTube. Try reconnecting Google."); }
    }
    private void accept(AuthorizationResult result) {
        token = result.getAccessToken();
        if (token == null || token.isEmpty()) { fail("YouTube access was not granted."); return; }
        prefs.edit().putBoolean("google", true).apply();
        Consumer<String> action = pending;
        pending = null;
        action.accept(token);
    }
    private void fail(String message) {
        pending = null;
        if (interactive) status.accept(message);
    }
    void disconnect() {
        generation++;
        pending = null;
        prefs.edit().remove("google").apply();
        if (token != null) Identity.getAuthorizationClient(host).clearToken(
            ClearTokenRequest.builder().setToken(token).build());
        token = null;
    }
}
