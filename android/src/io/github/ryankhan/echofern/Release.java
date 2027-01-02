package io.github.ryankhan.echofern;

import java.util.regex.*;
import org.json.*;

final class Release {
    static final String REPO = "Ryan-Khan/Echofern";
    private static final Pattern TAG = Pattern.compile("(?:android-)?v([0-9]{1,6}\\.[0-9]{1,6}\\.[0-9]{1,6})");
    final String version, url, digest;
    final long size;

    private Release(String version, String url, String digest, long size) {
        this.version = version;
        this.url = url;
        this.digest = digest;
        this.size = size;
    }

    private static long order(String version) {
        long n = 0;
        for (String part : version.split("\\.")) n = n * 1000000L + Integer.parseInt(part);
        return n;
    }

    static Release newest(JSONArray releases, String installed) throws JSONException {
        Release best = null;
        long current = order(installed);
        for (int i=0; i<releases.length(); i++) {
            JSONObject release = releases.getJSONObject(i);
            String tag = release.optString("tag_name");
            Matcher match = TAG.matcher(tag);
            if (release.optBoolean("draft") || release.optBoolean("prerelease") || !match.matches()) continue;
            String version = match.group(1);
            if (order(version) <= current) continue;
            String name = "Echofern-" + version + "-Android.apk";
            String url = "https://github.com/" + REPO + "/releases/download/" + tag + "/" + name;
            JSONArray assets = release.getJSONArray("assets");
            for (int j=0; j<assets.length(); j++) {
                JSONObject file = assets.getJSONObject(j);
                String digest = file.optString("digest");
                long size = file.optLong("size");
                if (name.equals(file.optString("name")) && url.equals(file.optString("browser_download_url"))
                        && digest.matches("sha256:[0-9a-f]{64}") && size > 0 && size <= 50L*1024*1024) {
                    best = new Release(version, url, digest.substring(7), size);
                    current = order(version);
                    break;
                }
            }
        }
        return best;
    }
}
