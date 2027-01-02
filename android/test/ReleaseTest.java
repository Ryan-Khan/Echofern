package io.github.ryankhan.echofern;

import org.json.*;
import org.junit.Test;
import static org.junit.Assert.*;

public class ReleaseTest {
    private JSONObject release(String tag) throws Exception {
        String name = "Echofern-" + tag.substring(tag.indexOf("v")+1) + "-Android.apk";
        String url = "https://github.com/Ryan-Khan/Echofern/releases/download/" + tag + "/" + name;
        JSONObject file = new JSONObject().put("name",name).put("browser_download_url",url)
            .put("digest","sha256:" + "a".repeat(64)).put("size",1000);
        return new JSONObject().put("tag_name",tag).put("assets",new JSONArray().put(file));
    }

    @Test public void newestStableAndroid() throws Exception {
        JSONArray pages = new JSONArray().put(release("v0.11.11")).put(release("android-v0.11.12"))
            .put(release("v0.12.0").put("prerelease",true)).put(release("v1.0.0").put("draft",true))
            .put(release("v0.11.9")).put(release("v0.13.0").put("assets",new JSONArray()));
        assertEquals("0.11.12",Release.newest(pages,"0.11.6").version);
        assertNull(Release.newest(pages,"0.11.12"));
    }

    @Test public void rejectInvalidAssets() throws Exception {
        for (String field : new String[]{"digest","size","name","browser_download_url"}) {
            JSONObject bad = release("v0.12.0");
            bad.getJSONArray("assets").getJSONObject(0).put(field,"invalid");
            assertNull(Release.newest(new JSONArray().put(bad),"0.11.5"));
        }
    }
}
