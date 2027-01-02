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
        System.out.println(results.size() + " rows passed");
    }
}
