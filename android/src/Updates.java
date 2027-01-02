package io.github.ryankhan.echofern;

import android.app.*;
import android.content.*;
import android.content.pm.*;
import android.net.Uri;
import android.net.ConnectivityManager;
import android.os.Handler;
import android.provider.Settings;
import androidx.core.content.FileProvider;
import java.io.*;
import java.net.*;
import java.security.MessageDigest;
import java.util.Arrays;
import java.util.concurrent.Executor;
import java.util.function.Consumer;
import org.json.JSONArray;

final class Updates {
    private static final long INTERVAL = 6 * 60 * 60_000L;
    private final Activity host;
    private final SharedPreferences prefs;
    private final Executor pool;
    private final Handler main;
    private final Consumer<String> notice;
    private final PackageInfo installed;
    private boolean resumed, busy, awaitingPermission, awaitingResume;
    private Release pending;
    private File verified;
    private Release staged;
    private final Runnable timer = () -> check(false);

    Updates(Activity host, Executor pool, Handler main, Consumer<String> notice) {
        this.host = host;
        this.pool = pool;
        this.main = main;
        this.notice = notice;
        prefs = host.getSharedPreferences("updates", 0);
        try {
            installed = host.getPackageManager().getPackageInfo(host.getPackageName(), PackageManager.GET_SIGNATURES);
        } catch (PackageManager.NameNotFoundException impossible) { throw new IllegalStateException(impossible); }
    }

    void resume() {
        resumed = true;
        if (awaitingPermission) {
            awaitingPermission = false;
            if (host.getPackageManager().canRequestPackageInstalls()) install();
            else notice.accept("Installation permission was not granted.");
        } else if (awaitingResume) {
            awaitingResume = false;
            install();
        } else if (staged != null) ready();
        else if (pending != null) offer();
        check(false);
    }

    void pause() { resumed = false; main.removeCallbacks(timer); }

    void settings() {
        boolean enabled = prefs.getBoolean("auto", true);
        new AlertDialog.Builder(host).setTitle("Echofern " + installed.versionName)
            .setMessage("Check GitHub every six hours while open and download updates on unmetered networks. You confirm installation.")
            .setNeutralButton(enabled ? "Turn off checks" : "Enable checks", (d,w) -> {
                prefs.edit().putBoolean("auto", !enabled).apply();
                check(false);
            }).setPositiveButton("Check now", (d,w) -> check(true)).setNegativeButton("Close", null).show();
    }

    private void check(boolean manual) {
        main.removeCallbacks(timer);
        boolean auto = prefs.getBoolean("auto",true);
        long now = System.currentTimeMillis();
        long age = now - prefs.getLong("last",0);
        boolean due = age >= INTERVAL || age < 0;
        if (auto && resumed) main.postDelayed(timer, due || manual ? INTERVAL : INTERVAL - age);
        if (busy || !resumed || (!manual && (!auto || !due))) {
            if (manual && busy) notice.accept("Update check already in progress.");
            return;
        }
        busy = true;
        prefs.edit().putLong("last", now).apply();
        pool.execute(() -> {
            try {
                ByteArrayOutputStream bytes = new ByteArrayOutputStream();
                get("https://api.github.com/repos/" + Release.REPO + "/releases?per_page=30", bytes, 5000000);
                Release result = Release.newest(new JSONArray(bytes.toString("UTF-8")), installed.versionName);
                main.post(() -> {
                    busy = false;
                    if (host.isDestroyed() || (!manual && !prefs.getBoolean("auto",true))) return;
                    ConnectivityManager network = host.getSystemService(ConnectivityManager.class);
                    if (result != null && !manual && network != null && !network.isActiveNetworkMetered()) {
                        busy = true;
                        pool.execute(() -> download(result, true));
                        return;
                    }
                    pending = result;
                    if (result != null && resumed) offer();
                    else if (manual && result == null) notice.accept("No newer stable Android release found.");
                });
            } catch (Exception e) { failed(manual, "Couldn’t check GitHub for updates."); }
        });
    }

    private void offer() {
        Release next = pending;
        pending = null;
        new AlertDialog.Builder(host).setTitle("Echofern " + next.version + " is available")
            .setMessage("Download and verify the signed Android update?")
            .setNegativeButton("Later", null).setPositiveButton("Download", (d,w) -> {
                busy = true;
                notice.accept("Downloading Echofern " + next.version);
                pool.execute(() -> download(next, false));
            }).show();
    }

    private void failed(boolean announce, String text) {
        main.post(() -> { busy = false; if (announce && resumed) notice.accept(text); });
    }

    private static void get(String url, OutputStream out, long max) throws IOException {
        HttpURLConnection con = (HttpURLConnection)new URL(url).openConnection();
        try {
            con.setConnectTimeout(10000);
            con.setReadTimeout(20000);
            con.setRequestProperty("User-Agent", "Echofern-Android");
            if (con.getResponseCode() != 200) throw new IOException("HTTP error");
            try (InputStream stream = con.getInputStream()) {
                byte[] data = new byte[16384];
                int n;
                while ((n = stream.read(data)) != -1) {
                    if ((max -= n) < 0) throw new IOException("Update exceeds declared size");
                    out.write(data,0,n);
                }
            }
        } finally { con.disconnect(); }
    }

    private void ready() {
        Release update = staged;
        staged = null;
        new AlertDialog.Builder(host).setTitle("Echofern " + update.version + " is ready")
            .setMessage("The update is downloaded and its signature has been verified.")
            .setPositiveButton("Install", (d,w) -> install())
            .setNegativeButton("Later", null).show();
    }

    private void download(Release next, boolean automatic) {
        File dir = new File(host.getCacheDir(), "updates");
        File apk = new File(dir, next.digest + ".apk");
        try {
            dir.mkdirs();
            File[] old = dir.listFiles();
            if (old != null) for (File other : old)
                if (other.getName().matches("[a-f0-9]{64}\\.apk") && !other.equals(apk)) other.delete();
            MessageDigest hash = MessageDigest.getInstance("SHA-256");
            if (apk.isFile() && apk.length() == next.size) {
                try (InputStream cached = new java.security.DigestInputStream(new FileInputStream(apk), hash)) {
                    byte[] buffer = new byte[16384];
                    while (cached.read(buffer) != -1) { /* verify cached bytes below */ }
                }
            } else {
                try (OutputStream out = new java.security.DigestOutputStream(new FileOutputStream(apk), hash)) {
                    get(next.url, out, next.size);
                }
            }
            StringBuilder digest = new StringBuilder();
            for (byte b : hash.digest()) digest.append(String.format("%02x", b & 255));
            if (apk.length() != next.size || !next.digest.contentEquals(digest)) throw new IOException();
            PackageInfo update = host.getPackageManager().getPackageArchiveInfo(apk.getPath(), PackageManager.GET_SIGNATURES);
            if (update == null || !installed.packageName.equals(update.packageName)
                    || !next.version.equals(update.versionName) || update.versionCode <= installed.versionCode
                    || installed.signatures == null || installed.signatures.length == 0
                    || !Arrays.equals(installed.signatures, update.signatures)) throw new IOException();
            main.post(() -> {
                busy = false;
                if (host.isDestroyed() || (automatic && !prefs.getBoolean("auto",true))) return;
                verified = apk;
                if (automatic) {
                    staged = next;
                    if (resumed) ready();
                } else if (resumed) install();
                else awaitingResume = true;
            });
        } catch (Exception e) {
            apk.delete();
            failed(!automatic, "Download or signature check failed. Nothing was installed.");
        }
    }

    private void install() {
        try {
            if (!host.getPackageManager().canRequestPackageInstalls()) {
                awaitingPermission = true;
                host.startActivity(new Intent(Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES,
                    Uri.parse("package:" + installed.packageName)));
                return;
            }
            Uri uri = FileProvider.getUriForFile(host, installed.packageName + ".updates", verified);
            host.startActivity(new Intent(Intent.ACTION_VIEW).setDataAndType(uri, "application/vnd.android.package-archive")
                .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION));
        } catch (RuntimeException e) { awaitingPermission = false; notice.accept("Android couldn’t open the installer."); }
    }
}
