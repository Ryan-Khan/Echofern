package io.github.ryankhan.echofern;

import java.io.IOException;
import java.util.*;
import org.json.*;
import org.junit.Test;
import static org.junit.Assert.*;

public class AccountTest {
    @Test public void ownedAndLikedMusic() throws Exception {
        Map<String,String> names = YtSync.accountLists(path -> {
            if (path.startsWith("channels?")) return new JSONObject("{items:[{contentDetails:{relatedPlaylists:{likes:'LLxyz'}}}]}");
            assertTrue(path.contains("mine=true"));
            if (path.contains("pageToken=a%2Bb")) return new JSONObject("{items:[{id:'two',snippet:{title:'Night'}}]}");
            return new JSONObject("{nextPageToken:'a+b',items:[{id:'one',snippet:{title:'Day'}}]}");
        });
        assertEquals(Arrays.asList("Day","Night","Liked Music"),new ArrayList<>(names.values()));
    }

    @Test public void musicOnlyAcrossPages() throws Exception {
        List<YtSync.Entry> songs = YtSync.fetchPlaylistItems("PL123",path -> {
            if (path.startsWith("videos?")) return new JSONObject("{items:[{id:'x',snippet:{categoryId:'10'}},{id:'y',snippet:{categoryId:'25'}}]}");
            if (path.contains("pageToken=")) return new JSONObject("{items:[{snippet:{title:'Song',videoOwnerChannelTitle:'Band',resourceId:{videoId:'x'}}}]}");
            return new JSONObject("{nextPageToken:'more',items:[{snippet:{resourceId:{videoId:'private'}}},{snippet:{resourceId:{videoId:'y'}}}]}");
        });
        assertEquals(1, songs.size());
        assertEquals("x",songs.get(0).id);
    }

    @Test(expected=IOException.class) public void guardRepeatingPages() throws Exception {
        YtSync.accountLists(path -> new JSONObject("{nextPageToken:'repeat',items:[]}"));
    }

    @Test(expected=IOException.class) public void guardRepeatingItems() throws Exception {
        YtSync.fetchPlaylistItems("PL",path -> new JSONObject("{nextPageToken:'repeat',items:[]}"));
    }

    @Test public void matcher() { MatcherTest.main(new String[0]); }
}
