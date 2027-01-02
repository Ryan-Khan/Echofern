package io.github.ryankhan.echofern;

import android.content.*;
import org.json.*;
import java.io.*;
import java.net.*;
import java.nio.charset.StandardCharsets;
import java.util.*;

/**
 * Smart YouTube playlist sync & track-matching engine for Android.
 * Direct Java port of desktop Echofern's crates/mystify/src/youtube/matching.rs
 * with persistent one-way playlist snapshots and local + Spotify auto-matching.
 */
final class YtSync {
    static final Set<String> NOISE_TOKENS = new HashSet<>(Arrays.asList(
        "official", "video", "audio", "lyrics", "lyric", "visualizer",
        "hd", "4k", "mv", "musicvideo", "feat", "ft"
    ));

    static final Set<String> JUNK_TOKENS = new HashSet<>(Arrays.asList(
        "reaction", "review", "tutorial", "interview", "podcast",
        "vlog", "walkthrough", "explained", "trailer", "gameplay", "unboxing"
    ));

    static final String[] VARIANT_TOKENS = {
        "live", "cover", "karaoke", "acoustic", "remix",
        "instrumental", "slowed", "sped", "extended", "edit", "nightcore", "mashup", "reverb", "unplugged"
    };

    static List<Entry> filterMusicOnly(List<Entry> items) {
        List<Entry> out = new ArrayList<>();
        if (items == null) return out;
        for (Entry e : items) {
            if (buildQuery(e) != null) out.add(e);
        }
        return out;
    }

    static final class Entry {
        final String id;
        final String title;
        final String channel;
        Entry(String id, String title, String channel) {
            this.id = id == null ? "" : id.trim();
            this.title = title == null ? "" : title.trim();
            this.channel = channel == null ? "" : channel.trim();
        }
        JSONObject toJson() throws JSONException {
            JSONObject o = new JSONObject();
            o.put("id", id);
            o.put("title", title);
            o.put("channel", channel);
            return o;
        }
        static Entry fromJson(JSONObject o) {
            return new Entry(o.optString("id"), o.optString("title"), o.optString("channel"));
        }
    }

    static final class Candidate {
        final String id;       // spotify:track:... or local content:// URI
        final String title;
        final String artist;
        final String coverUrl;
        final boolean isLocal;
        final boolean playable;
        Candidate(String id, String title, String artist, String coverUrl, boolean isLocal, boolean playable) {
            this.id = id;
            this.title = title == null ? "" : title;
            this.artist = artist == null ? "" : artist;
            this.coverUrl = coverUrl == null ? "" : coverUrl;
            this.isLocal = isLocal;
            this.playable = playable;
        }
    }

    static final class MatchedRow {
        final Entry entry;
        final Candidate match; // null if unmatched/missing
        final int score;
        MatchedRow(Entry entry, Candidate match, int score) {
            this.entry = entry;
            this.match = match;
            this.score = score;
        }
    }

    static final class Snapshot {
        final String id;
        final String name;
        final long syncedAt;
        final List<MatchedRow> rows = new ArrayList<>();
        Snapshot(String id, String name, long syncedAt) {
            this.id = id;
            this.name = name;
            this.syncedAt = syncedAt;
        }
        int matchedCount() {
            int n = 0;
            for (MatchedRow r : rows) if (r.match != null) n++;
            return n;
        }
        int missingCount() {
            return rows.size() - matchedCount();
        }
    }

    private final SharedPreferences prefs;
    final List<Snapshot> snapshots = new java.util.concurrent.CopyOnWriteArrayList<>();
    boolean paused;
    String lastMessage = "Ready to sync YouTube playlists";

    YtSync(Context ctx) {
        prefs = ctx.getSharedPreferences("yt_sync", Context.MODE_PRIVATE);
        paused = prefs.getBoolean("paused", false);
        load();
    }

    // Extract clean alphanumeric tokens, dropping noise words
    static List<String> tokens(String text) {
        List<String> out = new ArrayList<>();
        if (text == null) return out;
        StringBuilder cur = new StringBuilder();
        for (int i = 0; i < text.length(); ) {
            int cp = text.codePointAt(i);
            i += Character.charCount(cp);
            if (Character.isLetterOrDigit(cp)) {
                cur.appendCodePoint(Character.toLowerCase(cp));
            } else if (cur.length() > 0) {
                String w = cur.toString();
                if (!NOISE_TOKENS.contains(w)) out.add(w);
                cur.setLength(0);
            }
        }
        if (cur.length() > 0) {
            String w = cur.toString();
            if (!NOISE_TOKENS.contains(w)) out.add(w);
        }
        return out;
    }

    static List<String> validTitle(Entry item) {
        if (item.id.isEmpty()) return null;
        if ("Private video".equals(item.title) || "Deleted video".equals(item.title)) return null;
        List<String> words = tokens(item.title);
        if (words.isEmpty()) return null;
        for (String w : words) {
            if (JUNK_TOKENS.contains(w)) return null;
        }
        return words;
    }

    static String stripSuffix(String text, String suffix) {
        return text.endsWith(suffix) ? text.substring(0, text.length() - suffix.length()) : text;
    }

    static String headline(String text) {
        text = text.replaceFirst("(?i)\\s+(?:song by |edit audio).*","")
            .replaceFirst("(?i)\\s*\\([^)]*\\)\\s*:\\s+.*","");
        return text.split("(?i)\\s*[|｜]|\\s+[\\[(]?(?:official|feat\\.?|ft\\.?|music video|from \\x22)\\s+", 2)[0]
            .replaceFirst("(?i)\\s*[\\[(](official|music video|lyrics?|audio).*", "").trim();
    }

    static String baseTitle(String text) {
        return text.split("(?i) (?:\\(|- )(?:from |feat\\.? |with )", 2)[0];
    }

    static boolean compatible(List<String> title, String track) {
        List<String> song = tokens(track);
        for (String v : VARIANT_TOKENS) if (title.contains(v) != song.contains(v)) return false;
        return !title.contains("unplg") || song.contains("unplugged");
    }

    // Build normalized search query (160 char limit)
    static String buildQuery(Entry item) {
        List<String> words = validTitle(item);
        if (words == null) return null;
        List<String> head = tokens(headline(item.title));
        if (!head.isEmpty()) words = head;
        if (item.channel.endsWith(" - Topic")) {
            String artist = stripSuffix(item.channel, " - Topic");
            List<String> prefix = tokens(artist);
            boolean allIn = true;
            for (String a : prefix) {
                if (!words.contains(a)) { allIn = false; break; }
            }
            if (!allIn) {
                List<String> merged = new ArrayList<>(prefix);
                merged.addAll(words);
                words = merged;
            }
        }
        String q = String.join(" ", words);
        if (q.codePointCount(0, q.length()) > 160) {
            int end = q.offsetByCodePoints(0, 160);
            q = q.substring(0, end);
        }
        return q;
    }

    // Choose best matching Candidate with strict artist + variant parity scoring
    static MatchedRow chooseBest(Entry item, List<Candidate> candidates) {
        List<String> title = validTitle(item);
        if (title == null) return new MatchedRow(item, null, 0);
        String cleanChannel = stripSuffix(stripSuffix(item.channel, " - Topic"), "VEVO");
        List<String> channel = tokens(cleanChannel);

        Candidate best = null;
        int bestScore = 0;

        for (Candidate c : candidates) {
            if (!c.playable) continue;
            List<String> song = tokens(baseTitle(c.title));
            if (song.isEmpty()) continue;
            boolean allSongInTitle = true;
            for (String w : song) {
                if (!title.contains(w)) { allSongInTitle = false; break; }
            }
            if (!allSongInTitle) continue;

            List<String> artist = tokens(c.artist.split(",", 2)[0]);
            boolean named = false;
            boolean inChannel = false;
            if (!artist.isEmpty()) {
                named = true;
                for (String w : artist) if (!title.contains(w)) { named = false; break; }
                inChannel = true;
                for (String w : artist) if (!channel.contains(w)) { inChannel = false; break; }
                named |= title.contains(String.join("", artist));
                if (!named && !inChannel) continue;
            } else if (!c.isLocal) {
                continue;
            }

            // Reject variant mismatches (live, remix, slowed, acoustic, etc.)
            if (!compatible(title, c.title)) continue;

            int other = 0;
            int meaningfulOther = 0;
            Set<String> extraIgnored = new HashSet<>(Arrays.asList(
                "full", "song", "version", "remastered", "explicit", "clean",
                "album", "single", "prod", "by", "original", "topic", "vevo",
                "music", "records"
            ));
            for (String w : title) {
                if (!song.contains(w) && !artist.contains(w)) {
                    other++;
                    if (!extraIgnored.contains(w)) meaningfulOther++;
                }
            }
            int rank;
            if (other == 0 || (other == 1 && title.contains("music"))) {
                rank = 100 + 10 * song.size()
                    + (named ? 4 : 0)
                    + (other == 0 ? 2 : 0)
                    + (song.equals(title) ? 1 : 0)
                    + (c.isLocal ? 3 : 0);
            } else if (meaningfulOther <= 2 || (named && tokens(headline(item.title)).equals(song))) {
                // Fallback: match by song name + singer even with extra YouTube tags
                rank = 10 * song.size() + (named ? 4 : 0) + (c.isLocal ? 3 : 0);
            } else {
                continue;
            }
            if (rank > bestScore) {
                bestScore = rank;
                best = c;
            }
        }
        return new MatchedRow(item, best, bestScore);
    }

    // Parse lines like "Artist - Title" or "Title | Channel" into YouTube-style entries
    static List<Entry> parseLines(String raw) {
        List<Entry> list = new ArrayList<>();
        if (raw == null) return list;
        int idx = 0;
        for (String line : raw.split("\\r?\\n")) {
            String trimmed = line.trim();
            if (trimmed.isEmpty()) continue;
            String title = trimmed;
            String channel = "";
            if (trimmed.contains("|")) {
                String[] p = trimmed.split("\\|", 2);
                title = p[0].trim();
                channel = p[1].trim();
            } else if (trimmed.contains(" - ")) {
                String[] p = trimmed.split(" - ", 2);
                channel = p[0].trim();
                title = p[1].trim() + " - " + p[0].trim();
            }
            list.add(new Entry("line-" + (idx++), title, channel));
        }
        return list;
    }

    // Extract YouTube playlist ID from a URL or raw ID
    static String extractPlaylistId(String input) {
        if (input == null) return null;
        String s = input.trim();
        if (s.contains("list=")) {
            int i = s.indexOf("list=") + 5;
            int end = s.indexOf('&', i);
            return end > i ? s.substring(i, end) : s.substring(i);
        }
        if (s.matches("[A-Za-z0-9_-]{12,64}")) return s;
        return null;
    }

    interface Pages { JSONObject read(String path) throws Exception; }

    static Pages youtube(String token, String apiKey) {
        return path -> {
            String url = "https://www.googleapis.com/youtube/v3/" + path;
            if (token == null) url += "&key=" + URLEncoder.encode(apiKey,"UTF-8");
            HttpURLConnection con = (HttpURLConnection) new URL(url).openConnection();
            try {
                con.setInstanceFollowRedirects(false);
                con.setConnectTimeout(10000);
                con.setReadTimeout(12000);
                if (token != null) con.setRequestProperty("Authorization","Bearer " + token);
                int code = con.getResponseCode();
                if (code != 200) throw new IOException("YouTube API HTTP " + code);
                return new JSONObject(readAll(con.getInputStream()));
            } finally { con.disconnect(); }
        };
    }

    static Map<String,String> accountLists(Pages api) throws Exception {
        Map<String,String> names = new LinkedHashMap<>();
        String path = "playlists?mine=true&part=snippet&maxResults=50&fields=nextPageToken,items(id,snippet/title)";
        Set<String> seen = new HashSet<>();
        String page = "";
        do {
            if (!seen.add(page)) throw new IOException("Repeated playlist page");
            JSONObject root = api.read(path + page);
            JSONArray arr = root.getJSONArray("items");
            for (int i=0; i<arr.length(); i++) {
                JSONObject row = arr.getJSONObject(i);
                names.put(row.getString("id"), row.getJSONObject("snippet").getString("title"));
            }
            String next = root.optString("nextPageToken","");
            page = next.isEmpty() ? "" : "&pageToken=" + URLEncoder.encode(next,"UTF-8");
        } while (!page.isEmpty());
        JSONObject channels = api.read("channels?mine=true&part=contentDetails&fields=items(contentDetails/relatedPlaylists/likes)");
        JSONArray channelsList = channels.getJSONArray("items");
        for (int i=0; i<channelsList.length(); i++) {
            String likes = channelsList.getJSONObject(i).getJSONObject("contentDetails")
                .getJSONObject("relatedPlaylists").optString("likes","");
            if (!likes.isEmpty()) names.put(likes,"Liked Music");
        }
        return names;
    }

    static List<Entry> fetchPlaylistItems(String playlistId, Pages api) throws Exception {
        List<Entry> items = new ArrayList<>();
        Set<String> seenTokens = new HashSet<>();
        String pageToken = "";
        while (true) {
            String path = "playlistItems?part=snippet&maxResults=50&playlistId="
                + URLEncoder.encode(playlistId, "UTF-8")
                + "&fields=nextPageToken,items(snippet(title,videoOwnerChannelTitle,channelTitle,resourceId/videoId))";
            if (!pageToken.isEmpty()) path += "&pageToken=" + URLEncoder.encode(pageToken,"UTF-8");
            JSONObject root = api.read(path);
            JSONArray arr = root.optJSONArray("items");
            if (arr != null) {
                for (int i = 0; i < arr.length(); i++) {
                    JSONObject sn = arr.getJSONObject(i).optJSONObject("snippet");
                    if (sn == null) continue;
                    String title = sn.optString("title", "");
                    String channel = sn.optString("videoOwnerChannelTitle", sn.optString("channelTitle", ""));
                    JSONObject rid = sn.optJSONObject("resourceId");
                    String vid = rid != null ? rid.optString("videoId", "") : "";
                    if (!vid.isEmpty()) items.add(new Entry(vid, title, channel));
                }
            }
            pageToken = root.optString("nextPageToken", "");
            if (pageToken.isEmpty()) break;
            if (!seenTokens.add(pageToken)) throw new IOException("Repeated YouTube continuation");
        }
        // Check up to 50 videos per call so news, podcasts and private videos
        // never turn into unrelated catalog songs via the first-result fallback.
        Set<String> songs = new HashSet<>();
        for (int i=0; i<items.size(); i+=50) {
            List<String> ids = new ArrayList<>();
            for (Entry e : items.subList(i,Math.min(i+50,items.size()))) ids.add(e.id);
            JSONArray videos = api.read("videos?part=snippet&fields=items(id,snippet/categoryId)&id="
                + URLEncoder.encode(String.join(",",ids),"UTF-8")).getJSONArray("items");
            for (int n=0; n<videos.length(); n++) {
                JSONObject video = videos.getJSONObject(n);
                if ("10".equals(video.getJSONObject("snippet").optString("categoryId")))
                    songs.add(video.getString("id"));
            }
        }
        items.removeIf(e -> !songs.contains(e.id));
        return items;
    }

    static List<MatchedRow> matchEntries(List<Entry> entries, List<Candidate> pool) {
        // Every token in a candidate title must occur in the video title.
        // Index its longest token to avoid scanning songs sharing common prefixes.
        Map<String, List<Integer>> index = new HashMap<>();
        for (int i = 0; i < pool.size(); i++) {
            Candidate c = pool.get(i);
            if (!c.playable) continue;
            String key = "";
            for (String word : tokens(baseTitle(c.title))) if (word.length() > key.length()) key = word;
            if (!key.isEmpty()) index.computeIfAbsent(key, k -> new ArrayList<>()).add(i);
        }
        Map<List<String>, MatchedRow> memo = new HashMap<>();
        List<MatchedRow> rows = new ArrayList<>(entries.size());
        for (Entry e : entries) {
            List<String> title = validTitle(e);
            if (title == null) {
                rows.add(new MatchedRow(e, null, 0));
                continue;
            }
            List<String> key = Arrays.asList(e.title, e.channel);
            MatchedRow row = memo.get(key);
            if (row == null) {
                // Original order resolves ties exactly as in a full scan.
                Set<Integer> hits = new TreeSet<>();
                for (String token : title) {
                    List<Integer> indexes = index.get(token);
                    if (indexes != null) hits.addAll(indexes);
                }
                List<Candidate> subset = new ArrayList<>(hits.size());
                for (int i : hits) subset.add(pool.get(i));
                row = chooseBest(e, subset);
                if (row.match == null) {
                    String original = e.title.replaceFirst("(?i)\\s*[\\[(][^\\])]*\\bedit[\\])]\\s*$", "");
                    if (!original.equals(e.title) && Collections.disjoint(tokens(e.title),
                            Arrays.asList("remix","karaoke","live","cover","slowed","reverb","mashup","sped"))) {
                        MatchedRow studio = chooseBest(new Entry(e.id, original, e.channel), subset);
                        if (studio.match != null) row = new MatchedRow(e, studio.match, studio.score);
                    }
                }
                memo.put(key, row);
            }
            rows.add(new MatchedRow(e, row.match, row.score));
        }
        return rows;
    }

    static Snapshot blend(Snapshot first, Snapshot second) {
        Snapshot mix = new Snapshot("mix-" + UUID.randomUUID(), first.name + " + " + second.name,
            System.currentTimeMillis());
        Set<String> seen = new HashSet<>();
        Iterator<MatchedRow> a = first.rows.iterator(), b = second.rows.iterator();
        while (a.hasNext() || b.hasNext()) {
            for (Iterator<MatchedRow> it : Arrays.asList(a,b)) {
                while (it.hasNext()) {
                    MatchedRow row = it.next();
                    if (row.match != null && row.match.playable && seen.add(row.match.id)) {
                        mix.rows.add(row);
                        break;
                    }
                }
            }
        }
        return mix;
    }

    private static String compact(String s) { return String.join("", tokens(s)); }

    private static Set<String> grams(String s) {
        Set<String> pairs = new HashSet<>();
        if (s.length() == 1) pairs.add(s);
        for (int i = 1; i < s.length(); i++) pairs.add(s.substring(i-1,i+1));
        return pairs;
    }

    // A small nearest-neighbour model. Distinct previously identified songs
    // supply evidence about a channel, repeated copies supply no extra votes.
    static List<MatchedRow> learnMatches(List<Entry> entries, List<Candidate> songs, List<Snapshot> history) {
        List<MatchedRow> rows = matchEntries(entries, songs);
        if (rows.stream().allMatch(r -> r.match != null)) return rows;
        Map<String,Map<String,Set<String>>> votes = new HashMap<>();
        List<MatchedRow> examples = new ArrayList<>(rows);
        for (Snapshot list : history) if (!list.id.startsWith("mix-")) examples.addAll(list.rows);
        for (MatchedRow row : examples) {
            if (row.match == null || row.entry.channel.isEmpty() || row.entry.id.startsWith("line-")) continue;
            String artist = compact(row.match.artist.split(",",2)[0]);
            votes.computeIfAbsent(compact(row.entry.channel), k -> new HashMap<>())
                .computeIfAbsent(artist, k -> new HashSet<>()).add(row.match.id);
        }
        Map<String,List<String>> postings = new HashMap<>();
        Map<String,List<Candidate>> byTitle = new HashMap<>();
        for (Candidate song : songs) {
            if (!song.playable) continue;
            String title = compact(baseTitle(song.title));
            if (title.isEmpty()) continue;
            if (!byTitle.containsKey(title))
                for (String gram : grams(title))
                    postings.computeIfAbsent(gram, k -> new ArrayList<>()).add(title);
            byTitle.computeIfAbsent(title, k -> new ArrayList<>()).add(song);
        }
        for (int i=0; i<rows.size(); i++) {
            if (rows.get(i).match != null) continue;
            Entry e = rows.get(i).entry;
            List<String> words = validTitle(e);
            if (words == null) continue;
            String channel = compact(e.channel);
            Map<String,Set<String>> prior = votes.getOrDefault(channel, Collections.emptyMap());
            String winner = "";
            int best = 0, second = 0;
            Candidate pick = null;
            for (String part : headline(e.title).split("\\s+[-–—]\\s+", 2)) {
                String text = compact(part);
                Set<String> pairs = grams(text);
                Map<String,Integer> counts = new HashMap<>();
                for (String gram : pairs)
                    for (String title : postings.getOrDefault(gram, Collections.emptyList()))
                        counts.merge(title, 1, Integer::sum);
                for (Map.Entry<String,Integer> hit : counts.entrySet()) {
                    String title = hit.getKey();
                    boolean exact = title.equals(text);
                    if (!exact && (text.length() < 6 || hit.getValue()*100 < pairs.size()*78)) continue;
                    int similarity = exact ? 100 : 200*hit.getValue()/(pairs.size()+grams(title).size());
                    if (similarity < 88 || (!exact && !title.replaceAll("\\D","").equals(text.replaceAll("\\D","")))) continue;
                    for (Candidate song : byTitle.get(title)) {
                        String artist = compact(song.artist.split(",",2)[0]);
                        if (artist.isEmpty() || !compatible(words, song.title)) continue;
                        boolean named = channel.equals(artist) || channel.equals(artist+"topic")
                            || channel.equals(artist+"vevo") || words.contains(artist)
                            || words.containsAll(tokens(song.artist.split(",",2)[0]));
                        int support = prior.getOrDefault(artist, Collections.emptySet()).size();
                        if (!named && (!exact || support < 2 || prior.size() != 1)) continue;
                        int rank = similarity + (named ? 20 : 0);
                        String key = title + "/" + artist;
                        if (rank > best) {
                            if (!key.equals(winner)) second = best;
                            best = rank;
                            pick = song;
                            winner = key;
                        } else if (!key.equals(winner)) second = Math.max(second, rank);
                    }
                }
            }
            if (pick != null && best >= second + 8) rows.set(i, new MatchedRow(e, pick, best));
        }
        return rows;
    }

    static List<MatchedRow> mergeRows(List<MatchedRow> saved, List<MatchedRow> fresh) {
        Set<String> videos = new HashSet<>(), ids = new HashSet<>(), recordings = new HashSet<>();
        List<MatchedRow> result = new ArrayList<>();
        for (List<MatchedRow> rows : Arrays.asList(saved, fresh)) {
            for (MatchedRow r : rows) {
                Candidate c = r.match;
                if (c == null || !c.playable || !videos.add(r.entry.id) || !ids.add(c.id)) continue;
                String title = compact(c.title), artist = compact(c.artist);
                if (!title.isEmpty() && !artist.isEmpty() && !recordings.add(title + "/" + artist)) continue;
                result.add(r);
            }
        }
        for (MatchedRow r : fresh)
            if (r.match == null && videos.add(r.entry.id)) result.add(r);
        return result;
    }

    // Keep Spotify search order scoped to its own query, including when
    // concurrent lookups finish out of order or share the same first song.
    static void applyFirstSongs(List<MatchedRow> rows, Map<String,Candidate> firstSongs) {
        for (int i = 0; i < rows.size(); i++) {
            MatchedRow row = rows.get(i);
            if (row.match != null) continue;
            String q = buildQuery(row.entry);
            Candidate first = q == null ? null : firstSongs.get(q);
            if (first != null && first.playable && first.id.startsWith("spotify:track:"))
                rows.set(i, new MatchedRow(row.entry, first, 0));
        }
    }

    synchronized Snapshot syncEntries(String id, String name, List<Entry> entries, List<Candidate> pool,
                                      Map<String,Candidate> firstSongs) {
        List<Entry> musicOnly = filterMusicOnly(entries);
        if (musicOnly.isEmpty()) {
            lastMessage = "No song titles found in " + name;
            return null;
        }
        Snapshot snap = new Snapshot(id, name, System.currentTimeMillis());
        List<MatchedRow> saved = Collections.emptyList();
        for (Snapshot old : snapshots) if (id.equals(old.id)) saved = old.rows;
        List<MatchedRow> rows = learnMatches(musicOnly, pool, snapshots);
        applyFirstSongs(rows, firstSongs);
        snap.rows.addAll(mergeRows(saved, rows));
        snapshots.removeIf(s -> s.id.equals(id));
        snapshots.add(0, snap);
        int skippedJunk = entries.size() - musicOnly.size();
        lastMessage = name + ": " + snap.matchedCount() + " matched, " + snap.missingCount()
            + " missing" + (skippedJunk > 0 ? ", " + skippedJunk + " non-music skipped" : "");
        save();
        return snap;
    }

    int totalMatched() {
        int n = 0;
        for (Snapshot s : snapshots) n += s.matchedCount();
        return n;
    }

    void setPaused(boolean p) {
        paused = p;
        prefs.edit().putBoolean("paused", p).apply();
    }

    synchronized void save() {
        JSONArray arr = new JSONArray();
        try {
            for (Snapshot s : snapshots) {
                JSONObject o = new JSONObject();
                o.put("id", s.id);
                o.put("name", s.name);
                o.put("syncedAt", s.syncedAt);
                JSONArray rows = new JSONArray();
                for (MatchedRow r : s.rows) {
                    JSONObject ro = new JSONObject();
                    ro.put("entry", r.entry.toJson());
                    ro.put("score", r.score);
                    if (r.match != null) {
                        JSONObject mo = new JSONObject();
                        mo.put("id", r.match.id);
                        mo.put("title", r.match.title);
                        mo.put("artist", r.match.artist);
                        mo.put("coverUrl", r.match.coverUrl);
                        mo.put("isLocal", r.match.isLocal);
                        ro.put("match", mo);
                    }
                    rows.put(ro);
                }
                o.put("rows", rows);
                arr.put(o);
            }
            prefs.edit().putString("snapshots", arr.toString()).putString("api_key", getApiKey()).apply();
        } catch (JSONException ignored) {}
    }

    private void load() {
        snapshots.clear();
        try {
            JSONArray arr = new JSONArray(prefs.getString("snapshots", "[]"));
            for (int i = 0; i < arr.length(); i++) {
                JSONObject o = arr.getJSONObject(i);
                Snapshot s = new Snapshot(o.optString("id"), o.optString("name"), o.optLong("syncedAt"));
                JSONArray rows = o.optJSONArray("rows");
                if (rows != null) {
                    for (int j = 0; j < rows.length(); j++) {
                        JSONObject ro = rows.getJSONObject(j);
                        Entry e = Entry.fromJson(ro.getJSONObject("entry"));
                        Candidate m = null;
                        if (ro.has("match")) {
                            JSONObject mo = ro.getJSONObject("match");
                            m = new Candidate(mo.optString("id"), mo.optString("title"),
                                mo.optString("artist"), mo.optString("coverUrl"),
                                mo.optBoolean("isLocal"), true);
                        }
                        s.rows.add(new MatchedRow(e, m, ro.optInt("score")));
                    }
                }
                snapshots.add(s);
            }
        } catch (JSONException ignored) {}
    }

    String getApiKey() { return prefs.getString("api_key", ""); }
    void setApiKey(String key) { prefs.edit().putString("api_key", key == null ? "" : key.trim()).apply(); }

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
