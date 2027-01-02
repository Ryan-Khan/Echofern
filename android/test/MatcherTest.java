package io.github.ryankhan.echofern;

import java.util.*;
import static io.github.ryankhan.echofern.YtSync.*;

public final class MatcherTest {
    public static void main(String[] args) {
        List<Entry> entries = new ArrayList<>();
        List<Candidate> songs = new ArrayList<>();
        for (int i = 0; i <= 1000; i++) {
            String title = "A Signal" + i;
            entries.add(new Entry("v" + i, title, "Iris - Topic"));
            songs.add(new Candidate("s" + i, title, "Iris", "", false, true));
        }
        songs.add(new Candidate("tie", "A Signal0", "Iris", "", false, true));
        songs.add(new Candidate("bad", "Ghost", "Iris", "", false, false));
        entries.add(new Entry("dup", "A Signal0", "Iris - Topic"));
        entries.add(new Entry("variant", "A Signal0 Remix", "Iris - Topic"));
        entries.add(new Entry("wrong", "A Signal0", "Someone else"));
        entries.add(new Entry("unplayable", "Ghost", "Iris"));
        entries.add(new Entry("private", "Private video", "Iris"));
        List<MatchedRow> results = matchEntries(entries, songs);
        if (results.size() != entries.size()) throw new AssertionError("order");
        for (int i = 0; i < entries.size(); i++) {
            MatchedRow row = results.get(i);
            if (row.entry != entries.get(i)) throw new AssertionError("identity");
            if (i <= 1000 && row.match != songs.get(i)) throw new AssertionError("match " + i);
            if (i % 50 == 0 || i > 1000) {
                MatchedRow full = chooseBest(entries.get(i), songs);
                if (row.match != full.match || row.score != full.score) throw new AssertionError("ranking " + i);
            }
        }
        Entry noisy = new Entry("x", "Aurora – Northern Lights (Official Music Video) | Film credits", "Label");
        Candidate northern = new Candidate("n", "Northern Lights (From Film)", "Aurora", "", false, true);
        if (!buildQuery(noisy).equals("aurora northern lights")) throw new AssertionError("clean query");
        if (chooseBest(noisy, Arrays.asList(northern)).match != northern) throw new AssertionError("credits");

        Snapshot a = new Snapshot("a","A",0), b = new Snapshot("b","B",0);
        a.rows.add(results.get(0));
        a.rows.add(results.get(1));
        b.rows.add(results.get(0));
        b.rows.add(results.get(1003));
        b.rows.add(results.get(2));
        Snapshot mix = blend(a,b);
        if (mix.rows.size()!=3 || mix.rows.get(1).match != songs.get(2) || mix.rows.get(2).match != songs.get(1))
            throw new AssertionError("alternating unique mix");

        List<Entry> queries = Arrays.asList(
            new Entry("typo", "Northern Lightss", "Aurora - Topic"),
            new Entry("variant", "Northern Lightss Remix", "Aurora"),
            new Entry("num", "A Signal9999", "Iris"),
            new Entry("unknown", "Northern Lights", "Another artist"));
        List<MatchedRow> fuzzy = learnMatches(queries, Arrays.asList(northern,songs.get(999)), Collections.emptyList());
        if (fuzzy.get(0).match != northern || fuzzy.subList(1,4).stream().anyMatch(r -> r.match != null))
            throw new AssertionError("fuzzy guards");

        Snapshot past = new Snapshot("past", "Past songs",0);
        for (int i=0;i<2;i++)
            past.rows.add(new MatchedRow(new Entry("h"+i, "Iris - A Signal"+i, "Record label"), songs.get(i), 100));
        List<Entry> future = Arrays.asList(new Entry("new", "A Signal3", "Record label"));
        if (learnMatches(future,songs,Arrays.asList(past)).get(0).match != songs.get(3))
            throw new AssertionError("channel history");
        past.rows.remove(1);
        if (learnMatches(future,songs,Arrays.asList(past,past)).get(0).match != null)
            throw new AssertionError("duplicate votes");
        List<MatchedRow> old = Arrays.asList(results.get(0), new MatchedRow(entries.get(1),null,0));
        List<MatchedRow> incoming = Arrays.asList(results.get(1),results.get(1),
            new MatchedRow(new Entry("reissue","A Signal0","Iris"),songs.get(1001),100));
        List<MatchedRow> refreshed = mergeRows(old, incoming);
        if (refreshed.size()!=2 || mergeRows(refreshed,incoming).size()!=2
                || refreshed.get(1).match != songs.get(1)) throw new AssertionError("refresh");
        Entry edit = new Entry("fan","Iris - A Signal1 (after dark edit)","Label");
        if (matchEntries(Arrays.asList(edit),songs).get(0).match != songs.get(1))
            throw new AssertionError("edit fallback");
        Entry mashup = new Entry("mix","Two Tracks x A Third (Mashup)","Label");
        Candidate firstSong = new Candidate("spotify:track:abc","Two Tracks","Artist","",false,true);
        List<MatchedRow> retry = Arrays.asList(new MatchedRow(mashup,null,0),
            new MatchedRow(entries.get(4),null,0), results.get(0));
        Map<String,Candidate> byQuery = new HashMap<>();
        byQuery.put(buildQuery(mashup), firstSong);
        byQuery.put(buildQuery(results.get(0).entry), firstSong);
        applyFirstSongs(retry,byQuery);
        if (retry.get(0).match != firstSong || retry.get(1).match != null ||
                retry.get(2).match != results.get(0).match || mergeRows(retry,retry).size()!=3)
            throw new AssertionError("first playable song per query");
        System.out.println(results.size() + " rows passed");
    }
}
